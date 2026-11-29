use std::{fs, path::Path, time::SystemTime};
use swarm_ai::{llm::ModelAgent, run_sequential, Task};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (client, model) = ollama()?;
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Agent orchestration in Rust".into());
    let researcher = ModelAgent::new(
        &client,
        &model,
        "Gather concise factual notes. Flag uncertainty.",
    );
    let editor = ModelAgent::new(
        &client,
        &model,
        "Write a Markdown article from the researcher's notes.",
    );
    let tasks = [
        Task {
            id: "research",
            description: "Research {topic}",
            agent: &researcher,
            depends_on: &[],
        },
        Task {
            id: "edit",
            description: "Edit an article on {topic}",
            agent: &editor,
            depends_on: &["research"],
        },
    ];
    let inputs = [("topic".into(), topic)].into();
    let run = run_sequential("agent-handoff", &tasks, &inputs)?;
    for output in &run.task_outputs {
        output.result.as_ref().map_err(String::as_str)?;
    }
    let article = run
        .final_output()
        .unwrap()
        .as_ref()
        .map_err(String::as_str)?;
    let dir = Path::new("output/agent-handoff");
    fs::create_dir_all(dir)?;
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let path = dir.join(format!("{timestamp}.md"));
    fs::write(&path, article)?;
    println!("{}", path.display());
    Ok(())
}
