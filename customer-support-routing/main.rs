use serde_json::{json, Map, Value};
use std::time::Duration;
use swarm_ai::{
    graph::{SwarmGraph, END, START},
    llm::{ModelAgent, Tool, ToolDefinition},
    state::{AgentState, Channel, StateSchema},
};
use swarm_ai_rust_examples::{ollama, stream_prose};

struct AccountLookup {
    endpoint: String,
}
impl Tool for AccountLookup {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "http_request".into(),
            description: format!("GET the mock billing account at {}", self.endpoint),
            parameters: json!({"type":"object","properties":{"method":{"type":"string","enum":["GET"]},"url":{"type":"string","enum":[self.endpoint]}},"required":["url"]}),
        }
    }
    fn invoke(&self, args: &Map<String, Value>) -> Result<String, String> {
        if args.get("url").and_then(Value::as_str) != Some(&self.endpoint)
            || !args
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET")
                .eq_ignore_ascii_case("GET")
        {
            return Ok(
                "Error: the billing lookup supports GET on the configured account URL only.".into(),
            );
        }
        let client: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let mut response = client
            .get(&self.endpoint)
            .call()
            .map_err(|e| format!("billing lookup failed: {e}"))?;
        let account: Value = response
            .body_mut()
            .read_json()
            .map_err(|e| format!("invalid billing account JSON: {e}"))?;
        Ok(json!({"name":account["name"],"company":account["company"]["name"]}).to_string())
    }
}
fn category(text: &str) -> &'static str {
    let label = text.to_uppercase();
    ["BILLING", "TECHNICAL", "ACCOUNT"]
        .into_iter()
        .find(|c| label.contains(c))
        .unwrap_or("GENERAL")
}
fn interaction(s: &AgentState) -> Result<String, String> {
    Ok(format!(
        "Customer query:\n{}\n\nSpecialist response:\n{}",
        s.get::<String>("query")?,
        s.get::<String>("response")?
    ))
}
fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let query = if query.is_empty() {
        "I was charged twice for my subscription last month and I need a refund".into()
    } else {
        query
    };
    let lookup = AccountLookup {
        endpoint: std::env::var("SUPPORT_ACCOUNT_URL")
            .unwrap_or_else(|_| "https://jsonplaceholder.typicode.com/users/1".into()),
    };
    let mut schema = StateSchema::default();
    for field in ["query", "category", "response", "escalated"] {
        schema = schema.channel(field, Channel::replace(None));
    }
    let mut graph = SwarmGraph::new(schema);
    graph.add_node("classify",|s|{
        let agent=ModelAgent::new(&client,&model,"Classify the customer's message. Return one label: BILLING, TECHNICAL, ACCOUNT, GENERAL.");
        let label=category(&agent.run(&s.get::<String>("query")?)?.text);
        Ok([("category".into(),label.into())].into_iter().collect())
    })?;
    graph.add_edge(START, "classify")?;
    graph.add_branches(
        "classify",
        [
            ("BILLING", "billing"),
            ("TECHNICAL", "technical"),
            ("ACCOUNT", "account"),
            ("GENERAL", "general"),
        ],
        |s| s.get("category"),
    )?;
    graph.add_node("billing",|s|{
        let mut agent=ModelAgent::new(&client,&model,"You are a billing specialist. Look up the mock account, acknowledge the issue, cite the returned name and company, and propose a concrete resolution.");
        agent.tools.push(&lookup);
        agent.max_turns=2;
        let prompt=format!("Use http_request to GET {} before answering this ticket:\n{}",lookup.endpoint,s.get::<String>("query")?);
        Ok([("response".into(),agent.run(&prompt)?.text.into())].into_iter().collect())
    })?;
    for (name,instructions) in [
        ("technical","Technical Support Engineer: give likely cause, troubleshooting steps, a workaround, and when to escalate."),
        ("account","Account Manager: explain required verification and steps for account access or settings."),
        ("general","General Support Representative: address the question, suggest relevant resources, and offer assistance.")
    ] {
        let client=&client;
        let model=&model;
        graph.add_node(name,move |s|{
            let reply=stream_prose(client,model,instructions,s.get("query")?)?;
            Ok([("response".into(),reply.into())].into_iter().collect())
        })?;
    }
    for name in ["billing", "technical", "account", "general"] {
        graph.add_edge(name, "satisfaction")?;
    }
    graph.add_node("satisfaction",|s|{
        let qa=ModelAgent::new(&client,&model,"Review accuracy, empathy, and whether the response resolves the issue. Return APPROVED or ESCALATE followed by a brief reason.");
        let escalate=qa.run(&interaction(s)?)?.text.to_uppercase().contains("ESCALATE");
        Ok([("escalated".into(),escalate.into())].into_iter().collect())
    })?;
    graph.add_branches(
        "satisfaction",
        [("approve", END), ("review", "escalate")],
        |s| {
            Ok(if s.get::<bool>("escalated")? {
                "review"
            } else {
                "approve"
            }
            .into())
        },
    )?;
    graph.add_node("escalate",|s|{
        let reply=stream_prose(&client,&model,"Senior Support Director: address gaps in the previous answer and offer a concrete resolution for this simulated ticket.",interaction(s)?)?;
        Ok([("response".into(),reply.into())].into_iter().collect())
    })?;
    graph.add_edge("escalate", END)?;
    let run = graph
        .compile()?
        .run([("query".into(), query.into())].into_iter().collect(), 4)?;
    println!(
        "Route: {}\n\n{}",
        run.visited.join(" -> "),
        run.state.get::<String>("response")?
    );
    Ok(())
}
