use serde_json::{json, Map, Value};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use swarm_ai::{
    budget::{BudgetAction, BudgetPolicy, BudgetTracker, BudgetedClient},
    llm::{ModelAgent, Tool, ToolCall, ToolDefinition},
    ollama::{OllamaClient, OllamaConfig},
    tool_hooks::{Decision, ToolHook},
};
use swarm_ai_rust_examples::ollama;

struct ServiceStatus;
impl Tool for ServiceStatus {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "service_status".into(),
            description: "Get the demo service status".into(),
            parameters: json!({"type":"object","properties":{}}),
        }
    }
    fn invoke(&self, _: &Map<String, Value>) -> Result<String, String> {
        Ok("healthy".into())
    }
}
struct TransientFailure(AtomicBool);
impl ToolHook for TransientFailure {
    fn before(&self, _: &ToolCall) -> Decision {
        if self.0.swap(false, Ordering::Relaxed) {
            Decision::Deny("Temporary failure. Retry once.".into())
        } else {
            Decision::Allow
        }
    }
}

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let hook = TransientFailure(AtomicBool::new(true));
    let mut agent = ModelAgent::new(
        &client,
        &model,
        "Use service_status to answer. Retry a temporary failure once.",
    );
    agent.tools.push(&ServiceStatus);
    agent.tool_hooks.push(&hook);
    let recovery = agent
        .run("Check the demo service.")
        .map(|r| r.text)
        .unwrap_or_else(|error| format!("Service status unavailable: {error}"));
    println!("Tool recovery: {recovery}");

    let tracker = BudgetTracker::new(BudgetPolicy {
        max_tokens: 50_000,
        max_cost_usd: 0.10,
        on_exceeded: BudgetAction::HardStop,
        ..Default::default()
    });
    let tracked = BudgetedClient {
        inner: &client,
        tracker: &tracker,
    };
    let summary = ModelAgent::new(&tracked, &model, "Summarize the service status.").run(&recovery);
    match summary {
        Ok(response) => println!("Budgeted summary: {}", response.text),
        Err(error) => println!("Summary unavailable: {error}. Retained status: {recovery}"),
    }
    let mut config = OllamaConfig::from_env();
    config.timeout = Duration::from_secs(3);
    let timed = OllamaClient::new(config);
    match ModelAgent::new(&timed, &model, "Answer in one sentence.")
        .run("What should an operator check next?")
    {
        Ok(response) => println!("Next check: {}", response.text),
        Err(error) => println!("Next check unavailable: {error}. Retained status: {recovery}"),
    }
    Ok(())
}
