use serde_json::{json, Value};
use swarm_ai::{
    graph::{SwarmGraph, END, START},
    llm::{ChatRequest, Message, ModelAgent, Role, StreamingLlmClient},
    state::{Channel, StateSchema},
};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let topic = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "The future of sustainable energy".into());
    let (client, model) = ollama()?;
    let prose = |role: &str, prompt: String| -> Result<String, String> {
        let request = ChatRequest {
            model: model.clone(),
            messages: vec![
                Message::text(Role::System, role),
                Message::text(Role::User, prompt),
            ],
            ..Default::default()
        };
        let response = client.stream(&request, &mut |delta| eprint!("{delta}"))?;
        eprintln!();
        Ok(response.text)
    };
    let evaluator=ModelAgent::new(&client,&model,"Evaluate article quality. Return only a JSON object with integer score (0–100) and a string priority_fix.");
    let schema = StateSchema::default()
        .channel("topic", Channel::replace(None))
        .channel("content", Channel::replace(None))
        .channel("iteration", Channel::counter())
        .channel("score", Channel::replace(None))
        .channel("feedback", Channel::appender(false));
    let mut graph = SwarmGraph::new(schema);
    graph.add_node("generate", |s| {
        let topic: String = s.get("topic")?;
        let draft = prose(
            "Content Writer",
            format!("Write a 400–600 word article about {topic}."),
        )?;
        Ok([
            ("content".into(), draft.into()),
            ("iteration".into(), 1.into()),
        ]
        .into_iter()
        .collect())
    })?;
    graph.add_node("evaluate", |s| {
        let content: String = s.get("content")?;
        let iteration: i64 = s.get("iteration")?;
        let response = evaluator.run(&format!("Evaluate iteration {iteration}:\n{content}"))?;
        let grade: Value = serde_json::from_str(&response.text)
            .map_err(|e| format!("invalid evaluation JSON: {e}"))?;
        let score = grade["score"]
            .as_i64()
            .ok_or("evaluation requires a numeric score")?
            .clamp(0, 100);
        let fix = grade["priority_fix"]
            .as_str()
            .ok_or("evaluation requires priority_fix")?;
        Ok([
            ("score".into(), score.into()),
            (
                "feedback".into(),
                json!([format!("Round {iteration} ({score}/100): {fix}")]),
            ),
        ]
        .into_iter()
        .collect())
    })?;
    graph.add_node("optimize", |s| {
        let content: String = s.get("content")?;
        let feedback: Vec<String> = s.get("feedback")?;
        let revision = prose(
            "Content Optimizer",
            format!(
                "Revise this article:\n{content}\nAddress all feedback:\n{}",
                feedback.join("\n")
            ),
        )?;
        Ok([
            ("content".into(), revision.into()),
            ("iteration".into(), 1.into()),
        ]
        .into_iter()
        .collect())
    })?;
    graph.add_node("finalize", |s| {
        let content: String = s.get("content")?;
        let polished = prose(
            "Final Editor",
            format!("Polish grammar and formatting while preserving substance:\n{content}"),
        )?;
        Ok([("content".into(), polished.into())].into_iter().collect())
    })?;
    graph.add_node("investigate_outliers",|s|{
        let content:String=s.get("content")?;
        let section=prose("Outlier Investigator",format!("Write a Markdown section titled 'Outliers and Specific Examples' covering exceptions and counterexamples in this article:\n{content}"))?;
        Ok([("content".into(),format!("{content}\n\n{section}").into())].into_iter().collect())
    })?;
    graph.add_edge(START, "generate")?;
    graph.add_edge("generate", "evaluate")?;
    graph.add_conditional_edge("evaluate", |s| {
        Ok(
            if s.get::<i64>("score")? >= 80 || s.get::<i64>("iteration")? >= 3 {
                "finalize"
            } else {
                "optimize"
            }
            .into(),
        )
    })?;
    graph.add_edge("optimize", "evaluate")?;
    graph.add_edge("finalize", "investigate_outliers")?;
    graph.add_edge("investigate_outliers", END)?;
    let run = graph
        .compile()?
        .run([("topic".into(), topic.into())].into_iter().collect(), 10)?;
    println!("{}", run.state.get::<String>("content")?);
    Ok(())
}
