use swarm_ai::dsl::Workflow;
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let topic = args.next().unwrap_or_else(|| "agent frameworks".into());
    let variables = [("topic".into(), topic)].into();
    let workflow = match args.next() {
        Some(path) => Workflow::load(path, &variables)?,
        None => Workflow::parse(include_str!("workflow.yaml"), &variables)?,
    };
    let (client, model) = ollama()?;
    let inputs = [("audience".into(), "Rust developers".into())].into();
    let run = workflow.run(&client, &model, &Default::default(), &inputs)?;
    if !run.successful() {
        return Err("one or more workflow tasks failed".into());
    }
    println!(
        "{}",
        run.final_output()
            .ok_or("workflow produced no output")?
            .as_ref()
            .map_err(String::as_str)?
    );
    Ok(())
}
