use std::sync::Mutex;
use swarm_ai::{
    llm::{Message, ModelAgent, Role},
    plan::Status,
    reminder::{ReminderChannel, Severity},
    task_list::TaskList,
};
use swarm_ai_rust_examples::{ollama, task_tools::TaskTool};
fn tick(list: &TaskList, notes: &ReminderChannel, final_turn: bool) -> Result<(), String> {
    let pending = list.tasks(Some(Status::Proposed)).count();
    let active = list.tasks(Some(Status::Approved)).count();
    let done = list.tasks(Some(Status::Executed)).count();
    let total = pending + active + done + list.tasks(Some(Status::Rejected)).count();
    if total >= 7 {
        notes.post_once(
            "task-list",
            &format!("You drafted {total} tasks. Consider combining related tasks."),
            Severity::Warn,
        )?;
    }
    let note=match (final_turn,pending,active,done){
        (false,1..,0,0)=>Some((Severity::Info,format!("You have {pending} pending tasks and none in progress. Execute them one at a time with task_update."))),
        (false,_,2..,_)=>Some((Severity::Warn,format!("There are {active} tasks in progress. Finish one before starting another."))),
        (true,_,_,_) if total>0 && done==total=>Some((Severity::Info,format!("All {total} tasks are now complete. Summarise your work and any follow-ups."))),
        (true,_,_,_) if pending+active>0=>Some((Severity::Warn,format!("There are {pending} pending and {active} in-progress tasks. Finish or explicitly cancel them."))),
        _=>None,
    };
    if let Some((severity, message)) = note {
        notes.post("task-list", &message, severity)?;
    }
    Ok(())
}
fn main() -> Result<(), String> {
    let goal = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let goal = if goal.is_empty() {
        "Plan a three-day trip to Tokyo."
    } else {
        &goal
    };
    let (client, model) = ollama()?;
    let mut list = TaskList::default();
    list.channel
        .add_listener(|_, entry| println!("{:?} {}", entry.status, entry.payload["description"]));
    let list = Mutex::new(list);
    let notes = ReminderChannel::default();
    notes.add_listener(|n| println!("Reminder from {}: {}", n.source, n.message));
    let create = TaskTool::Create(&list);
    let update = TaskTool::Update(&list);
    let mut agent=ModelAgent::new(&client,&model,"Manage the goal with task_create and task_update. Act on the harness reminders at the start of each new user turn.");
    agent.tools = vec![&create, &update];
    agent.max_turns = 40;
    let mut history = vec![Message::text(Role::System, agent.instructions)];
    let mut decorated = 0;
    let mut final_reply = String::new();
    for (turn, prompt) in [
        format!("{goal}\nCreate 5–7 tasks. Leave them pending until the next turn."),
        "Continue with the plan.".into(),
        "Wrap up the work and describe any remaining tasks.".into(),
    ]
    .iter()
    .enumerate()
    {
        if turn > 0 {
            tick(&list.lock().unwrap(), &notes, turn == 2)?;
        }
        let message = notes.prepend(prompt);
        if message.starts_with("<system-reminder>") {
            decorated += 1;
        }
        history.push(Message::text(Role::User, message));
        let (reply, next) = agent.run_messages(history)?;
        history = next;
        final_reply = reply.text;
        println!("Turn {}: {}", turn + 1, final_reply);
    }
    let list = list.lock().unwrap();
    print!("{}", list.render("## Tasks", false));
    let summary = final_reply.to_lowercase();
    if decorated != 2
        || list.tasks(None).count() == 0
        || list.tasks(None).any(|e| e.status.active())
        || ![
            "complete",
            "summary",
            "summar",
            "accomplish",
            "finished",
            "done",
        ]
        .iter()
        .any(|word| summary.contains(word))
    {
        return Err("expected two decorated turns, terminal tasks and a final summary".into());
    }
    Ok(())
}
