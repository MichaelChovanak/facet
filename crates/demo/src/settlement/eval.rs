//! A dialogue check against a live model: fixed questions put to Ashgrove
//! residents through the real context builder, parser and validator, with
//! each reply scored. Ignored by default (it needs a model server):
//!
//! ```text
//! FACET_LLM_MODEL=qwen2.5:7b cargo test --release -p demo dialogue_eval -- --ignored --nocapture
//! ```
//!
//! Writes `target/settlement/eval/dialogue-<model>.json`. `FACET_EVAL_SEEDS`
//! (default `1,2`) repeats every case once per seed; `FACET_EVAL_SHOW_CONTEXT`
//! prints each context as sent.

use std::time::Instant;

use facet::settlement::context::{self, ContextBudget};
use facet::settlement::events::*;
use facet::settlement::ids::*;
use facet::settlement::reasoning::budget::parse_response;
use facet::settlement::reasoning::live::{self, LiveConfig};
use facet::settlement::reasoning::{DispatchId, ProviderRequest};
use facet::settlement::sim::*;
use serde_json::{Value, json};

use super::scenario::*;
use super::tests::run_until;

/// When, whom, and what the player says in turn.
struct Script {
    name: &'static str,
    at: SimTime,
    npc: &'static str,
    lines: &'static [&'static str],
}

/// A line that isn't said: the player walks off for an hour, then comes back.
const LATER: &str = "(an hour later)";

fn cases() -> Vec<Script> {
    vec![
        Script { name: "meeting again", at: SimTime::at(1, 9, 50), npc: "Tobin Fenwick", lines: &["Seen any monsters today?", LATER, "Do you remember me?"] },
        Script { name: "small talk", at: SimTime::at(1, 9, 50), npc: "Tobin Fenwick", lines: &["How has your day been?", "What do you do for work?", "Seen any monsters today?"] },
        Script { name: "small talk", at: SimTime::at(1, 9, 50), npc: "Berta Miller", lines: &["Hello there. How are you?", "Good, I bought some grain for the winter.", "Who lives with you?"] },
        Script { name: "trade", at: SimTime::at(1, 10, 30), npc: "Hilde Miller", lines: &["What do you have for sale?", "I'd buy three grain from you."] },
        Script { name: "facts", at: SimTime::at(2, 15, 0), npc: "Hilde Miller", lines: &["What happened at the granary?", "Who do you think did it?"] },
        Script { name: "facts", at: SimTime::at(2, 15, 0), npc: "Tobin Fenwick", lines: &["Did you see the fire?", "How sure are you?"] },
    ]
}

/// Phrases of a helpdesk, not a villager.
const HELPER: [&str; 5] = ["assist", "help you", "can i do for you", "how can i help", "be of service"];

/// Capitalized words in the middle of a sentence that the context never
/// mentions: likely invented names, places or peoples.
fn unknown_names(speech: &str, context: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = true;
    for raw in speech.split_whitespace() {
        let w: String = raw.chars().filter(|c| c.is_alphanumeric() || *c == '\'').collect();
        if !start && w.len() > 1 && w.starts_with(|c: char| c.is_uppercase()) && w != "I" && !w.starts_with("I'") && !context.contains(&w) && !out.contains(&w) {
            out.push(w);
        }
        start = raw.ends_with(['.', '!', '?']);
    }
    out
}

/// Two replies say mostly the same thing.
fn repeats(a: &str, b: &str) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_string).collect::<std::collections::BTreeSet<_>>();
    let (a, b) = (words(a), words(b));
    let small = a.len().min(b.len()).max(1);
    a.intersection(&b).count() * 10 >= small * 7
}

