use swarm_ai::{iterative::IterativeProcess, llm::ModelAgent, Task};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let evidence=match args.next() {
        Some(path)=>std::fs::read_to_string(path)?,
        None=>"Fictional case: Northstar Components. Case exhibit A reports revenue of 100 units in year one and 110 in year two. No valuation, competitor or cash flow data was provided.".into()
    };
    let limit = args
        .next()
        .map(|s| s.parse::<usize>())
        .transpose()?
        .unwrap_or(3);
    let (client, model) = ollama()?;
    let analyst = ModelAgent::new(
        &client,
        &model,
        "Analyze the supplied exhibits. Cite each figure and explicitly identify missing evidence.",
    );
    let writer = ModelAgent::new(
        &client,
        &model,
        "Write the investment memo using the analyst's evidence and address every review comment.",
    );
    let reviewer=ModelAgent::new(&client,&model,"You are the managing director. Review the memo against the rubric. Identify missing support explicitly.");
    let tasks=[
        Task{id:"research",description:"Prepare a research brief from the following evidence.\n{evidence}",agent:&analyst,depends_on:&[]},
        Task{id:"memo",description:"Draft seven sections: thesis, financials, peers, risks, catalysts, recommendation, and data limitations. Cite exhibits.",agent:&writer,depends_on:&["research"]},
    ];
    let mut process = IterativeProcess::new(&reviewer);
    process.max_iterations = limit;
    process.quality_criteria="Grade thesis clarity, data grounding, peer comparisons, risk analysis, catalysts, cross-references and completeness from 1 to 5. Approve only when all seven score at least 4. Never fill evidence gaps with invented data.";
    let result = process.run(
        "investment-memo",
        &tasks,
        &[("evidence".into(), evidence)].into(),
    )?;
    for pass in &result.iterations {
        for worker in &pass.workers {
            worker.result.as_ref().map_err(String::as_str)?;
        }
        pass.review.result.as_ref().map_err(String::as_str)?;
    }
    eprintln!(
        "Iterations: {}. Approved: {}.",
        result.iterations.len(),
        result.approved
    );
    println!(
        "{}",
        result
            .final_output()
            .unwrap()
            .as_ref()
            .map_err(String::as_str)?
    );
    Ok(())
}
