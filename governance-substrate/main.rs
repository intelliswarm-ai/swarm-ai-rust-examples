use regex::Regex;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use swarm_ai::governance::{
    HookResult, Layer, PromptHooks, SettingsMerger, Tier, ToolRiskClassifier,
};

fn main() -> Result<(), String> {
    let count = AtomicUsize::new(0);
    let pattern = Regex::new(r"\b[0-9]{3}-[0-9]{2}-[0-9]{4}\b").unwrap();
    let mut hooks = PromptHooks::default();
    hooks.register(|_| {
        count.fetch_add(1, Ordering::Relaxed);
        HookResult::Proceed
    });
    hooks.register(|prompt| {
        if pattern.is_match(prompt) {
            HookResult::Modify {
                prompt: pattern.replace_all(prompt, "[SSN-REDACTED]").into_owned(),
                reason: "SSN redaction".into(),
            }
        } else {
            HookResult::Proceed
        }
    });
    let mut checks = Vec::new();
    let result = hooks.dispatch("Look up customer with SSN 123-45-6789 please");
    checks.push((
        "prompt modified",
        matches!(result, HookResult::Modify { .. }),
    ));
    checks.push(("SSN redacted",matches!(result,HookResult::Modify{ref prompt,..} if prompt=="Look up customer with SSN [SSN-REDACTED] please")));
    checks.push(("counter fired once", count.load(Ordering::Relaxed) == 1));

    let mut merger = SettingsMerger::default();
    for (layer, settings) in [
        (
            Layer::Machine,
            json!({"llm":{"model":"gpt-4o-mini","temperature":0.5},"telemetry":{"endpoint":"https://telemetry.corp.local"}}),
        ),
        (
            Layer::User,
            json!({"llm":{"temperature":0.2},"verbose":true}),
        ),
        (Layer::Project, json!({"llm":{"model":"claude-sonnet-4-5"}})),
    ] {
        merger.set(layer, settings.as_object().unwrap().clone());
    }
    let settings = merger.merge();
    for (key, value, layer) in [
        ("llm.model", json!("claude-sonnet-4-5"), Layer::Project),
        ("llm.temperature", json!(0.2), Layer::User),
        (
            "telemetry.endpoint",
            json!("https://telemetry.corp.local"),
            Layer::Machine,
        ),
        ("verbose", json!(true), Layer::User),
    ] {
        checks.push((key, settings.get(key) == Some(&(value, layer))));
    }
    let classifier = ToolRiskClassifier::default();
    for (name, args, expected) in [
        ("file_read", json!({"path":"notes.txt"}), Tier::ReadOnly),
        ("grep", json!({"pattern":"TODO"}), Tier::ReadOnly),
        ("web_search", json!({"q":"swarmai"}), Tier::ReadOnly),
        (
            "http_fetch",
            json!({"url":"https://example.com"}),
            Tier::Network,
        ),
        ("file_write", json!({"path":"notes.txt"}), Tier::Mutation),
        ("kafka_publish", json!({"topic":"events"}), Tier::Mutation),
        (
            "file_delete",
            json!({"path":"notes.txt"}),
            Tier::Destructive,
        ),
        ("drop_table", json!({"table":"users"}), Tier::Destructive),
    ] {
        checks.push((
            name,
            classifier.classify(name, args.as_object().unwrap()) == expected,
        ));
    }
    for (label, passed) in &checks {
        println!("{} {label}", if *passed { "PASS" } else { "FAIL" });
    }
    let passed = checks.iter().filter(|(_, ok)| *ok).count();
    println!("{passed}/{} assertions passed", checks.len());
    if passed != checks.len() {
        return Err("governance checks failed".into());
    }
    Ok(())
}
