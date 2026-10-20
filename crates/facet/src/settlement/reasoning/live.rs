//! The live provider: one HTTP adapter with three request dialects, one
//! worker thread per request so the game never blocks.
//!
//! - `ollama`: a local Ollama server's native chat API (default endpoint
//!   `http://127.0.0.1:11434/api/chat`). Free to run, so the place to start.
//!   The context window is set explicitly (`num_ctx`), output is capped by
//!   `num_predict`, replies are constrained to JSON, and the server reports
//!   exact prompt and output token counts.
//! - `openai`: any OpenAI-compatible chat-completions server (LM Studio,
//!   llama.cpp's server, vLLM...). Endpoint required.
//! - `anthropic`: the Anthropic Messages API over HTTPS (raw HTTP: there is
//!   no Rust SDK). Server-side refusal fallbacks are deliberately not
//!   enabled: a fallback is a second generation whose cost the 200-token
//!   reservation can't bound.
//!
//! Configuration is explicit and comes from the environment (the demo can
//! also pass the model and dialect on its command line):
//!
//! - `FACET_LLM_MODEL` (required): the model. Nothing in the simulation
//!   names a provider or model.
//! - `FACET_LLM_API`: `ollama`, `openai` or `anthropic` (default `anthropic`
//!   if an Anthropic key is set, else `ollama`).
//! - `FACET_LLM_ENDPOINT`: overrides the dialect's default endpoint.
//! - `FACET_LLM_API_KEY` (or `ANTHROPIC_API_KEY` for `anthropic`): the
//!   credential, if the server needs one. Sent as a header; never logged,
//!   saved, or put in a context.
//! - `FACET_LLM_EFFORT` (`anthropic` only; default `low`, `none` to omit).
//! - `FACET_LLM_CONTEXT` (`ollama` only; default 4096 tokens, enough for the
//!   2,000-token input ceiling plus output).
//! - `FACET_LLM_BYTES_PER_TOKEN` (default 2.5): the context builder's
//!   conservative estimate for this model's tokenizer. The mock's 3.0 left
//!   a local Qwen 2.5 call at 91% of its reservation; an undercount stops
//!   all dispatch (a budget fault), so the live default is lower.
//!
//! In every dialect the output ceiling bounds everything the model
//! generates (including any thinking), so reported output stays within the
//! reservation; the reservation for input is the context builder's
//! conservative estimate, reconciled against the reported count (an
//! undercount is a budget fault, see `budget`).

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;

pub const DEFAULT_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
pub const OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434/api/chat";
pub const API_VERSION: &str = "2023-06-01";

/// A credential: shown nowhere.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: String) -> Self {
        Self(s)
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Ollama,
    OpenAi,
    Anthropic,
}

