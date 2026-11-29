use serde_json::{json, Map, Value};
use std::{
    fs,
    num::NonZeroUsize,
    sync::atomic::{AtomicBool, Ordering},
};
use swarm_ai::{
    conversation::CompactionConfig,
    llm::{ModelAgent, Tool, ToolDefinition},
};
use swarm_ai_rust_examples::ollama;

const PATH: &str = "output/multi-turn-report.md";

#[derive(Default)]
struct ReportWriter {
    written: AtomicBool,
}
impl Tool for ReportWriter {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "file_write".into(),
            description: format!("Save the finished Markdown report to {PATH}."),
            parameters: json!({"type":"object","properties":{"path":{"type":"string","enum":[PATH]},"content":{"type":"string"}},"required":["path","content"]}),
        }
    }
    fn invoke(&self, args: &Map<String, Value>) -> Result<String, String> {
        if args.get("path").and_then(Value::as_str) != Some(PATH) {
            return Ok(format!("Error: use the report path {PATH}"));
        }
        let Some(content) = args
            .get("content")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            return Ok("Error: content must contain the full report".into());
        };
        fs::create_dir_all("output")
            .and_then(|_| fs::write(PATH, content))
            .map_err(|e| e.to_string())?;
        self.written.store(true, Ordering::Relaxed);
        Ok(format!("Saved {PATH}"))
    }
}
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let writer = ReportWriter::default();
    let mut agent=ModelAgent::new(&client,&model,"You are a researcher. Build on earlier findings and provide a concise synthesis with evidence and limitations.");
    agent.tools.push(&writer);
    let custom = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let topic = if custom.is_empty() {
        "the impact of large language models on software engineering"
    } else {
        &custom
    };
    let task=format!("Research {topic}. Identify key aspects, analyze them, and synthesize a sectioned Markdown report. Call file_write with the full report at {PATH} before finishing.");
    let result = agent.run_conversation(
        &task,
        NonZeroUsize::new(5).unwrap(),
        Some(&CompactionConfig {
            preserve_recent: 3,
            threshold_tokens: 4000,
        }),
    )?;
    if !writer.written.load(Ordering::Relaxed) {
        return Err(format!("the model finished without writing {PATH}"));
    }
    println!("{}", result.text);
    Ok(())
}
