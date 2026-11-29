use std::{fs, path::Path};
use swarm_ai::dsl::Workflow;
use swarm_ai_rust_examples::{ollama, stream_prose_at_temperature};
const DEFAULT_TOPIC: &str = "artificial intelligence regulation";

fn save(name: &str, report: &str) -> Result<(), String> {
    fs::create_dir_all("output").map_err(|e| e.to_string())?;
    fs::write(Path::new("output").join(name), report).map_err(|e| e.to_string())
}
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let mut args = std::env::args().skip(1).peekable();
    let language = if args.peek().is_some_and(|arg| arg == "--language") {
        args.next();
        Some(
            args.next()
                .filter(|s| !s.trim().is_empty())
                .ok_or("--language needs a target language")?,
        )
    } else {
        None
    };
    let topic = args.collect::<Vec<_>>().join(" ");
    let topic = if topic.trim().is_empty() {
        DEFAULT_TOPIC
    } else {
        &topic
    };
    if let Some(language) = language {
        let workflow = Workflow::parse(
            include_str!("workflow.yaml"),
            &[
                ("topic".into(), topic.into()),
                ("language".into(), language),
            ]
            .into(),
        )?;
        let run = workflow.run(&client, &model, &Default::default(), &Default::default())?;
        if !run.successful() {
            return Err("target-language report workflow failed".into());
        }
        let report = run
            .final_output()
            .ok_or("missing writer output")?
            .as_ref()
            .map_err(Clone::clone)?;
        save("multilanguage_report.md", report)?;
        println!("{report}");
        return Ok(());
    }

    let mut context = String::new();
    for (label,role) in [
        ("English","Write in English. Examine Anglo-American institutions, common-law traditions and regional differences."),
        ("Español","Escribe en español. Analiza las perspectivas de España y América Latina, sus instituciones y las diferencias entre países."),
        ("Français","Écris en français. Analyse les perspectives françaises et francophones, la souveraineté numérique et les différences entre pays."),
    ]{
        eprintln!("\n{label}");
        let report=stream_prose_at_temperature(&client,&model,role,format!("Topic: {topic}\nGive a regional analysis with concrete examples, competing priorities and areas of uncertainty."),Some(0.3))?;
        context.push_str(&format!("\n## {label}\n{report}\n"));
    }
    let synthesis=stream_prose_at_temperature(&client,&model,"Cross-Cultural Synthesizer. Write in English for a global audience.",format!("Compare all three regional analyses of {topic}. Include an executive summary, comparative analysis, themes unique to each perspective, common ground, and a balanced global analysis. Cite specific points from each report.\n{context}"),Some(0.4))?;
    save("multi_language_synthesis.md", &synthesis)?;
    let outliers=stream_prose_at_temperature(&client,&model,"Outlier Investigator. Write in English. Distinguish sourced statistics from claims needing verification.",format!("For {topic}, write only a Markdown section titled '## Outliers and Specific Examples'. Include named cases, country-level exceptions, conflicts, counterexamples, and statistics when supported.\n{context}\n## Synthesis\n{synthesis}"),Some(0.3))?;
    save("multi_language_outliers.md", &outliers)?;
    println!("{synthesis}\n\n{outliers}");
    Ok(())
}
