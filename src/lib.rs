use swarm_ai::ollama::{OllamaClient, OllamaConfig};

pub fn ollama() -> Result<(OllamaClient, String), String> {
    let model = std::env::var("OLLAMA_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Set OLLAMA_MODEL to a model installed on your Ollama server")?;
    Ok((OllamaClient::new(OllamaConfig::from_env()), model))
}
