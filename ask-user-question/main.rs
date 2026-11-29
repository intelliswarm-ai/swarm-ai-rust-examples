use swarm_ai::llm::ModelAgent;
use swarm_ai::question::{AnswerValue, AskUserQuestion, RecordingResolver, ScriptedResolver};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let recorder = RecordingResolver::new(ScriptedResolver::new([
        "production",
        "release/v2.0",
        "yes",
        "notify slack channel #releases on success",
    ]));
    let tool = AskUserQuestion(&recorder);
    let (client, model) = ollama()?;
    let instructions="Ask the user four questions through ask_user_question in order: target environment (staging or production), branch name (freeform), approval (yes or no), and notification preferences (freeform). Include their decisions in your final plan.";
    let mut agent = ModelAgent::new(&client, &model, instructions);
    agent.tools.push(&tool);
    let custom = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let reply = agent.run(if custom.is_empty() {
        "Plan the next release deployment."
    } else {
        &custom
    })?;
    let mut selected = 0;
    let mut freeform = 0;
    let mut referenced = false;
    let plan = reply.text.to_lowercase();
    for record in recorder.history() {
        if let Some(answer) = record.answer {
            match &answer.value {
                AnswerValue::Option(_) => selected += 1,
                AnswerValue::Freeform(_) => freeform += 1,
            }
            referenced |= plan.contains(&answer.value.text().to_lowercase());
            println!("{} → {}", record.question.text, answer.value.text());
        }
    }
    if recorder.resolver.remaining() != 0
        || selected + freeform < 3
        || selected == 0
        || freeform == 0
        || !referenced
    {
        return Err(
            "expected scripted release decisions and a plan referencing a user answer".into(),
        );
    }
    println!("{}", reply.text);
    Ok(())
}
