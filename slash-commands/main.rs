use swarm_ai::{
    llm::ModelAgent,
    slash::{Route, SlashRegistry, SlashSkill},
};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let ask = |instructions: &str, input: &str| {
        let (client, model) = ollama()?;
        ModelAgent::new(&client, &model, instructions)
            .run(input)
            .map(|reply| reply.text)
    };
    let mut registry = SlashRegistry::default();
    registry.register_strict(SlashSkill::help("help")?)?;
    registry.register_strict(SlashSkill::new(
        "summarise",
        "summarise a passage in one or two sentences",
        |args| {
            if args.trim().is_empty() {
                return Ok("Usage: /summarise <text>".into());
            }
            ask(
                "Summarise the passage in one or two short sentences in plain prose.",
                args,
            )
        },
    )?)?;
    registry.register_strict(SlashSkill::new(
        "translate",
        "translate text to the given language",
        |args| {
            let Some((lang, text)) = args.trim().split_once(char::is_whitespace) else {
                return Ok("Usage: /translate <language> <text>".into());
            };
            ask(
                &format!("Translate the text to {lang}. Output only the translation."),
                text.trim_start(),
            )
        },
    )?)?;
    let mut inputs = std::env::args().skip(1).collect::<Vec<_>>();
    if inputs.is_empty() {
        inputs=["/help","/summarise The mitochondrion is a double-membrane-bound organelle found in most eukaryotic cells. It generates ATP through oxidative phosphorylation and is often called the powerhouse of the cell.","/translate French Hello, world!","/nonexistent something","Tell me a haiku about coffee."].map(String::from).into();
    }
    for input in inputs {
        match registry.route(&input)? {
            Route::Executed { name, output } => println!("[skill: /{name}]\n{output}"),
            Route::Unknown(name) => println!("[unknown command: /{name}]"),
            Route::PassThrough(text) => println!("[passthrough]\n{}", ask("", text)?),
        }
    }
    Ok(())
}