impl Dialect {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ollama" | "local" => Some(Dialect::Ollama),
            "openai" => Some(Dialect::OpenAi),
            "anthropic" => Some(Dialect::Anthropic),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Dialect::Ollama => "ollama",
            Dialect::OpenAi => "openai-compatible",
            Dialect::Anthropic => "anthropic",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveConfig {
    pub dialect: Dialect,
    pub endpoint: String,
    pub model: String,
    pub key: Option<Secret>,
    /// `output_config.effort` (Anthropic), or None to omit it.
    pub effort: Option<String>,
    /// The context window to ask a local server for (Ollama).
    pub context: u32,
    /// The input estimate to build contexts with (bytes per token).
    pub bytes_per_token: f32,
}

impl LiveConfig {
    /// From the environment, with optional overrides for the dialect and
    /// model; explains exactly what's missing.
    pub fn from_env(dialect: Option<Dialect>, model: Option<String>) -> Result<Self, String> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let anthropic_key = var("ANTHROPIC_API_KEY");
        let dialect = match dialect.or_else(|| var("FACET_LLM_API").and_then(|d| Dialect::parse(&d))) {
            Some(d) => d,
            None if anthropic_key.is_some() => Dialect::Anthropic,
            None => Dialect::Ollama,
        };
        let model = model.or_else(|| var("FACET_LLM_MODEL")).ok_or("no model: pass --settlement-model or set FACET_LLM_MODEL (e.g. qwen2.5:7b for a local Ollama)")?;
        let key = var("FACET_LLM_API_KEY").or(if dialect == Dialect::Anthropic { anthropic_key } else { None });
        if dialect == Dialect::Anthropic && key.is_none() {
            return Err("no credential: set FACET_LLM_API_KEY (or ANTHROPIC_API_KEY)".into());
        }
        let endpoint = match (var("FACET_LLM_ENDPOINT"), dialect) {
            (Some(e), _) => e,
            (None, Dialect::Ollama) => OLLAMA_ENDPOINT.into(),
            (None, Dialect::Anthropic) => DEFAULT_ENDPOINT.into(),
            (None, Dialect::OpenAi) => return Err("FACET_LLM_ENDPOINT is required for an OpenAI-compatible server (e.g. http://127.0.0.1:1234/v1/chat/completions)".into()),
        };
        let effort = match var("FACET_LLM_EFFORT").as_deref() {
            Some("none") => None,
            Some(e) => Some(e.to_string()),
            None => (dialect == Dialect::Anthropic).then(|| "low".to_string()),
        };
        let context = var("FACET_LLM_CONTEXT").and_then(|c| c.parse().ok()).unwrap_or(4096);
        let bytes_per_token = var("FACET_LLM_BYTES_PER_TOKEN").and_then(|c| c.parse().ok()).filter(|b: &f32| *b >= 1.0).unwrap_or(2.5);
        Ok(Self { dialect, endpoint, model, key: key.map(Secret), effort, context, bytes_per_token })
    }
}

/// The request body for one dispatch.
pub fn request_body(c: &LiveConfig, req: &ProviderRequest) -> Value {
    let messages = |system: bool| {
        if system {
            json!([{"role": "system", "content": req.system}, {"role": "user", "content": req.user}])
        } else {
            json!([{"role": "user", "content": req.user}])
        }
    };
    match c.dialect {
        Dialect::Anthropic => {
            let mut body = json!({"model": c.model, "max_tokens": req.max_output, "system": req.system, "messages": messages(false)});
            if let Some(e) = &c.effort {
                body["output_config"] = json!({"effort": e});
            }
            body
        }
        Dialect::Ollama => json!({
            "model": c.model,
            "stream": false,
            "format": "json",
            "keep_alive": "30m",
            "options": {"num_predict": req.max_output, "num_ctx": c.context, "temperature": 0.7, "seed": req.seed as i64 & 0x7fff_ffff},
            "messages": messages(true),
        }),
        Dialect::OpenAi => json!({
            "model": c.model,
            "max_tokens": req.max_output,
            "temperature": 0.7,
            "seed": req.seed as i64 & 0x7fff_ffff,
            "response_format": {"type": "json_object"},
            "messages": messages(true),
        }),
    }
}

fn status_error(status: u16, message: &str) -> ProviderError {
    let m = format!("HTTP {status} {message}").trim().to_string();
    match status {
        408 | 409 | 429 | 500..=599 => ProviderError::Transient(m),
        _ => ProviderError::Permanent(m),
    }
}

/// Classify an Anthropic response: the reply text (text blocks only) or
/// why not, and the reported usage.
pub fn parse_reply(status: u16, body: &str) -> (Result<String, ProviderError>, Option<Usage>) {
    parse_for(Dialect::Anthropic, status, body)
}

