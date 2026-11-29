use std::{fs, path::PathBuf};
use swarm_ai::{calculator::Calculator, csv_analysis::CsvAnalysis, llm::ModelAgent};
use swarm_ai_rust_examples::ollama;

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let output = PathBuf::from("output");
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let path = match std::env::args_os().nth(1) {
        Some(path) => PathBuf::from(path),
        None => {
            let sample = output.join("sample_data.csv");
            fs::write(&sample, include_bytes!("sample.csv")).map_err(|e| e.to_string())?;
            sample
        }
    };
    let dataset = CsvAnalysis::from_path(path)?;
    let mut engineer = ModelAgent::new(
        &client,
        &model,
        "Data Engineer. Use csv_analysis to inspect the selected dataset and report exact values.",
    );
    engineer.tools.push(&dataset);
    let profile=engineer.run("Use describe, stats and head (5 rows). Produce a data dictionary, shape, quality assessment with missing and duplicate counts, sample, and initial observations.")?.text;
    let mut analyst=ModelAgent::new(&client,&model,"Data Scientist. Check statistics and segment counts with csv_analysis. Use calculator for derived metrics.");
    analyst
        .tools
        .extend([&dataset as &dyn swarm_ai::llm::Tool, &Calculator]);
    let analysis=analyst.run(&format!("Report descriptive statistics, categorical distributions, segment comparisons and outliers beyond two standard deviations. Cite specific tool results.\nData profile:\n{profile}"))?.text;
    let writer = ModelAgent::new(
        &client,
        &model,
        "Business Analyst. Write the full Markdown report for decision makers.",
    );
    let report=writer.run(&format!("Include an executive summary, dataset overview, key metrics tables, segment analysis, trends, recommendations tied to metrics, and data quality limitations.\nProfile:\n{profile}\nAnalysis:\n{analysis}"))?.text;
    fs::write(output.join("data_pipeline_report.md"), &report).map_err(|e| e.to_string())?;
    let mut investigator=ModelAgent::new(&client,&model,"Outlier Investigator. Inspect records using csv_analysis and calculate deviations with calculator.");
    investigator.tools = analyst.tools;
    let outliers=investigator.run(&format!("Write a section headed '## Outliers and Specific Examples'. Cite exact records, deviations from group means, unusual groups, edge cases and business implications.\nReport:\n{report}\nAnalysis:\n{analysis}"))?.text;
    fs::write(output.join("data_pipeline_outliers.md"), outliers).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}
