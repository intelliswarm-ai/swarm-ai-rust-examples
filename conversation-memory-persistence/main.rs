use swarm_ai::{
    llm::ModelAgent,
    memory::{InMemoryMemory, Memory},
    session_index::{SessionIndex, Turn},
};
use swarm_ai_rust_examples::ollama;
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sustainable energy technologies".into());
    let archive = std::env::var_os("SWARM_SESSION_DB")
        .map(SessionIndex::open)
        .transpose()?;
    let session = format!("{:032x}", rand::random::<u128>());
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
        if let Some(index) = &archive {
            agent.tools.push(index);
        }
        let prompt = format!("{task} for {topic}.");
        let response = agent.run(&prompt)?;
        if let Some(index) = &archive {
            index
                .add_turns(
                    &session,
                    Some(id),
                    &[
                        Turn {
                            role: "user",
                            content: &prompt,
                            timestamp: None,
                        },
                        Turn {
                            role: "assistant",
                            content: &response.text,
                            timestamp: None,
                        },
                    ],
                )
                .map_err(|e| e.to_string())?;
        }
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
