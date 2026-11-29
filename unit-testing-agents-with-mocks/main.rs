use schemars::JsonSchema;
use serde::Deserialize;
use swarm_ai::{
    llm::{LlmClient, ModelAgent, ToolCall},
    run_sequential,
    tool_hooks::{Decision, ToolHook},
    Task, TaskOutput,
};
use swarm_ai_rust_examples::ollama;

const CRITERIA: [&str; 5] = [
    "Accuracy",
    "Completeness",
    "Clarity",
    "Evidence",
    "Relevance",
];

struct ContentFilter;
impl ToolHook for ContentFilter {
    fn before(&self, call: &ToolCall) -> Decision {
        let args = serde_json::Value::Object(call.arguments.clone())
            .to_string()
            .to_lowercase();
        for term in ["proprietary", "confidential", "internal-only"] {
            if args.contains(term) {
                return Decision::Deny(format!("Blocked term '{term}' in tool input"));
            }
        }
        Decision::Allow
    }
}

#[derive(Deserialize, JsonSchema)]
struct Evaluation {
    accuracy: i32,
    completeness: i32,
    clarity: i32,
    evidence: i32,
    relevance: i32,
    overall: String,
}

fn scores(output: &TaskOutput) -> Result<([Option<i32>; 5], String), String> {
    if let Ok(e) = output.parse_as::<Evaluation>() {
        return Ok((
            [
                e.accuracy,
                e.completeness,
                e.clarity,
                e.evidence,
                e.relevance,
            ]
            .map(|n| Some(n.clamp(0, 10))),
            e.overall,
        ));
    }
    let raw = output.result.as_ref().map_err(Clone::clone)?.to_lowercase();
    let values = CRITERIA.map(|name| {
        raw.match_indices(&name.to_lowercase()).find_map(|(i, _)| {
            let tail = raw[i + name.len()..]
                .trim_start()
                .strip_prefix(':')?
                .trim_start();
            let digits: String = tail
                .chars()
                .take(2)
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse::<i32>().ok().map(|n| n.min(10))
        })
    });
    Ok((values, String::new()))
}

fn evaluate(client: &dyn LlmClient, model: &str, topic: &str) -> Result<String, String> {
    let mut writer = ModelAgent::new(
        client,
        model,
        "Content Writer. Write accurate technical articles supported by specific examples.",
    );
    writer.max_turns = 1;
    writer.temperature = Some(0.7);
    writer.tool_hooks.push(&ContentFilter);
    let mut evaluator=ModelAgent::new(client,model,"Quality Evaluator. Score each criterion from 0 to 10 and explain the scores in the overall summary.");
    evaluator.max_turns = 1;
    evaluator.temperature = Some(0.2);
    let mut editor=ModelAgent::new(client,model,"Outlier & Edge Case Investigator. Quote specific passages and identify claims that need verification.");
    editor.max_turns = 1;
    editor.temperature = Some(0.3);
    editor.tool_hooks.push(&ContentFilter);

    let write=Task{id:"write",agent:&writer,description:"Write a 300-500 word Markdown article about {topic}. Open with why it matters, give examples in two or three sections, and conclude with a forward-looking statement.",depends_on:&[]};
    let grade = Task {
        id: "evaluate",
        agent: &evaluator,
        description:
            "Score the article for accuracy, completeness, clarity, evidence, and relevance.",
        depends_on: &["write"],
    }
    .with_output_type::<Evaluation>();
    let investigate=Task{id:"investigate",agent:&editor,description:"Write only a section headed '## Outliers and Specific Examples'. Quote the strongest and weakest claims, list three named examples, missing edge cases, and fact-check candidates.",depends_on:&["write","evaluate"]};
    let result = run_sequential(
        "agent-testing",
        &[write, grade.as_task(), investigate],
        &[("topic".into(), topic.into())].into(),
    )
    .map_err(|e| e.to_string())?;
    for output in &result.task_outputs {
        output.result.as_ref().map_err(Clone::clone)?;
    }
    let (values, summary) = scores(&result.task_outputs[1])?;
    let present: Vec<_> = values.iter().flatten().copied().collect();
    let avg = present.iter().sum::<i32>() as f64 / present.len().max(1) as f64;
    let mut lines = vec![format!("Evaluation report for {topic}")];
    for (name, value) in CRITERIA.iter().zip(values) {
        lines.push(format!("{name}: {}/10", value.unwrap_or(0)));
    }
    lines.push(format!(
        "Average: {avg:.1} ({})",
        if avg >= 7.0 { "PASS" } else { "FAIL" }
    ));
    lines.push(summary);
    lines.push(result.task_outputs.into_iter().last().unwrap().result?);
    Ok(lines.join("\n"))
}

