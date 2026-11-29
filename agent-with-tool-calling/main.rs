use serde_json::{json, Map, Value};
use swarm_ai::llm::{ModelAgent, Tool, ToolDefinition};
use swarm_ai_rust_examples::ollama;

struct WordCount;
impl Tool for WordCount {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "word_count".into(),
            description: "Count whitespace-separated words in text.".into(),
            parameters: json!({"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}),
        }
    }
    fn invoke(&self, arguments: &Map<String, Value>) -> Result<String, String> {
        let text = arguments
            .get("text")
            .and_then(Value::as_str)
            .ok_or("word_count requires text")?;
        Ok(text.split_whitespace().count().to_string())
    }
}

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let mut agent = ModelAgent::new(
        &client,
        &model,
        "Use the word_count tool to answer accurately.",
    );
    agent.tools.push(&WordCount);
    let text = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Rust agents pass typed messages".into());
    println!(
        "{}",
        agent
            .run(&format!("Count the words in this text: {text}"))?
            .text
    );
    Ok(())
}
