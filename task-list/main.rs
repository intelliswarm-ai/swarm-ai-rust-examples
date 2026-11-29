use std::sync::Mutex;
use swarm_ai::{llm::ModelAgent, plan::Status, task_list::TaskList};
use swarm_ai_rust_examples::{ollama, task_tools::TaskTool};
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