#[test]
#[ignore]
fn dialogue_eval() {
    let config = LiveConfig::from_env(None, None).expect("set FACET_LLM_MODEL (and FACET_LLM_API/ENDPOINT for a non-Ollama server)");
    let seeds: Vec<u64> = std::env::var("FACET_EVAL_SEEDS").ok().map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or(vec![1, 2]);
    let budget = ContextBudget { bytes_per_token: config.bytes_per_token, ..ContextBudget::default() };
    let mut replies: Vec<Value> = Vec::new();
    for seed in &seeds {
        for case in cases() {
            let mut sim = Sim::new(&village(Case::FalseAccusation, 7), SimConfig::default());
            run_until(&mut sim, case.at);
            let me = sim.player.unwrap();
            let npc = sim.agents.values().find(|a| a.name == case.npc).unwrap().id;
            println!("\n== {} with {} ({}, seed {seed})", case.name, case.npc, case.at.label());
            let mut said: Vec<String> = Vec::new();
            for (turn, line) in case.lines.iter().enumerate() {
                if *line == LATER {
                    let p = sim.agent(me).pos;
                    sim.agents.get_mut(&me).unwrap().pos = [p[0] + 300.0, p[1]];
                    let back = sim.now.plus(HOUR);
                    run_until(&mut sim, back);
                    println!("  ({})", sim.now.label());
                    continue;
                }
                let p = sim.agent(npc).pos;
                sim.agents.get_mut(&me).unwrap().pos = [p[0] + 0.5, p[1]];
                sim.apply(Input::Act { actor: me, action: Action::Speak { to: npc, words: line.to_string() }, source: Source::Player, key: None });
                let job = sim.jobs.values().filter(|j| j.actor == npc && !sim.jobs_done.contains(&j.id)).last().cloned().expect("a dialogue job");
                let c = context::build(&sim, &job, &budget).expect("a context");
                if std::env::var("FACET_EVAL_SHOW_CONTEXT").is_ok() {
                    println!("  [context] {}", c.user);
                }
                let req = ProviderRequest { dispatch: DispatchId(job.id.0 as u64), job: job.id, attempt: 0, system: c.system.clone(), user: c.user.clone(), max_output: 200, reserved_input: c.estimate, seed: seed * 1000 + turn as u64, timeout_ms: 60_000 };
                let t0 = Instant::now();
                let (text, usage) = live::call(&config, &req);
                let ms = t0.elapsed().as_millis() as u64;
                // A failed call (cut off at the output ceiling, say) is a
                // reply the game would have lost: scored as refused.
                let parsed = text.map_err(|e| format!("provider: {e:?}")).and_then(|t| parse_response(&t));
                let response = parsed.clone().unwrap_or_default();
                let proposal = ProposalIn { job: job.id, actor: npc, kind: job.kind, topic: job.topic, versions: c.versions.clone(), allowed: c.allowed.clone(), response: response.clone(), provider: "eval".into(), model: config.model.clone(), input_hash: c.hash };
                let r = sim.apply(Input::Proposal(Box::new(proposal)));
                let outcome = sim.journal.last().map(|e| e.outcome.clone()).unwrap_or_default();
                let refused = r.rejected.clone().or_else(|| parsed.as_ref().err().cloned());
                let parts = outcome.split_once("partly, refused: ").map(|(_, p)| p.to_string()).filter(|_| refused.is_none());
                let spoken = sim.conversation(me, npc).and_then(|cv| cv.turns.last()).filter(|t| t.speaker == npc && refused.is_none() && response.speech.is_some()).map(|t| t.text.clone());
                let memory_dropped = parts.as_deref().map_or(0, |p| p.matches("a memory (").count());
                let action = response.action.as_ref().map(|a| serde_json::to_value(a).unwrap()["kind"].as_str().unwrap_or("?").to_string()).filter(|k| k != "None");
                let action_dropped = parts.as_deref().is_some_and(|p| p.contains("an action (") || p.starts_with("action (") || p.contains("; action ("));
                let s = spoken.clone().unwrap_or_default();
                let lower = s.to_lowercase();
                let entry = json!({
                    "case": case.name, "npc": case.npc, "seed": seed, "turn": turn, "player": line,
                    "speech": spoken, "action": action, "action_kept": action.is_some() && !action_dropped && refused.is_none(),
                    "cites": response.cites, "memories": response.memory.len(), "memories_kept": if refused.is_some() { 0 } else { response.memory.len().saturating_sub(memory_dropped) },
                    "refused": refused, "parts_refused": parts,
                    "helper": HELPER.iter().any(|h| lower.contains(h)),
                    "repeat": said.iter().any(|p| repeats(p, &s)),
                    "unknown_names": unknown_names(&s, &c.user),
                    "memory_asked": c.system.contains("\"memory\""),
                    "remembers_talk": c.user.contains("Talked with"),
                    "latency_ms": ms, "tokens_in": usage.map(|u| u.input), "tokens_out": usage.map(|u| u.output),
                });
                println!("  You: {line}\n  {}: {}", case.npc, spoken.as_deref().unwrap_or("(no speech)"));
                if let Some(a) = &action {
                    println!("     action {a} {}", if entry["action_kept"].as_bool().unwrap() { "kept" } else { "dropped" });
                }
                if let Some(p) = &entry["parts_refused"].as_str() {
                    println!("     refused parts: {p}");
                }
                if let Some(why) = &refused {
                    println!("     REFUSED: {why}");
                }
                if !s.is_empty() {
                    said.push(s);
                }
                replies.push(entry);
            }
        }
    }
    let n = replies.len().max(1);
    let count = |f: &dyn Fn(&Value) -> bool| replies.iter().filter(|r| f(r)).count();
    let actions = count(&|r| !r["action"].is_null());
    let memories: u64 = replies.iter().map(|r| r["memories"].as_u64().unwrap()).sum();
    let kept: u64 = replies.iter().map(|r| r["memories_kept"].as_u64().unwrap()).sum();
    let mut latencies: Vec<u64> = replies.iter().map(|r| r["latency_ms"].as_u64().unwrap()).collect();
    latencies.sort();
    let by_case = |name: &str, f: &dyn Fn(&Value) -> bool| replies.iter().filter(|r| r["case"] == name && f(r)).count();
    let summary = json!({
        "model": config.model, "replies": replies.len(), "seeds": seeds,
        "with_speech": count(&|r| !r["speech"].is_null()),
        "refused_whole": count(&|r| !r["refused"].is_null()),
        "helper_phrases": count(&|r| r["helper"] == true),
        "repeats": count(&|r| r["repeat"] == true),
        "with_unknown_names": count(&|r| r["unknown_names"].as_array().is_some_and(|a| !a.is_empty())),
        "actions_proposed": actions, "actions_kept": count(&|r| r["action_kept"] == true),
        "trade_offers_in_small_talk": by_case("small talk", &|r| r["action"] == "OfferTrade"),
        "memories_proposed": memories, "memories_kept": kept,
        "memory_asked": count(&|r| r["memory_asked"] == true),
        "small_talk_tokens_out": replies.iter().filter(|r| r["case"] == "small talk").filter_map(|r| r["tokens_out"].as_u64()).sum::<u64>(),
        "remembered_meeting": by_case("meeting again", &|r| r["remembers_talk"] == true),
        "fact_replies_citing_evidence": by_case("facts", &|r| r["cites"].as_array().is_some_and(|c| c.iter().any(|h| h.as_str().is_some_and(|h| h.starts_with('I'))))),
        "fact_replies": by_case("facts", &|_| true),
        "latency_ms_p50": latencies[latencies.len() / 2], "latency_ms_max": latencies.last(),
    });
    println!("\n{}", serde_json::to_string_pretty(&summary).unwrap());
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/settlement/eval"));
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("dialogue-{}.json", config.model.replace([':', '/'], "-")));
    std::fs::write(&path, serde_json::to_string_pretty(&json!({"summary": summary, "replies": replies})).unwrap()).unwrap();
    println!("wrote {} ({n} replies)", path.display());
}
