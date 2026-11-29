use std::time::{Duration, Instant};
use swarm_ai::{
    anthropic::AnthropicClient,
    llm::{ChatResponse, LlmClient, ModelAgent},
};
use swarm_ai_rust_examples::ollama;

fn timed_run(client: &dyn LlmClient, model: &str) -> Result<(ChatResponse, Duration), String> {
    let mut agent = ModelAgent::new(
        client,
        model,
        "Explain prompt caching to engineers in clear technical prose.",
    );
    agent.max_turns = 1;
    let start = Instant::now();
    let reply = agent.run(
        "In one paragraph, summarise why prompt caching matters for production LLM workloads.",
    )?;
    Ok((reply, start.elapsed()))
}

fn main() -> Result<(), String> {
    let (baseline, local_model) = ollama()?;
    let native = AnthropicClient::from_env()?;
    let native_model =
        std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-sonnet-4-5".into());
    let (local, local_time) = timed_run(&baseline, &local_model)?;
    let (remote, remote_time) = timed_run(&native, &native_model)?;
    for (provider, reply, duration) in [
        ("Ollama", &local, local_time),
        ("Anthropic", &remote, remote_time),
    ] {
        println!(
            "{provider} ({}) in {:.2}s, {} input / {} output tokens\n{}\n",
            reply.model,
            duration.as_secs_f64(),
            reply.usage.prompt,
            reply.usage.completion,
            reply.text
        );
    }
    if local.text.trim().is_empty()
        || remote.text.trim().is_empty()
        || remote.usage.prompt == 0
        || remote.usage.completion == 0
    {
        return Err("expected two responses and native input/output token counts".into());
    }
    println!(
        "Different replies: {}\nNative call under 30s: {}",
        local.text != remote.text,
        remote_time < Duration::from_secs(30)
    );
    Ok(())
}
