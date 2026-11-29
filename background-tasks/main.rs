use std::{num::NonZeroUsize, sync::Arc, time::Duration};
use swarm_ai::{
    background::BackgroundRegistry,
    llm::{LlmClient, ModelAgent, Tool},
    subagent::Status,
};
use swarm_ai_rust_examples::ollama;

fn run(client: Arc<dyn LlmClient + Send>, model: &str, prompt: &str) -> Result<String, String> {
    let worker = client.clone();
    let worker_model = model.to_owned();
    let registry = BackgroundRegistry::new(NonZeroUsize::new(2).unwrap(), move |task| {
        let agent = ModelAgent::new(
            worker.as_ref(),
            &worker_model,
            "Research the topic and give a clear, structured answer in four to six short paragraphs.",
        );
        agent.run(&task.prompt).map(|r| r.text)
    })?;
    registry
        .on_completion(|task| eprintln!("Completion event: {} {:?}", task.id, task.snapshot().0));
    let tools = registry.tools();
    let mut agent = ModelAgent::new(
        client.as_ref(),
        model,
        "Dispatch research via background_spawn. Work on the quick request while it runs. Poll background_output for the returned id until completed, then combine both results.",
    );
    agent.tools = tools.iter().map(|t| t as &dyn Tool).collect();
    agent.max_turns = 24;
    let reply = agent.run(prompt)?;
    let mut substantial = false;
    for task in registry.all() {
        if !task.await_terminal(Duration::from_secs(45)) {
            return Err(format!("task {} still running", task.id));
        }
        let (status, output, _) = task.snapshot();
        substantial |= status == Status::Completed && output.chars().count() >= 50;
    }
    if !substantial || reply.text.trim().is_empty() {
        return Err("expected completed background research and a foreground reply".into());
    }
    Ok(reply.text)
}

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let custom = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let prompt = if custom.is_empty() {
        "Research how mitochondria produce ATP in the background. Meanwhile write a haiku about coffee, then combine the research and the haiku."
    } else {
        &custom
    };
    println!("{}", run(Arc::new(client), &model, prompt)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Barrier;
    use swarm_ai::llm::{ChatRequest, ChatResponse, StopReason, ToolCall};

    struct Model(Barrier);
    impl LlmClient for Model {
        fn send(&self, req: &ChatRequest) -> Result<ChatResponse, String> {
            let mut reply = ChatResponse {
                model: "mock".into(),
                text: String::new(),
                tool_calls: vec![],
                usage: Default::default(),
                stop_reason: StopReason::EndTurn,
            };
            let last = req.messages.last().unwrap();
            if req.tools.is_empty() {
                assert_eq!(last.content, "research question");
                self.0.wait();
                reply.text =
                    "The background research found evidence for the requested explanation.".into();
            } else {
                assert_eq!(req.tools.len(), 4);
                let (name, args) = if req.messages.len() == 2 {
                    ("background_spawn", json!({"prompt":"research question"}))
                } else if last.content.contains("background research found") {
                    reply.text = "Coffee haiku and the background research findings.".into();
                    return Ok(reply);
                } else {
                    if req.messages.len() == 4 {
                        self.0.wait();
                    }
                    std::thread::sleep(Duration::from_millis(5));
                    ("background_output", json!({"id":"bg_1"}))
                };
                reply.tool_calls.push(ToolCall {
                    id: format!("call{}", req.messages.len()),
                    name: name.into(),
                    arguments: args.as_object().unwrap().clone(),
                });
                reply.stop_reason = StopReason::ToolUse;
            }
            Ok(reply)
        }
    }
    #[test]
    fn foreground_continues_while_tool_free_worker_runs() {
        let output = run(
            Arc::new(Model(Barrier::new(2))),
            "mock",
            "Research and write a haiku",
        )
        .unwrap();
        assert!(output.contains("Coffee haiku"));
    }
}