/// Classify a response in any dialect.
pub fn parse_for(dialect: Dialect, status: u16, body: &str) -> (Result<String, ProviderError>, Option<Usage>) {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let n = |x: Option<&Value>| x.and_then(Value::as_u64).unwrap_or(0) as u32;
    let message = v.pointer("/error/message").and_then(Value::as_str).or_else(|| v.get("error").and_then(Value::as_str)).unwrap_or("").to_string();
    if status != 200 {
        return (Err(status_error(status, &message)), None);
    }
    // (text, stopped by the ceiling, refused, usage)
    let (text, ceiling, refused, usage) = match dialect {
        Dialect::Anthropic => {
            let u = v.get("usage").map(|u| Usage { input: n(u.get("input_tokens")) + n(u.get("cache_creation_input_tokens")) + n(u.get("cache_read_input_tokens")), output: n(u.get("output_tokens")), reasoning: 0 });
            let stop = v.get("stop_reason").and_then(Value::as_str).unwrap_or("");
            let text: String = v.get("content").and_then(Value::as_array).into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("");
            (text, stop == "max_tokens", stop == "refusal", u)
        }
        Dialect::Ollama => {
            let u = (v.get("prompt_eval_count").is_some() || v.get("eval_count").is_some()).then(|| Usage { input: n(v.get("prompt_eval_count")), output: n(v.get("eval_count")), reasoning: 0 });
            let text = v.pointer("/message/content").and_then(Value::as_str).unwrap_or("").to_string();
            (text, v.get("done_reason").and_then(Value::as_str) == Some("length"), false, u)
        }
        Dialect::OpenAi => {
            let u = v.get("usage").map(|u| Usage { input: n(u.get("prompt_tokens")), output: n(u.get("completion_tokens")), reasoning: 0 });
            let text = v.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or("").to_string();
            let finish = v.pointer("/choices/0/finish_reason").and_then(Value::as_str).unwrap_or("");
            (text, finish == "length", finish == "content_filter", u)
        }
    };
    if refused {
        return (Err(ProviderError::Permanent("the model declined (refusal)".into())), usage);
    }
    if ceiling {
        return (Err(ProviderError::Permanent("the reply hit the output ceiling".into())), usage);
    }
    if text.trim().is_empty() {
        return (Err(ProviderError::Permanent("an empty reply".into())), usage);
    }
    (Ok(text), usage)
}

pub struct LiveProvider {
    pub config: LiveConfig,
    tx: Sender<ProviderResult>,
    rx: Mutex<Receiver<ProviderResult>>,
    cancelled: BTreeSet<DispatchId>,
}

impl LiveProvider {
    pub fn new(config: LiveConfig) -> Self {
        let (tx, rx) = channel();
        Self { config, tx, rx: Mutex::new(rx), cancelled: BTreeSet::new() }
    }

    /// Ask a local Ollama server to load the model now (no prompt, nothing
    /// generated, so not a reasoning call), so the first real request isn't
    /// spent waiting for the load. Runs in the background.
    pub fn preload(&self) {
        if self.config.dialect != Dialect::Ollama {
            return;
        }
        let c = self.config.clone();
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).http_status_as_error(false).build().into();
            let url = c.endpoint.replace("/api/chat", "/api/generate");
            let _ = agent.post(&url).send_json(json!({"model": c.model, "keep_alive": "30m"}));
        });
    }
}

/// One blocking request (the provider runs it on a worker thread).
pub fn call(config: &LiveConfig, req: &ProviderRequest) -> (Result<String, ProviderError>, Option<Usage>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_millis(req.timeout_ms.max(1_000)))).http_status_as_error(false).build().into();
    let body = request_body(config, req);
    let mut r = agent.post(&config.endpoint).header("content-type", "application/json");
    match (config.dialect, &config.key) {
        (Dialect::Anthropic, Some(k)) => r = r.header("x-api-key", &k.0).header("anthropic-version", API_VERSION),
        (_, Some(k)) => r = r.header("authorization", &format!("Bearer {}", k.0)),
        (_, None) => {}
    }
    match r.send_json(&body) {
        Ok(mut resp) => {
            let status = resp.status().as_u16();
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            parse_for(config.dialect, status, &text)
        }
        // Timeouts and connection failures are worth one retry.
        Err(e) => (Err(ProviderError::Transient(format!("network: {e}"))), None),
    }
}

