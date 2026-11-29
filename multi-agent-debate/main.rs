use serde_json::json;
use swarm_ai::{
    graph::{SwarmGraph, END, START},
    state::{Channel, StateSchema},
};
use swarm_ai_rust_examples::{ollama, stream_prose_at_temperature};

const ROUNDS: i64 = 3;

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let proposition = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let proposition = if proposition.is_empty() {
        "AI will create more jobs than it eliminates".into()
    } else {
        proposition
    };
    let schema = StateSchema::default()
        .channel("proposition", Channel::replace(None))
        .channel("debate_log", Channel::appender(true))
        .channel("round", Channel::counter())
        .channel("proponent_arg", Channel::replace(Some("".into())))
        .channel("opponent_arg", Channel::replace(Some("".into())))
        .channel("verdict", Channel::replace(None));
    let mut graph = SwarmGraph::new(schema);
    for (name, side, previous, output) in [
        ("proponent", "FOR", "opponent_arg", "proponent_arg"),
        ("opponent", "AGAINST", "proponent_arg", "opponent_arg"),
    ] {
        let client = &client;
        let model = &model;
        graph.add_node(name,move |s|{
            let round=s.get::<i64>("round")?+1;
            let proposition:String=s.get("proposition")?;
            let prior:String=s.get(previous)?;
            let assignment=if round==1 && name=="proponent" {
                "Open with at least two points supported by evidence or reasoning.".into()
            }else{format!("Rebut the following argument directly and advance a new point.\n\n{prior}")};
            let role=format!("Debate {name}. Argue {side} the proposition in 150–250 words. Use concrete examples and identify uncertainty in the evidence.");
            eprintln!("\nRound {round} — {name}");
            let argument=stream_prose_at_temperature(client,model,&role,format!("Round {round} of {ROUNDS}. Proposition: {proposition}\n\n{assignment}"),Some(0.7))?;
            let entry=format!("=== Round {round} - {name} ({side}) ===\n{argument}");
            let mut update=serde_json::Map::from_iter([(output.into(),argument.into()),("debate_log".into(),json!([entry]))]);
            if name=="opponent"{update.insert("round".into(),1.into());}
            Ok(update)
        })?;
    }
    graph.add_node("judge",|s|{
        let transcript=s.get::<Vec<String>>("debate_log")?.join("\n\n");
        let topic:String=s.get("proposition")?;
        eprintln!("\nJudge's verdict");
        let verdict=stream_prose_at_temperature(&client,&model,"Neutral debate judge. Evaluate evidence quality, logical coherence, rebuttal effectiveness and persuasion.",format!("Proposition: {topic}\n\n{transcript}\n\nGive SCORES (0–100 for each side), WINNER (PROPONENT or OPPONENT), and REASONING (2–3 paragraphs citing specific arguments from each side)."),Some(0.3))?;
        Ok([("debate_log".into(),json!([format!("=== JUDGE'S VERDICT ===\n{verdict}")])),("verdict".into(),verdict.into())].into_iter().collect())
    })?;
    graph.add_edge(START, "proponent")?;
    graph.add_edge("proponent", "opponent")?;
    graph.add_branches(
        "opponent",
        [("continue", "proponent"), ("finish", "judge")],
        |s| {
            Ok(if s.get::<i64>("round")? < ROUNDS {
                "continue"
            } else {
                "finish"
            }
            .into())
        },
    )?;
    graph.add_edge("judge", END)?;
    let run = graph.compile()?.run(
        [("proposition".into(), proposition.into())]
            .into_iter()
            .collect(),
        (2 * ROUNDS + 1) as usize,
    )?;
    println!(
        "{}",
        run.state.get::<Vec<String>>("debate_log")?.join("\n\n")
    );
    Ok(())
}
