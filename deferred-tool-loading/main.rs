use serde_json::{json, Map, Value};
use swarm_ai::{
    calculator::Calculator,
    llm::{Message, ModelAgent, Role, Tool, ToolDefinition},
    tool_loader::ToolLoader,
    tool_search::{CatalogEntry, ToolCatalog},
};
use swarm_ai_rust_examples::ollama;

struct CurrentTime;

impl Tool for CurrentTime {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "current_time".into(),
            description: "Return the current time in the requested IANA time zone.".into(),
            parameters: json!({"type":"object","properties":{"zone":{"type":"string","default":"UTC"}}}),
        }
    }
    fn invoke(&self, args: &Map<String, Value>) -> Result<String, String> {
        let zone = args
            .get("zone")
            .and_then(Value::as_str)
            .filter(|z| !z.trim().is_empty())
            .unwrap_or("UTC");
        Ok(match jiff::Zoned::now().in_tz(zone) {
            Ok(time) => time.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            Err(error) => format!("Error: {error}"),
        })
    }
}

fn main() -> Result<(), String> {
    let mut catalog = ToolCatalog::default();
    let entries: Vec<CatalogEntry> =
        serde_json::from_str(include_str!("catalog.json")).map_err(|e| e.to_string())?;
    for entry in entries {
        catalog.register_strict(entry)?;
    }
    let mut loader = ToolLoader::new(&catalog);
    loader.register("calculator", || Box::new(Calculator))?;
    loader.register("current_time", || Box::new(CurrentTime))?;
    let (client, model) = ollama()?;
    let custom = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let prompt = if custom.is_empty() {
        "What time is it in Europe/Paris?"
    } else {
        &custom
    };
    let mut history = vec![
        Message::text(Role::System, "Use tool_search then tool_load. Once queued, end your turn and wait for the loaded tools. Use their results to answer."),
        Message::text(Role::User, prompt),
    ];
    let mut used = false;
    for _ in 0..4 {
        let start = history.len();
        let mut agent = ModelAgent::new(&client, &model, "");
        agent.tools = vec![&catalog, &loader];
        agent.tools.extend(loader.loaded().map(|(_, tool)| tool));
        let (reply, transcript) = agent.run_messages(history)?;
        used |= transcript[start..]
            .iter()
            .flat_map(|m| &m.tool_calls)
            .any(|c| loader.loaded().any(|(n, _)| n == c.name));
        history = transcript;
        let added = loader.apply_pending()?;
        if added.is_empty() {
            if !used {
                return Err("model finished without invoking a loaded tool".into());
            }
            if !reply.text.bytes().any(|b| b.is_ascii_digit()) {
                return Err("final reply must include the numeric or time result".into());
            }
            println!("{}", reply.text);
            return Ok(());
        }
        history.push(Message::text(Role::User, format!("<system-reminder>Loaded since last turn: {}</system-reminder>\nContinue with your plan.", added.join(", "))));
    }
    Err("deferred loading exceeded four turns".into())
}