fn main() -> Result<(), String> {
    let (client, model) = ollama()?;
    let topic = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    println!(
        "{}",
        evaluate(
            &client,
            &model,
            if topic.is_empty() {
                "the impact of large language models on software engineering"
            } else {
                &topic
            }
        )?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;
    use swarm_ai::dsl::Workflow;
    use swarm_ai::llm::{ChatRequest, ChatResponse, StopReason};

    #[derive(Default)]
    struct MockModel {
        prompts: Mutex<Vec<String>>,
    }
    impl LlmClient for MockModel {
        fn send(&self, request: &ChatRequest) -> Result<ChatResponse, String> {
            let prompt = request.messages.last().unwrap().content.clone();
            let mut prompts = self.prompts.lock().unwrap();
            prompts.push(prompt);
            let text=match prompts.len(){
                1=>"An article about distributed queues.".into(),
                2=>json!({"accuracy":7,"completeness":8,"clarity":9,"evidence":4,"relevance":7,"overall":"Evidence needs work."}).to_string(),
                3=>"## Outliers and Specific Examples\nCheck queue latency.".into(),
                _=>return Err("unexpected model request".into()),
            };
            Ok(ChatResponse {
                model: request.model.clone(),
                text,
                tool_calls: vec![],
                usage: Default::default(),
                stop_reason: StopReason::EndTurn,
            })
        }
    }

    #[test]
    fn mock_model_exercises_all_tasks_and_inclusive_pass_threshold() {
        let mock = MockModel::default();
        let report = evaluate(&mock, "mock", "message queues").unwrap();
        let prompts = mock.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 3);
        assert!(prompts[0].contains("message queues"));
        assert!(
            prompts[1].contains("An article about distributed queues.")
                && prompts[1].contains("JSON schema")
        );
        assert!(
            prompts[2].contains("An article about distributed queues.")
                && prompts[2].contains("Evidence needs work.")
        );
        assert!(
            report.contains("Evidence: 4/10")
                && report.contains("Average: 7.0 (PASS)")
                && report.contains("Check queue latency.")
        );
    }

    #[test]
    fn declarative_writer_and_evaluator_work_with_the_same_mock() {
        let workflow = Workflow::parse(
            include_str!("workflow.yaml"),
            &[("topic".into(), "test queues".into())].into(),
        )
        .unwrap();
        let mock = MockModel::default();
        let result = workflow
            .run(&mock, "mock", &Default::default(), &Default::default())
            .unwrap();
        assert!(result.successful());
        let prompts = mock.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 2);
        assert!(
            prompts[0].contains("test queues")
                && prompts[1].contains("An article about distributed queues.")
        );
    }

    #[test]
    fn text_scores_are_case_insensitive_clamped_and_optional() {
        let output = |text: &str| TaskOutput {
            task_id: "evaluate".into(),
            result: Ok(text.into()),
        };
        assert_eq!(
            scores(&output("ACCURACY : 18/10 - high\nClarity: 6"))
                .unwrap()
                .0,
            [Some(10), None, Some(6), None, None]
        );
        assert_eq!(scores(&output("")).unwrap().0, [None; 5]);
    }

    #[test]
    fn filter_checks_nested_tool_arguments_case_insensitively() {
        for term in ["PROPRIETARY", "internal-only", "Confidential", "public"] {
            let call = ToolCall {
                id: "a".into(),
                name: "lookup".into(),
                arguments: json!({"args":{"query":term}}).as_object().unwrap().clone(),
            };
            assert_eq!(
                matches!(ContentFilter.before(&call), Decision::Allow),
                term == "public"
            );
        }
    }
}
