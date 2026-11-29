use schemars::JsonSchema;
use serde::Deserialize;
use swarm_ai::{
    checkpoint::InMemoryCheckpointSaver,
    graph::{NodePhase, SwarmGraph, END, START},
    llm::ModelAgent,
    state::{Channel, StateSchema, Update},
};
use swarm_ai_rust_examples::ollama;

#[derive(Deserialize, JsonSchema)]
struct Review {
    score: i32,
    feedback: Option<String>,
}

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let topic = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let topic = if topic.is_empty() {
        "AI trends in enterprise 2026"
    } else {
        &topic
    };
    let schema = StateSchema::default()
        .channel("draft", Channel::replace(None))
        .channel("feedback", Channel::appender(true))
        .channel("quality_score", Channel::replace(None))
        .channel("iteration", Channel::counter())
        .channel("approved", Channel::replace(None));
    let mut graph = SwarmGraph::new(schema);
    graph.add_node("draft", |s| {
        let iteration: i32 = s.get("iteration")?;
        let prompt = if iteration == 0 {
            format!("Write a three-paragraph Markdown article about {topic} with a clear thesis, evidence, and an actionable conclusion.")
        } else {
            let feedback = s.get::<Vec<String>>("feedback")?.join("\n");
            format!("Revise the article about {topic}. Address all feedback.\nDraft:\n{}\nFeedback:\n{feedback}", s.get::<String>("draft")?)
        };
        let reply = ModelAgent::new(&client, &model, "Content Writer").run(&prompt)?;
        Ok([("draft".into(), reply.text.into()), ("iteration".into(), 1.into())].into_iter().collect())
    })?;
    graph.add_node("review", |s| {
        let prompt = format!("Review the following draft on clarity, accuracy, impact, and completeness (25 points each). Give the total score and actionable feedback.\n{}", s.get::<String>("draft")?);
        let reply = ModelAgent::new(&client, &model, "Quality Reviewer").run_typed::<Review>(&prompt)?;
        let review = reply.value.ok();
        let score = review.as_ref().map_or(50, |r| r.score.clamp(0, 100));
        let feedback = review.and_then(|r| r.feedback).unwrap_or(reply.response.text);
        Ok([("quality_score".into(), score.into()), ("feedback".into(), vec![feedback].into())].into_iter().collect())
    })?;
    graph.add_node("approval_gate", |s| {
        let approved = s.get::<i32>("quality_score")? >= 70 || s.get::<i32>("iteration")? >= 2;
        Ok([("approved".into(), approved.into())].into_iter().collect())
    })?;
    graph.add_node("revise", |_| Ok(Update::new()))?;
    graph.add_node("publish", |s| {
        let prompt = format!("Format this approved article with a title, two-sentence summary, date, category, reading time, body, and attribution.\nScore: {}/100\nArticle:\n{}", s.get::<i32>("quality_score")?, s.get::<String>("draft")?);
        let reply = ModelAgent::new(&client, &model, "Content Publisher").run(&prompt)?;
        Ok([("draft".into(), reply.text.into())].into_iter().collect())
    })?;
    graph.add_branches(
        "approval_gate",
        [("approved", "publish"), ("rejected", "revise")],
        |s| {
            Ok(if s.get::<bool>("approved")? {
                "approved"
            } else {
                "rejected"
            }
            .into())
        },
    )?;
    for (from, to) in [
        (START, "draft"),
        ("draft", "review"),
        ("review", "approval_gate"),
        ("revise", "draft"),
        ("publish", END),
    ] {
        graph.add_edge(from, to)?;
    }
    for phase in [NodePhase::Before, NodePhase::After] {
        graph.add_node_hook(phase, move |node, _| {
            eprintln!("{phase:?} {node}");
            Ok(Update::new())
        });
    }
    let mut checkpoints = InMemoryCheckpointSaver::default();
    let run = graph
        .compile()?
        .run_checkpointed("editorial", Update::new(), 8, &mut checkpoints)?;
    println!("{}", run.state.get::<String>("draft")?);
    Ok(())
}
