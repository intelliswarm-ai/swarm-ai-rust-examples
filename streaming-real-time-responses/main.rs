use std::io::{self, Write};
use swarm_ai::llm::{ChatRequest, Message, Role, StreamingLlmClient};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let prompt = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Explain a task dependency in two sentences.".into());
    let request = ChatRequest {
        model,
        messages: vec![Message::text(Role::User, prompt)],
        ..Default::default()
    };
    let mut stdout = io::stdout().lock();
    let mut written = Ok(());
    let response = client.stream(&request, &mut |delta| {
        if written.is_ok() {
            written = write!(stdout, "{delta}").and_then(|_| stdout.flush());
        }
    })?;
    written
        .and_then(|_| writeln!(stdout))
        .map_err(|e| e.to_string())?;
    eprintln!(
        "{} prompt tokens, {} completion tokens",
        response.usage.prompt, response.usage.completion
    );
    Ok(())
}
