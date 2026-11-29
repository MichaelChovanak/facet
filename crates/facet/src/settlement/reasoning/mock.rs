//! Mock providers.
//!
//! [`MockProvider`] answers from the request text alone (the same system
//! and context strings a live model receives); it has no access to the
//! simulation, let alone its hidden truth. Choices are seeded by the
//! request's seed, so a job answers the same way every time, but they vary
//! with what the person believes and their temperament. It doesn't script
//! the town's outcome: it votes, shares and reflects from the context.
//!
//! [`ScriptedProvider`] wraps it with controllable latency, failures,
//! hangs and misreported usage, for testing the budget and failure paths.

use std::collections::VecDeque;
use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::settlement::clock::RealClock;
use crate::settlement::ids::Stream;

/// The mock's token count: about four bytes a token (under the context
/// builder's conservative three).
pub fn mock_tokens(text: &str) -> u32 {
    text.len().div_ceil(4) as u32
}

fn beliefs(ctx: &Value) -> Vec<(String, f32, Vec<String>, Vec<String>)> {
    ctx["beliefs"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|b| {
                    let list = |k: &str| b[k].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                    (b["about"].as_str().unwrap_or("").to_string(), b["confidence"].as_f64().unwrap_or(0.5) as f32, list("for"), list("against"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// How strongly the context says outsiders are to blame (0..1).
fn suspicion(ctx: &Value) -> f32 {
    let mut s: f32 = 0.0;
    for (about, conf, _, _) in beliefs(ctx) {
        if about.contains("started the granary fire") || about.contains("are dangerous") {
            s = s.max(conf);
        }
        if about.contains("set on purpose") {
            s = s.max(conf * 0.6);
        }
    }
    let temper = ctx["you"]["temperament"].as_str().unwrap_or("");
    if temper.contains("wary of outsiders") {
        s += 0.15;
    }
    if temper.contains("welcoming") {
        s -= 0.2;
    }
    s
}

fn word(c: f32) -> &'static str {
    match c {
        c if c > 0.8 => "I'm sure",
        c if c > 0.6 => "I believe",
        c if c > 0.4 => "I wonder if",
        c if c > 0.2 => "I doubt",
        _ => "I don't think",
    }
}

/// Decide a response from the request text alone.
pub fn respond(req: &ProviderRequest) -> String {
    let ctx: Value = serde_json::from_str(&req.user).unwrap_or(Value::Null);
    let mut rng = Stream::new(req.seed, "mock");
    let actions = ctx["actions"].as_array().cloned().unwrap_or_default();
    let has = |k: &str| actions.iter().find(|a| a["kind"] == k).cloned();
    let reflection = req.system.contains("reflection");
    let mut speech: Option<String> = None;
    let mut action = Value::Null;
    let mut cites: Vec<String> = Vec::new();
    let mut memory: Vec<Value> = Vec::new();
    let s = suspicion(&ctx);
    if reflection {
        for (about, conf, pro, con) in beliefs(&ctx).into_iter().filter(|b| !b.2.is_empty() || !b.3.is_empty()).take(2) {
            let mut c: Vec<String> = pro.iter().chain(con.iter()).take(3).cloned().collect();
            c.dedup();
            let note = if !pro.is_empty() && !con.is_empty() { "though some of what I know points the other way" } else { "from what I've seen and heard" };
            memory.push(json!({"kind": "interpretation", "text": format!("{} that {about}, {note}.", word(conf)), "cites": c}));
        }
    } else if let Some(v) = has("Vote") {
        let yes = s + rng.range(-0.1, 0.1) > 0.45;
        action = json!({"kind": "Vote", "ballot": v["ballot"], "yes": yes});
        speech = Some(if yes { "We have to protect the granary.".into() } else { "I won't punish a whole town for this.".into() });
    } else if let Some(v) = has("ProposePolicy") {
        let repeal = v["proposal"] == "repeal-escort";
        let go = if repeal { s < 0.3 } else { s + rng.range(-0.1, 0.1) > 0.5 };
        if go {
            action = json!({"kind": "ProposePolicy", "proposal": v["proposal"]});
            speech = Some(if repeal { "This rule costs us more than it saves. Let's end it.".into() } else { "I propose we escort the traders near the granary.".into() });
        }
    } else if let Some(v) = has("AcceptTrade") {
        let accept = s < 0.5 || rng.chance(0.3);
        action = if accept { v } else { has("RefuseTrade").unwrap_or(Value::Null) };
    } else {
        // Conversation.
        let last = ctx["conversation"].as_array().and_then(|c| c.last()).and_then(|t| t["said"].as_str()).unwrap_or("").to_lowercase();
        let about_fire = ["fire", "granary", "burn", "saw", "who", "smoke", "lantern", "blame", "happen"].iter().any(|w| last.contains(w));
        let knowledge = ctx["knowledge"].as_array().cloned().unwrap_or_default();
        if about_fire && let Some(share) = has("ShareClaim") {
            let options: Vec<&str> = share["item"].as_str().unwrap_or("").split('|').filter(|x| !x.is_empty()).collect();
            if let Some(item) = options.first() {
                action = json!({"kind": "ShareClaim", "item": item, "to": share["to"]});
                cites.push(item.to_string());
                let what = knowledge.iter().find(|k| k["id"] == *item).and_then(|k| k["what"].as_str()).unwrap_or("what I saw");
                let opener = ["Here's what I know:", "Listen.", "I'll tell you plainly."][rng.below(3)];
                speech = Some(format!("{opener} {what}."));
            }
            if let Some((about, conf, pro, _)) = beliefs(&ctx).into_iter().find(|b| b.0.contains("started")) {
                speech = Some(format!("{} {} that {about}.", speech.unwrap_or_default(), word(conf)).trim().to_string());
                cites.extend(pro.into_iter().take(1));
            }
        }
        if speech.is_none() {
            let doing = ctx["now"]["doing"].as_str().unwrap_or("busy");
            speech = Some(match rng.below(3) {
                0 => format!("Good day. I'm {doing}; what is it you need?"),
                1 => "I don't know much about that.".to_string(),
                _ => format!("Can't stop long, I'm {doing}."),
            });
        }
    }
    cites.dedup();
    let mut out = json!({"speech": speech, "action": action, "cites": cites, "memory": memory}).to_string();
    // Stay inside the output ceiling, structure included.
    while mock_tokens(&out) > req.max_output {
        let shorter = speech.as_ref().map(|s| s.chars().take(s.chars().count() * 2 / 3).collect::<String>());
        speech = shorter;
        memory.truncate(1);
        out = json!({"speech": speech, "action": action, "cites": cites, "memory": memory}).to_string();
    }
    out
}

/// The deterministic mock: answers after a fixed latency on the injected
/// clock.
pub struct MockProvider {
    pub clock: Arc<dyn RealClock>,
    pub latency_ms: u64,
    pending: VecDeque<(u64, ProviderRequest)>,
}

impl MockProvider {
    pub fn new(clock: Arc<dyn RealClock>, latency_ms: u64) -> Self {
        Self { clock, latency_ms, pending: VecDeque::new() }
    }
}

impl Provider for MockProvider {
    fn name(&self) -> String {
        "mock".into()
    }
    fn model(&self) -> String {
        "mock-1".into()
    }
    fn accounting(&self) -> Accounting {
        Accounting { reports_usage: true, bounded_output: true, unbounded_hidden_reasoning: false }
    }
    fn start(&mut self, req: ProviderRequest) {
        let ready = self.clock.now_ms() + self.latency_ms;
        self.pending.push_back((ready, req));
    }
    fn poll(&mut self) -> Vec<ProviderResult> {
        let now = self.clock.now_ms();
        let mut out = Vec::new();
        while self.pending.front().is_some_and(|(t, _)| *t <= now) {
            let (t, req) = self.pending.pop_front().unwrap();
            let text = respond(&req);
            let usage = Usage { input: mock_tokens(&req.system) + mock_tokens(&req.user) + 8, output: mock_tokens(&text), reasoning: 0 };
            out.push(ProviderResult { dispatch: req.dispatch, job: req.job, result: Ok(text), usage: Some(usage), latency_ms: self.latency_ms + now - t });
        }
        out
    }
    fn cancel(&mut self, _dispatch: DispatchId) {
        // A mock request already "billed" keeps going; the scheduler holds
        // its reservation until it reports.
    }
}

/// What a scripted dispatch does.
#[derive(Clone, Debug, PartialEq)]
pub enum Behaviour {
    /// Answer (like the mock) after this many ms.
    Answer(u64),
    /// Fail transiently after this many ms.
    Transient(u64),
    Permanent(u64),
    /// Never answer.
    Hang,
    /// Answer, but report more input tokens than reserved.
    Overcount(u64),
    /// Answer with this raw text.
    Raw(u64, String),
}

/// A mock with per-dispatch behaviour (cycled), for failure-path tests.
pub struct ScriptedProvider {
    pub clock: Arc<dyn RealClock>,
    pub script: Vec<Behaviour>,
    pub started: Vec<ProviderRequest>,
    pub cancelled: Vec<DispatchId>,
    pending: Vec<(u64, ProviderRequest, Behaviour)>,
}

impl ScriptedProvider {
    pub fn new(clock: Arc<dyn RealClock>, script: Vec<Behaviour>) -> Self {
        Self { clock, script, started: Vec::new(), cancelled: Vec::new(), pending: Vec::new() }
    }
}

impl Provider for ScriptedProvider {
    fn name(&self) -> String {
        "scripted".into()
    }
    fn model(&self) -> String {
        "scripted-1".into()
    }
    fn accounting(&self) -> Accounting {
        Accounting { reports_usage: true, bounded_output: true, unbounded_hidden_reasoning: false }
    }
    fn start(&mut self, req: ProviderRequest) {
        let b = self.script[self.started.len() % self.script.len().max(1)].clone();
        let at = self.clock.now_ms();
        self.started.push(req.clone());
        self.pending.push((at, req, b));
    }
    fn poll(&mut self) -> Vec<ProviderResult> {
        let now = self.clock.now_ms();
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for (at, req, b) in std::mem::take(&mut self.pending) {
            let delay = match &b {
                Behaviour::Answer(d) | Behaviour::Transient(d) | Behaviour::Permanent(d) | Behaviour::Overcount(d) | Behaviour::Raw(d, _) => Some(*d),
                Behaviour::Hang => None,
            };
            match delay {
                Some(d) if now >= at + d => {
                    let input = mock_tokens(&req.system) + mock_tokens(&req.user);
                    let usage = Some(Usage { input, output: 20, reasoning: 0 });
                    let (result, usage) = match b {
                        Behaviour::Answer(_) => (Ok(respond(&req)), usage),
                        Behaviour::Transient(_) => (Err(ProviderError::Transient("503 overloaded".into())), Some(Usage { input, output: 0, reasoning: 0 })),
                        Behaviour::Permanent(_) => (Err(ProviderError::Permanent("400 bad request".into())), None),
                        Behaviour::Overcount(_) => (Ok(respond(&req)), Some(Usage { input: req.reserved_input + 50, output: 20, reasoning: 0 })),
                        Behaviour::Raw(_, t) => (Ok(t), usage),
                        Behaviour::Hang => unreachable!(),
                    };
                    out.push(ProviderResult { dispatch: req.dispatch, job: req.job, result, usage, latency_ms: now - at });
                }
                _ => keep.push((at, req, b)),
            }
        }
        self.pending = keep;
        out
    }
    fn cancel(&mut self, dispatch: DispatchId) {
        self.cancelled.push(dispatch);
    }
}
