use swarm_ai::{
    llm::ModelAgent,
    tool_search::{CatalogEntry, ToolCatalog},
};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let custom = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let questions: Vec<(&str, &[&str])> = if custom.is_empty() {
        vec![
            (
                "I have a CSV file at /data/sales.csv. What kind of analysis could I run on it?",
                &["csv_analysis", "file_read", "directory_list"],
            ),
            (
                "What's the elapsed time between 2025-01-01 and today?",
                &["date_diff", "current_time"],
            ),
            (
                "I need to compute compound interest on $10000 at 5% over 3 years.",
                &["calculator", "statistics", "unit_convert"],
            ),
        ]
    } else {
        vec![(&custom, &[])]
    };
    let mut catalog = ToolCatalog::default();
    let entries: Vec<CatalogEntry> =
        serde_json::from_str(include_str!("catalog.json")).map_err(|e| e.to_string())?;
    for entry in entries {
        catalog.register_strict(entry)?;
    }
    let (client, model) = ollama()?;
    let mut agent = ModelAgent::new(
        &client,
        &model,
        "Call tool_search with keywords for the user's question. Name the relevant discovered tool and explain how you would use it.",
    );
    agent.tools.push(&catalog);
    let mut model_hits = 0;
    for (question, expected) in questions {
        let direct = catalog.search(question, 5);
        println!(
            "Question: {question}\nDirect matches: {}",
            direct
                .iter()
                .map(|m| m.entry.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        if !expected.is_empty()
            && !direct
                .iter()
                .any(|m| expected.contains(&m.entry.name.as_str()))
        {
            return Err("no expected tool in direct matches".into());
        }
        let answer = agent.run(question)?.text;
        println!("{answer}");
        model_hits += usize::from(
            expected
                .iter()
                .any(|name| answer.to_lowercase().contains(name)),
        );
    }
    if custom.is_empty() && model_hits < 2 {
        return Err("expected relevant tool names in at least two replies".into());
    }
    Ok(())
}
