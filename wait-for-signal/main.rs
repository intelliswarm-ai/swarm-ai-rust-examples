use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use swarm_ai::{
    llm::ModelAgent,
    signal::{SignalDispatcher, WaitForSignalTool, WaitStatus},
};
use swarm_ai_rust_examples::ollama;
const KEY: &str = "deploy.canary.healthy";
const PAYLOAD: &str = "100% healthy, 0 errors over 60s, latency p99=42ms, 5/5 cells green";
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        Some("--pause" | "--resume")
    ) {
        let path = args.get(1).ok_or("provide a checkpoint database path")?;
        let mut store = swarm_ai::signal_checkpoint::PausedAgentStore::open(path)?;
        let agent=ModelAgent::new(&client,&model,"Wait for deploy.canary.healthy before recommending promotion. When the wait tool returns a sentinel, end the reply with it verbatim. After resuming, use the received metrics.");
        let run = match args[0].as_str() {
            "--pause" => store.start(&agent, "Wait for canary metrics.", Default::default())?,
            _ => store.resume(
                args.get(2).ok_or("provide the wait ID")?,
                KEY,
                args.get(3).ok_or("provide the signal payload")?,
                &agent,
            )?,
        };
        println!("{}", run.reply);
        if let Some(id) = run.paused_id {
            println!("Saved wait {id}");
        }
        return Ok(());
    }
    let dispatcher = Arc::new(SignalDispatcher::default());
    let source = dispatcher.clone();
    let worker = thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(45) {
            if source.pending_count() > 0 {
                thread::sleep(Duration::from_secs(2));
                return source.deliver(KEY, PAYLOAD);
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    });
    let tool = WaitForSignalTool::new(&dispatcher);
    let mut agent=ModelAgent::new(&client,&model,"Call wait_for_signal exactly once with signalKey deploy.canary.healthy and timeoutSeconds 30. Use the returned health metrics to recommend promote, hold, or roll back.");
    agent.tools.push(&tool);
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let answer = agent
        .run(if prompt.is_empty() {
            "Wait for canary health and recommend the next deployment step."
        } else {
            &prompt
        })?
        .text;
    println!("{answer}");
    let waits = dispatcher.all_waits();
    if waits.len() != 1 || waits[0].status != WaitStatus::Completed(PAYLOAD.into()) {
        return Err("expected one completed canary wait".into());
    }
    if !worker.join().map_err(|_| "signal source panicked")? {
        return Err("signal was dropped".into());
    }
    if !["healthy", "42ms", "p99"]
        .iter()
        .any(|s| answer.to_lowercase().contains(s))
    {
        return Err("reply omitted the delivered health metrics".into());
    }
    println!(
        "Completed 1 wait; dropped signals: {}",
        dispatcher.dropped_signals()
    );
    Ok(())
}
