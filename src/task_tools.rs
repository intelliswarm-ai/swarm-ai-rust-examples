use serde_json::{json, Map, Value};
use std::sync::Mutex;
use swarm_ai::{
    llm::{Tool, ToolDefinition},
    task_list::{TaskItem, TaskList},
};

pub enum TaskTool<'a> {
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
