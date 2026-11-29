use std::time::Duration;
use swarm_ai::{
    llm::ToolCall,
    reliability::{
        circuit::{CircuitBreaker, Phase, ResilienceConfig},
        classify,
        FailoverReason::*,
        LoopDetector, ToolCallSafetyAnalyzer,
    },
    tool_hooks::{AfterTool, Decision, ToolHook},
};

fn main() -> Result<(), String> {
    for (message, expected) in [
        ("socket timeout", Retryable),
        ("rate limit exceeded", Retryable),
        ("invalid api key", RotateCredential),
        ("context window exceeded", Compress),
        ("provider overloaded", Fallback),
        ("malformed tool", NotRecoverable),
        ("connection reset", Retryable),
    ] {
        let actual = classify(None, message);
        println!("{message}: {actual:?}");
        if actual != expected {
            return Err(format!("expected {expected:?}"));
        }
    }
    let call = |name: &str, id: usize| ToolCall {
        name: name.into(),
        id: id.to_string(),
        arguments: Default::default(),
    };
    let search = call("web_search", 0);
    let detector = LoopDetector::default();
    for _ in 0..6 {
        if matches!(detector.before(&search), Decision::Deny(_)) {
            return Err("blocked before six failures".into());
        }
        detector.after(&AfterTool {
            call: &search,
            elapsed: Duration::ZERO,
            outcome: Err("search failed"),
        });
    }
    if !matches!(detector.before(&search), Decision::Deny(_)) {
        return Err("seventh repeated failure allowed".into());
    }
    println!("Repeated search denied on attempt seven.");
    let breaker = CircuitBreaker::new(ResilienceConfig {
        attempts: 1,
        ..Default::default()
    })?;
    for n in 0..10 {
        let _ = breaker.execute(|| {
            if n < 6 {
                Err("upstream error".into())
            } else {
                Ok(())
            }
        });
    }
    if breaker.phase() != Phase::Open {
        return Err("expected an open circuit after six failures".into());
    }
    println!("Circuit open after six failures in ten calls.");
    let mut analyzer = ToolCallSafetyAnalyzer::default();
    analyzer.never_parallel.insert("write_file".into());
    let calls = [
        search,
        call("web_search", 1),
        call("web_search", 2),
        call("write_file", 3),
    ];
    let sizes: Vec<_> = analyzer.groups(&calls).iter().map(|g| g.len()).collect();
    if sizes != [3, 1] {
        return Err(format!("unexpected tool groups {sizes:?}"));
    }
    println!("Three searches grouped; write isolated.\n4/4 assertions passed.");
    Ok(())
}
