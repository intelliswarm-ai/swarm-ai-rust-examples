use std::fs;
use swarm_ai::{dsl::Workflow, llm::Tool, search::GoogleSearch};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "cloud infrastructure providers".into());
    let workflow = Workflow::parse(
        include_str!("workflow.yaml"),
        &[("topic".into(), topic)].into(),
    )?;
    let (client, model) = ollama()?;
    let search = GoogleSearch::from_env();
    let tools = [("web_search".into(), &search as &dyn Tool)].into();
    let run = workflow.run(&client, &model, &tools, &Default::default())?;
    if !run.successful() {
        return Err("competitive analysis did not complete successfully".into());
    }
    let report = run
        .final_output()
        .ok_or("missing manager synthesis")?
        .as_ref()
        .map_err(String::as_str)?;
    fs::create_dir_all("output")?;
    fs::write("output/competitive_analysis_report.md", report)?;
    println!("{report}");
    Ok(())
}
