use swarm_ai::{
    llm::ModelAgent,
    memory::{InMemoryMemory, Memory},
};
use swarm_ai_rust_examples::ollama;
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sustainable energy technologies".into());
    let memory = InMemoryMemory::default();
    for (id, role, task) in [
        (
            "collector",
            "Knowledge Collector",
            "Collect findings and identify evidence gaps",
        ),
        (
            "indexer",
            "Knowledge Indexer",
            "Categorize previous findings by technology, application and risk",
        ),
        (
            "synthesizer",
            "Knowledge Synthesizer",
            "Use prior findings and categories to develop actionable recommendations",
        ),
    ] {
        let mut agent = ModelAgent::new(&client, &model, role);
        agent.memory = Some((&memory, id));
        let response = agent.run(&format!("{task} for {topic}."))?;
        memory.save(
            Some(id),
            response.text.clone(),
            [
                ("phase".into(), id.into()),
                ("topic".into(), topic.as_str().into()),
            ]
            .into_iter()
            .collect(),
        );
        println!("## {role}\n\n{}\n", response.text);
    }
    println!("{} shared memories", memory.len());
    for entry in memory.search(&topic, 5) {
        println!("- {}", entry.content);
    }
    for id in ["collector", "indexer", "synthesizer"] {
        println!(
            "Recent entries for {id}: {}",
            memory.recent(Some(id), 3).len()
        );
    }
    Ok(())
}
