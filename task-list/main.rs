use serde_json::{json, Map, Value};
use std::sync::Mutex;
use swarm_ai::{
    llm::{ModelAgent, Tool, ToolDefinition},
    plan::Status,
    task_list::{TaskItem, TaskList},
};
use swarm_ai_rust_examples::ollama;

enum TaskTool<'a> {
    Create(&'a Mutex<TaskList>),
    Update(&'a Mutex<TaskList>),
}
impl Tool for TaskTool<'_> {
    fn definition(&self) -> ToolDefinition {
        let (name, description, parameters) = match self {
            Self::Create(_) => (
                "task_create",
                "Create a pending task and return its ID.",
                json!({"type":"object","required":["description"],"properties":{"description":{"type":"string"},"activeForm":{"type":"string"},"parentTaskId":{"type":"string"}}}),
            ),
            Self::Update(_) => (
                "task_update",
                "Update a task using its returned ID.",
                json!({"type":"object","required":["taskId","status"],"properties":{"taskId":{"type":"string"},"status":{"enum":["start","complete","cancel"],"type":"string"},"resultNote":{"type":"string"}}}),
            ),
        };
        ToolDefinition {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }
    fn invoke(&self, args: &Map<String, Value>) -> Result<String, String> {
        let field = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        };
        let result = match self {
            Self::Create(list) => {
                let mut item = TaskItem::new(field("description").unwrap_or_default());
                item.active_form = field("activeForm").map(str::to_owned);
                item.parent_task_id = field("parentTaskId").map(str::to_owned);
                list.lock()
                    .unwrap()
                    .create(item, None)
                    .map(|id| format!("Created task {id}"))
            }
            Self::Update(list) => {
                let id = field("taskId").unwrap_or_default();
                let status = field("status").unwrap_or_default().trim().to_lowercase();
                let mut list = list.lock().unwrap();
                match status.as_str() {
                    "start" => list.start(id),
                    "complete" => list.complete(id, field("resultNote")),
                    "cancel" => {
                        list.cancel(id, field("resultNote").unwrap_or("cancelled by agent"))
                    }
                    _ => Err("expected start, complete, or cancel".into()),
                }
                .map(|()| format!("Task {id} -> {status}"))
            }
        };
        Ok(result.unwrap_or_else(|error| format!("Error: {error}")))
    }
}
fn main() -> Result<(), String> {
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let prompt = if prompt.is_empty() {
        "Plan a 3-day trip to Tokyo for a first-time visitor."
    } else {
        &prompt
    };
    let (client, model) = ollama()?;
    let mut list = TaskList::default();
    list.channel
        .add_listener(|_, e| println!("{:?} {}", e.status, e.payload["description"]));
    let list = Mutex::new(list);
    let create = TaskTool::Create(&list);
    let update = TaskTool::Update(&list);
    let mut agent=ModelAgent::new(&client,&model,"Create 4 to 7 tasks first with task_create and an activeForm. Use the returned IDs. For each task call task_update to start, do the work in prose, and complete it with a concrete resultNote.");
    agent.tools = vec![&create, &update];
    agent.max_turns = 40;
    println!("{}", agent.run(prompt)?.text);
    let list = list.lock().unwrap();
    print!("{}", list.render("## Tasks", false));
    let total = list.tasks(None).count();
    let completed = list.tasks(Some(Status::Executed)).count();
    let active = list.tasks(Some(Status::Approved)).count();
    println!("Tasks: {total}, completed: {completed}, in progress: {active}");
    if total < 3 || completed == 0 || active != 0 {
        return Err("task list quality checks failed".into());
    }
    Ok(())
}