impl Provider for LiveProvider {
    fn name(&self) -> String {
        self.config.dialect.name().into()
    }
    fn model(&self) -> String {
        self.config.model.clone()
    }
    fn accounting(&self) -> Accounting {
        Accounting { reports_usage: true, bounded_output: true, unbounded_hidden_reasoning: false }
    }
    fn start(&mut self, req: ProviderRequest) {
        let config = self.config.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let (result, usage) = call(&config, &req);
            let _ = tx.send(ProviderResult { dispatch: req.dispatch, job: req.job, result, usage, latency_ms: t0.elapsed().as_millis() as u64 });
        });
    }
    fn poll(&mut self) -> Vec<ProviderResult> {
        let rx = self.rx.lock().unwrap();
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }
    fn cancel(&mut self, dispatch: DispatchId) {
        // The HTTP call can't be recalled; its thread ends at its own
        // timeout. Billing (or GPU time) is unknown, so the scheduler keeps
        // the reservation.
        self.cancelled.insert(dispatch);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// A one-request HTTP server returning `status` and `body`; hands back
    /// the request it saw.
    fn server(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            let mut len = 0;
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line.to_lowercase().starts_with("content-length:") {
                    len = line[15..].trim().parse().unwrap();
                }
                head += &line;
                if line == "\r\n" {
                    break;
                }
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b).unwrap();
            let mut w = s;
            write!(w, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            head + &String::from_utf8(b).unwrap()
        });
        (url, h)
    }

    fn req() -> ProviderRequest {
        ProviderRequest { dispatch: DispatchId(1), job: crate::settlement::ids::JobId(1), attempt: 0, system: "SYSTEM".into(), user: "{\"task\":\"x\"}".into(), max_output: 200, reserved_input: 500, seed: 1, timeout_ms: 5_000 }
    }

    fn config(dialect: Dialect, endpoint: String, key: Option<&str>) -> LiveConfig {
        LiveConfig { dialect, endpoint, model: "test-model".into(), key: key.map(|k| Secret::new(k.into())), effort: (dialect == Dialect::Anthropic).then(|| "low".into()), context: 4096, bytes_per_token: 2.5 }
    }

    fn run_with(dialect: Dialect, key: Option<&str>, status: u16, body: &'static str) -> (ProviderResult, String) {
        let (url, h) = server(status, body);
        let mut p = LiveProvider::new(config(dialect, url, key));
        p.start(req());
        let t0 = Instant::now();
        loop {
            if let Some(r) = p.poll().pop() {
                return (r, h.join().unwrap());
            }
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn run(status: u16, body: &'static str) -> (ProviderResult, String) {
        run_with(Dialect::Anthropic, Some("sk-test-123"), status, body)
    }

    fn body_of(seen: &str) -> Value {
        serde_json::from_str(&seen[seen.find("\r\n\r\n").unwrap() + 4..]).unwrap()
    }

    #[test]
    fn a_request_carries_the_contract_and_the_reply_reconciles_usage() {
        let (r, seen) = run(200, r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"speech\":\"Hello.\"}"}],"stop_reason":"end_turn","usage":{"input_tokens":412,"output_tokens":37}}"#);
        assert_eq!(r.result, Ok("{\"speech\":\"Hello.\"}".to_string()), "only text blocks");
        assert_eq!(r.usage, Some(Usage { input: 412, output: 37, reasoning: 0 }));
        let seen_l = seen.to_lowercase();
        assert!(seen_l.contains("x-api-key: sk-test-123") && seen_l.contains("anthropic-version: 2023-06-01"));
        let body = body_of(&seen);
        assert_eq!(body["max_tokens"], 200);
        assert_eq!(body["model"], "test-model");
        assert_eq!(body["system"], "SYSTEM");
        assert_eq!(body["messages"][0]["content"], "{\"task\":\"x\"}");
        assert!(body.get("tools").is_none() && body.get("fallbacks").is_none());
        assert_eq!(body["output_config"]["effort"], "low");
    }

    #[test]
    fn failures_are_classified_for_the_retry_rule() {
        let (r, _) = run(529, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#);
        assert!(matches!(r.result, Err(ProviderError::Transient(_))));
        let (r, _) = run(400, r#"{"type":"error","error":{"type":"invalid_request_error","message":"bad"}}"#);
        assert!(matches!(r.result, Err(ProviderError::Permanent(_))));
        let (r, _) = run(200, r#"{"content":[],"stop_reason":"refusal","usage":{"input_tokens":10,"output_tokens":0}}"#);
        assert!(matches!(r.result, Err(ProviderError::Permanent(_))));
        assert!(r.usage.is_some(), "a refusal still reports what it cost");
        let (r, _) = run(200, r#"{"content":[{"type":"text","text":"{\"speech\":"}],"stop_reason":"max_tokens","usage":{"input_tokens":10,"output_tokens":200}}"#);
        assert!(matches!(r.result, Err(ProviderError::Permanent(_))));
    }

    #[test]
    fn a_local_ollama_request_sets_the_window_the_ceiling_and_json() {
        let (r, seen) = run_with(Dialect::Ollama, None, 200, r#"{"model":"test-model","message":{"role":"assistant","content":"{\"speech\":\"Aye.\"}"},"done":true,"done_reason":"stop","prompt_eval_count":530,"eval_count":12}"#);
        assert_eq!(r.result, Ok("{\"speech\":\"Aye.\"}".to_string()));
        assert_eq!(r.usage, Some(Usage { input: 530, output: 12, reasoning: 0 }));
        assert!(!seen.to_lowercase().contains("authorization"), "no credential for a local server");
        let body = body_of(&seen);
        assert_eq!(body["options"]["num_predict"], 200);
        assert_eq!(body["options"]["num_ctx"], 4096);
        assert_eq!(body["format"], "json");
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "{\"task\":\"x\"}");
        // Cut off by the ceiling: no reply, but the cost is known.
        let (r, _) = run_with(Dialect::Ollama, None, 200, r#"{"message":{"content":"{\"speech\":"},"done_reason":"length","prompt_eval_count":530,"eval_count":200}"#);
        assert!(matches!(r.result, Err(ProviderError::Permanent(_))) && r.usage.unwrap().output == 200);
        let (r, _) = run_with(Dialect::Ollama, None, 500, r#"{"error":"model runner has unexpectedly stopped"}"#);
        assert!(matches!(r.result, Err(ProviderError::Transient(_))));
    }

    #[test]
    fn an_openai_compatible_request_bounds_output_and_reads_usage() {
        let (r, seen) = run_with(Dialect::OpenAi, Some("lm-key"), 200, r#"{"choices":[{"message":{"role":"assistant","content":"{\"speech\":\"Hm.\"}"},"finish_reason":"stop"}],"usage":{"prompt_tokens":610,"completion_tokens":9}}"#);
        assert_eq!(r.result, Ok("{\"speech\":\"Hm.\"}".to_string()));
        assert_eq!(r.usage, Some(Usage { input: 610, output: 9, reasoning: 0 }));
        assert!(seen.to_lowercase().contains("authorization: bearer lm-key"));
        let body = body_of(&seen);
        assert_eq!(body["max_tokens"], 200);
        assert_eq!(body["response_format"]["type"], "json_object");
    }

    #[test]
    fn the_credential_never_shows() {
        let c = LiveConfig { dialect: Dialect::Anthropic, endpoint: "x".into(), model: "m".into(), key: Some(Secret::new("sk-secret".into())), effort: None, context: 4096, bytes_per_token: 2.5 };
        assert!(!format!("{c:?}").contains("sk-secret"));
        assert!(!request_body(&c, &req()).to_string().contains("sk-secret"));
        assert!(request_body(&c, &req()).get("output_config").is_none());
    }
}
