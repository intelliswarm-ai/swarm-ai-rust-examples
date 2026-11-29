use serde_json::{json, Map, Value};
use std::sync::Mutex;
use swarm_ai::{
    calculator::{evaluate, Calculator},
    llm::{ModelAgent, Tool, ToolDefinition},
    typed_history::{Kind, RecordedCall, TypedHistory},
};
use swarm_ai_rust_examples::ollama;
enum Callback<'a> {
    Calculator(&'a Mutex<TypedHistory>),
    Time(&'a Mutex<TypedHistory>),
}
impl Tool for Callback<'_> {
    fn definition(&self) -> ToolDefinition {
        match self {
            Self::Calculator(_) => Calculator.definition(),
            Self::Time(_) => ToolDefinition {
                name: "current_time".into(),
                description: "Return the current time in an IANA time zone (default UTC).".into(),
                parameters: json!({"type":"object","properties":{"zone":{"type":"string"}}}),
            },
        }
    }
    fn invoke(&self, args: &Map<String, Value>) -> Result<String, String> {
        let history = match self {
            Self::Calculator(h) | Self::Time(h) => h,
        };
        let id = format!("call_{:032x}", rand::random::<u128>());
        let call = RecordedCall {
            id: id.clone(),
            name: self.definition().name,
            args_json: json!(args).to_string(),
        };
        history
            .lock()
            .unwrap()
            .add(Kind::ToolCall { tool_call: call }, "");
        let result = match self {
            Self::Calculator(_) => args
                .get("expression")
                .and_then(Value::as_str)
                .ok_or_else(|| "expression is required".to_string())
                .and_then(evaluate)
                .map(|n| n.to_string()),
            Self::Time(_) => {
                let zone = args
                    .get("zone")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("UTC");
                jiff::Zoned::now()
                    .in_tz(zone)
                    .map(|t| t.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
                    .map_err(|e| e.to_string())
            }
        };
        let is_error = result.is_err();
        let text = result.unwrap_or_else(|e| format!("Error: {e}"));
        history.lock().unwrap().add(
            Kind::ToolResult {
                tool_call_id: id,
                is_error,
            },
            &text,
        );
        Ok(text)
    }
}
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let mut initial = TypedHistory::default();
    initial.add(
        Kind::System,
        "Use both calculator and current_time to answer. Use the tool results in your final reply.",
    );
    initial.add(
        Kind::User,
        if prompt.is_empty() {
            "What is 7 * 23, and what time is it in UTC?"
        } else {
            &prompt
        },
    );
    let messages = initial.text_messages();
    let history = Mutex::new(initial);
    let calc = Callback::Calculator(&history);
    let time = Callback::Time(&history);
    let mut agent = ModelAgent::new(&client, &model, "");
    agent.tools = vec![&calc, &time];
    let (reply, _) = agent.run_messages(messages)?;
    let mut history = history.into_inner().unwrap();
    history.add(Kind::Assistant { tool_calls: vec![] }, reply.text);
    println!("{}", history.render());
    let calls = history.calls().count();
    let results = history.results().count();
    let calculator = history.calls().filter(|c| c.name == "calculator").count();
    println!(
        "Calls: {calls}, results: {results}, calculator calls: {calculator}, errors: {}",
        history.error_count()
    );
    if calculator == 0 || calculator == calls || calls != results {
        return Err("expected a matched call and result for both tools".into());
    }
    Ok(())
}
