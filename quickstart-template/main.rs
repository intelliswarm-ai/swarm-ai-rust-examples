use swarm_ai::{calculator::Calculator, llm::ModelAgent, run_sequential, Task};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (client, model) = ollama()?;
    let mut analyst = ModelAgent::new(
        &client,
        &model,
        "Use the calculator for arithmetic. Include the expression in your answer.",
    );
    analyst.tools.push(&Calculator);
    analyst.max_turns = 3;
    let prompt=std::env::args().nth(1).unwrap_or_else(||"Coffee costs $4.75 per bag. A customer buys 13 bags with an 18% discount. What do they pay, rounded to cents?".into());
    let task = Task {
        id: "price",
        description: &prompt,
        agent: &analyst,
        depends_on: &[],
    };
    let run = run_sequential("quickstart", &[task], &Default::default())?;
    println!(
        "{}",
        run.final_output()
            .unwrap()
            .as_ref()
            .map_err(String::as_str)?
    );
    Ok(())
}
