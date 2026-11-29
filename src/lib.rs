pub mod task_tools;
use swarm_ai::ollama::{OllamaClient, OllamaConfig};

pub fn ollama() -> Result<(OllamaClient, String), String> {
    let model = std::env::var("OLLAMA_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Set OLLAMA_MODEL to a model installed on your Ollama server")?;
    Ok((OllamaClient::new(OllamaConfig::from_env()), model))
}

/// Stream a specialist's draft while retaining the full response for the next graph node.
pub fn stream_prose(
    client: &dyn swarm_ai::llm::StreamingLlmClient,
    model: &str,
    role: &str,
    prompt: String,
) -> Result<String, String> {
    stream_prose_at_temperature(client, model, role, prompt, None)
}

pub fn stream_prose_at_temperature(
    client: &dyn swarm_ai::llm::StreamingLlmClient,
    model: &str,
    role: &str,
    prompt: String,
    temperature: Option<f64>,
) -> Result<String, String> {
    use swarm_ai::llm::{ChatRequest, Message, Role};
    let request = ChatRequest {
        model: model.into(),
        temperature,
        messages: vec![
            Message::text(Role::System, role),
            Message::text(Role::User, prompt),
        ],
        ..Default::default()
    };
    let response = client.stream(&request, &mut |delta| eprint!("{delta}"))?;
    eprintln!();
    Ok(response.text)
}
