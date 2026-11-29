use std::{fmt::Write, fs};
use swarm_ai::{
    diagram::tasks_mermaid,
    graph::{SwarmGraph, END, START},
    run_sequential,
    state::{Channel, StateSchema, Update},
    Task, TaskOutput,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let research = |_: &str, _: &[&TaskOutput]| Ok("12 requests, 3 retries".into());
    let analyze = |_: &str, context: &[&TaskOutput]| {
        Ok(format!(
            "Retry analysis based on {}",
            context[0].result.as_ref().map_err(String::as_str)?
        ))
    };
    let write = |_: &str, context: &[&TaskOutput]| {
        Ok(format!(
            "Report: {}",
            context[0].result.as_ref().map_err(String::as_str)?
        ))
    };
    let pipeline = [
        Task {
            id: "research",
            description: "Gather request counts",
            agent: &research,
            depends_on: &[],
        },
        Task {
            id: "analyze",
            description: "Analyze retries",
            agent: &analyze,
            depends_on: &["research"],
        },
        Task {
            id: "write",
            description: "Write the report",
            agent: &write,
            depends_on: &["analyze"],
        },
    ];
    let diamond = [
        Task {
            id: "market",
            description: "Market analyst",
            agent: &research,
            depends_on: &[],
        },
        Task {
            id: "technical",
            description: "Technical analyst",
            agent: &research,
            depends_on: &[],
        },
        Task {
            id: "financial",
            description: "Financial analyst",
            agent: &research,
            depends_on: &[],
        },
        Task {
            id: "synthesis",
            description: "Synthesize findings",
            agent: &write,
            depends_on: &["market", "technical", "financial"],
        },
    ];
    let mut router = SwarmGraph::new(StateSchema::permissive());
    for name in ["classify", "billing", "technical", "general", "respond"] {
        router.add_node(name, |_| Ok(Update::new()))?;
    }
    router.add_edge(START, "classify")?;
    router.add_branches(
        "classify",
        [
            ("billing", "billing"),
            ("technical", "technical"),
            ("general", "general"),
        ],
        |s| s.get("category"),
    )?;
    for name in ["billing", "technical", "general"] {
        router.add_edge(name, "respond")?;
    }
    router.add_edge("respond", END)?;
    let mut refinement =
        SwarmGraph::new(StateSchema::default().channel("attempt", Channel::counter()));
    refinement.add_node("draft", |_| {
        Ok([("attempt".into(), 1.into())].into_iter().collect())
    })?;
    refinement.add_node("review", |_| Ok(Update::new()))?;
    refinement.add_edge(START, "draft")?;
    refinement.add_edge("draft", "review")?;
    refinement.add_branches("review", [("approve", END), ("revise", "draft")], |s| {
        Ok(if s.get::<u32>("attempt")? > 1 {
            "approve"
        } else {
            "revise"
        }
        .into())
    })?;
    let mut document = String::from("# Workflow diagrams\n");
    for (name, diagram) in [
        ("Sequential pipeline", tasks_mermaid(&pipeline)?),
        ("Parallel diamond", tasks_mermaid(&diamond)?),
        ("Conditional router", router.compile()?.mermaid()),
        ("Iterative loop", refinement.compile()?.mermaid()),
    ] {
        writeln!(document, "\n## {name}\n\n```mermaid\n{diagram}```")?;
    }
    fs::create_dir_all("output")?;
    fs::write("output/workflow_diagrams.md", &document)?;
    println!("{document}");
    let run = run_sequential("visualization", &pipeline, &Default::default())?;
    println!(
        "{}",
        run.final_output()
            .unwrap()
            .as_ref()
            .map_err(String::as_str)?
    );
    Ok(())
}
