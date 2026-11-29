use swarm_ai::{llm::ModelAgent, run_sequential, Task};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (client, model) = ollama()?;
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "event sourcing".into());
    let reporter = ModelAgent::new(
        &client,
        &model,
        "Describe the facts, definition and components.",
    );
    let analyst = ModelAgent::new(
        &client,
        &model,
        "Use the factual report to explain the causes and tradeoffs.",
    );
    let advisor = ModelAgent::new(
        &client,
        &model,
        "Use the preceding analyses to give practical recommendations.",
    );
    let brief = "Write about {topic} for {audience} in a {tone} tone. Aim for {words} words.";
    let tasks = [
        Task {
            id: "WHAT",
            description: brief,
            agent: &reporter,
            depends_on: &[],
        },
        Task {
            id: "WHY",
            description: brief,
            agent: &analyst,
            depends_on: &["WHAT"],
        },
        Task {
            id: "SO WHAT",
            description: brief,
            agent: &advisor,
            depends_on: &["WHAT", "WHY"],
        },
    ];
    let inputs = [
        ("topic".into(), topic),
        ("audience".into(), "engineering leaders".into()),
        ("tone".into(), "direct".into()),
        ("words".into(), "150".into()),
    ]
    .into();
    let run = run_sequential("decision-brief", &tasks, &inputs)?;
    for output in run.task_outputs {
        println!("## {}\n\n{}\n", output.task_id, output.result?);
    }
    Ok(())
}
