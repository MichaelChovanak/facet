//! The live provider: the Anthropic Messages API over HTTPS (no SDK exists
//! for Rust, so raw HTTP), one worker thread per request so the game never
//! blocks.
//!
//! Configuration comes only from the environment and is explicit:
//!
//! - `FACET_LLM_MODEL` (required): the model ID. Nothing in the simulation
//!   names a provider or model.
//! - `FACET_LLM_API_KEY`, or else `ANTHROPIC_API_KEY`: the credential. It is
//!   sent as a header and never logged, saved, or put in a context.
//! - `FACET_LLM_ENDPOINT` (default `https://api.anthropic.com/v1/messages`).
//! - `FACET_LLM_EFFORT` (default `low`; `none` to leave it out, for models
//!   that don't take an effort setting).
//!
//! Each request carries the system text, the context as the one user
//! message, `max_tokens` = the scheduler's output ceiling (200), and no
//! tools. Current models may think adaptively; thinking is billed as output
//! and bounded by `max_tokens`, so the reported `output_tokens` stays within
//! the reservation. Server-side refusal fallbacks are deliberately not
//! enabled: a fallback is a second, provider-internal generation whose cost
//! the 200-token reservation can't bound. A refusal is just no reply.
//!
//! Token accounting: the context builder's conservative estimate is
//! reserved; the response's `usage` reconciles it; an undercount is a
//! budget fault (see `budget`).

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;

pub const DEFAULT_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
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

#[derive(Clone, Debug)]
pub struct LiveConfig {
    pub endpoint: String,
    pub model: String,
    pub key: Secret,
    /// `output_config.effort`, or None to omit it.
    pub effort: Option<String>,
}

impl LiveConfig {
    /// From the environment; explains exactly what's missing.
    pub fn from_env() -> Result<Self, String> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let model = var("FACET_LLM_MODEL").ok_or("FACET_LLM_MODEL is not set: choose a model explicitly (e.g. claude-opus-5-5)")?;
        let key = var("FACET_LLM_API_KEY").or_else(|| var("ANTHROPIC_API_KEY")).ok_or("no credential: set FACET_LLM_API_KEY (or ANTHROPIC_API_KEY)")?;
        let effort = match var("FACET_LLM_EFFORT").as_deref() {
            Some("none") => None,
            Some(e) => Some(e.to_string()),
            None => Some("low".to_string()),
        };
        Ok(Self { endpoint: var("FACET_LLM_ENDPOINT").unwrap_or_else(|| DEFAULT_ENDPOINT.into()), model, key: Secret(key), effort })
    }
}

/// The request body for one dispatch.
pub fn request_body(c: &LiveConfig, req: &ProviderRequest) -> Value {
    let mut body = json!({
        "model": c.model,
        "max_tokens": req.max_output,
        "system": req.system,
        "messages": [{"role": "user", "content": req.user}],
    });
    if let Some(e) = &c.effort {
        body["output_config"] = json!({"effort": e});
    }
    body
}

/// Classify a response: the reply text (text blocks only) or why not, and
/// the reported usage.
pub fn parse_reply(status: u16, body: &str) -> (Result<String, ProviderError>, Option<Usage>) {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let usage = v.get("usage").map(|u| {
        let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        Usage { input: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"), output: n("output_tokens"), reasoning: 0 }
    });
    let message = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("").to_string();
    match status {
        200 => {
            let stop = v.get("stop_reason").and_then(Value::as_str).unwrap_or("");
            if stop == "refusal" {
                return (Err(ProviderError::Permanent("the model declined (refusal)".into())), usage);
            }
            let text: String = v.get("content").and_then(Value::as_array).into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("");
            if stop == "max_tokens" {
                return (Err(ProviderError::Permanent("the reply hit the output ceiling".into())), usage);
            }
            if text.is_empty() {
                return (Err(ProviderError::Permanent("an empty reply".into())), usage);
            }
            (Ok(text), usage)
        }
        408 | 409 | 429 | 500..=599 => (Err(ProviderError::Transient(format!("HTTP {status} {message}").trim().to_string())), None),
        _ => (Err(ProviderError::Permanent(format!("HTTP {status} {message}").trim().to_string())), None),
    }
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
}

fn call(config: &LiveConfig, req: &ProviderRequest) -> (Result<String, ProviderError>, Option<Usage>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_millis(req.timeout_ms.max(1_000)))).http_status_as_error(false).build().into();
    let body = request_body(config, req);
    let sent = agent.post(&config.endpoint).header("x-api-key", &config.key.0).header("anthropic-version", API_VERSION).header("content-type", "application/json").send_json(&body);
    match sent {
        Ok(mut r) => {
            let status = r.status().as_u16();
            let text = r.body_mut().read_to_string().unwrap_or_default();
            parse_reply(status, &text)
        }
        // Timeouts and connection failures are worth one retry.
        Err(e) => (Err(ProviderError::Transient(format!("network: {e}"))), None),
    }
}

impl Provider for LiveProvider {
    fn name(&self) -> String {
        "anthropic".into()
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
        // timeout. Billing is unknown, so the scheduler keeps the reservation.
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

    fn run(status: u16, body: &'static str) -> (ProviderResult, String) {
        let (url, h) = server(status, body);
        let mut p = LiveProvider::new(LiveConfig { endpoint: url, model: "test-model".into(), key: Secret::new("sk-test-123".into()), effort: Some("low".into()) });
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

    #[test]
    fn a_request_carries_the_contract_and_the_reply_reconciles_usage() {
        let (r, seen) = run(200, r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"speech\":\"Hello.\"}"}],"stop_reason":"end_turn","usage":{"input_tokens":412,"output_tokens":37}}"#);
        assert_eq!(r.result, Ok("{\"speech\":\"Hello.\"}".to_string()), "only text blocks");
        assert_eq!(r.usage, Some(Usage { input: 412, output: 37, reasoning: 0 }));
        let seen_l = seen.to_lowercase();
        assert!(seen_l.contains("x-api-key: sk-test-123") && seen_l.contains("anthropic-version: 2023-06-01"));
        let body: Value = serde_json::from_str(&seen[seen.find("\r\n\r\n").unwrap() + 4..]).unwrap();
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
    fn the_credential_never_shows() {
        let c = LiveConfig { endpoint: "x".into(), model: "m".into(), key: Secret::new("sk-secret".into()), effort: None };
        assert!(!format!("{c:?}").contains("sk-secret"));
        assert!(!request_body(&c, &req()).to_string().contains("sk-secret"));
        assert!(request_body(&c, &req()).get("output_config").is_none());
    }
}
