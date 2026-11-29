//! Exercise the actual binaries and HTTP wire format without an installed model.
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn reply(stream: TcpStream, body: &str, stall: bool, native: bool) -> Value {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut header = String::new();
    reader.read_line(&mut header).unwrap();
    let route = if native {
        "POST /v1/messages "
    } else {
        "POST /api/chat "
    };
    assert!(header.starts_with(route));
    let mut authenticated = false;
    let mut length = 0;
    loop {
        header.clear();
        assert!(reader.read_line(&mut header).unwrap() > 0);
        if header == "\r\n" {
            break;
        }
        if let Some((key, value)) = header.split_once(':') {
            if key.eq_ignore_ascii_case("x-api-key") {
                authenticated = value.trim() == "fixture-key";
            }
            if key.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
    }
    assert_eq!(authenticated, native);
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).unwrap();
    let request = serde_json::from_slice(&bytes).unwrap();
    if stall {
        thread::sleep(Duration::from_millis(3500));
        return request;
    }
    write!(
        reader.get_mut(),
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
    .unwrap();
    request
}

fn run(bin: &str, responses: Vec<String>, cwd: &std::path::Path) -> (Vec<Value>, String) {
    run_fixture(bin, responses, cwd, None)
}
fn run_fixture(
    bin: &str,
    responses: Vec<String>,
    cwd: &std::path::Path,
    stall_at: Option<usize>,
) -> (Vec<Value>, String) {
    run_with_args(bin, responses, cwd, stall_at, &[])
}

fn run_with_args(
    bin: &str,
    responses: Vec<String>,
    cwd: &std::path::Path,
    stall_at: Option<usize>,
    args: &[&str],
) -> (Vec<Value>, String) {
    run_configured(bin, responses, cwd, stall_at, args, &[])
}
fn run_configured(
    bin: &str,
    responses: Vec<String>,
    cwd: &std::path::Path,
    stall_at: Option<usize>,
    args: &[&str],
    env: &[(&str, &str)],
) -> (Vec<Value>, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let fixture_url = format!("http://{}", listener.local_addr().unwrap());
    let child = Command::new(bin)
        .args(args)
        .envs(env.iter().copied())
        .env(
            "OLLAMA_BASE_URL",
            format!("http://{}", listener.local_addr().unwrap()),
        )
        .env("ANTHROPIC_BASE_URL", &fixture_url)
        .env("ANTHROPIC_API_KEY", "fixture-key")
        .env("ANTHROPIC_MODEL", "native-fixture")
        .env("OLLAMA_MODEL", "fixture")
        .env("NO_PROXY", "127.0.0.1")
        .env_remove("OLLAMA_NUM_CTX")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("GOOGLE_SEARCH_ENGINE_ID")
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut requests = Vec::new();
    for response in responses {
        let start = Instant::now();
        let stream = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(5) =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("example did not connect: {e}"),
            }
        };
        let native = bin == env!("CARGO_BIN_EXE_citation-required-pipeline")
            || bin == env!("CARGO_BIN_EXE_llm-client-spi") && requests.len() == 1;
        requests.push(reply(
            stream,
            &response,
            stall_at == Some(requests.len()),
            native,
        ));
    }
    drop(listener);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    (requests, String::from_utf8(output.stdout).unwrap())
}

fn answer(text: &str) -> String {
    json!({"message":{"role":"assistant","content":text},"done":true}).to_string()
}

#[test]
fn handoff_writes_the_editor_output_and_receives_research() {
    let dir = std::env::temp_dir().join(format!(
        "swarm-example-handoff-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let (requests, output) = run(
        env!("CARGO_BIN_EXE_agent-to-agent-task-handoff"),
        vec![answer("research note"), answer("# Article")],
        &dir,
    );
    assert!(requests[1]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("research note"));
    assert_eq!(
        fs::read_to_string(dir.join(output.trim())).unwrap(),
        "# Article"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn streaming_delivers_multiple_deltas() {
    let frames = [
        json!({"message":{"content":"hello "},"done":false}),
        json!({"message":{"content":"there"},"done":true,"eval_count":2}),
    ]
    .map(|v| v.to_string())
    .join("\n");
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_streaming-real-time-responses"),
        vec![frames],
        &std::env::temp_dir(),
    );
    assert_eq!(stdout, "hello there\n");
    assert_eq!(requests[0]["stream"], true);
}

#[test]
fn tool_result_returns_with_ollama_tool_name() {
    let call = json!({"done":true,"message":{"content":"","tool_calls":[{"function":{"name":"word_count","arguments":{"text":"a b c"}}}]}}).to_string();
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_agent-with-tool-calling"),
        vec![call, answer("three")],
        &std::env::temp_dir(),
    );
    assert_eq!(stdout, "three\n");
    assert_eq!(requests[0]["tools"][0]["function"]["name"], "word_count");
    let last = requests[1]["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "tool");
    assert_eq!(last["tool_name"], "word_count");
    assert_eq!(last["content"], "3");
}

#[test]
fn reviewer_feedback_reaches_the_next_memo_pass() {
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_iterative-investment-memo-refinement"),
        vec![
            answer("notes"),
            answer("draft"),
            answer("NEEDS_REFINEMENT: cite exhibit A"),
            answer("cited notes"),
            answer("final memo"),
            answer("APPROVED"),
        ],
        &std::env::temp_dir(),
    );
    assert!(requests[3]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("cite exhibit A"));
    assert!(requests[4]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("cited notes"));
    assert_eq!(stdout, "final memo\n");
}

#[test]
fn shared_context_reaches_all_three_specialists() {
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_shared-context-between-agents"),
        vec![answer("definition"), answer("causes"), answer("action")],
        &std::env::temp_dir(),
    );
    for req in &requests {
        assert!(req["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("event sourcing for engineering leaders"));
    }
    let advisor = requests[2]["messages"][1]["content"].as_str().unwrap();
    assert!(advisor.contains("WHAT:\ndefinition") && advisor.contains("WHY:\ncauses"));
    assert!(stdout.contains("## SO WHAT\n\naction"));
}

#[test]
fn scored_graph_revises_before_finalizing_and_appending_outliers() {
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_evaluator-optimizer-feedback-loop"),
        vec![
            answer("draft"),
            answer(r#"{"score":65,"priority_fix":"add examples"}"#),
            answer("revised"),
            answer(r#"{"score":82,"priority_fix":"polish"}"#),
            answer("polished"),
            answer("## Outliers and Specific Examples"),
        ],
        &std::env::temp_dir(),
    );
    assert!(requests[2]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("add examples"));
    assert!(requests[3]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("iteration 2"));
    assert_eq!(stdout, "polished\n\n## Outliers and Specific Examples\n");
}

#[test]
fn yaml_configures_model_requests_and_task_handoff() {
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_yaml-workflow-definition"),
        vec![answer("finding"), answer("brief")],
        &std::env::temp_dir(),
    );
    assert_eq!(requests[0]["options"]["temperature"], 0.2);
    assert!(requests[0]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("agent frameworks"));
    let editor = requests[1]["messages"][1]["content"].as_str().unwrap();
    assert!(editor.contains("Rust developers") && editor.contains("research:\nfinding"));
    assert_eq!(stdout, "brief\n");
}

#[test]
fn transient_denial_is_retried_and_budget_exhaustion_preserves_status() {
    let call=json!({"done":true,"message":{"tool_calls":[{"function":{"name":"service_status","arguments":{}}}]}}).to_string();
    let usage=json!({"done":true,"message":{"content":"summary"},"prompt_eval_count":49999,"eval_count":1}).to_string();
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_error-handling-and-recovery"),
        vec![
            call.clone(),
            call,
            answer("healthy"),
            usage,
            answer("inspect logs"),
        ],
        &std::env::temp_dir(),
    );
    assert!(
        requests[1]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .starts_with("Tool execution denied:")
    );
    assert_eq!(
        requests[2]["messages"].as_array().unwrap().last().unwrap()["content"],
        "healthy"
    );
    assert!(
        stdout.contains("budget exceeded at 50000 tokens")
            && stdout.contains("Retained status: healthy")
            && stdout.contains("Next check: inspect logs")
    );
}

#[test]
fn slow_provider_keeps_the_previous_status() {
    let (_, stdout) = run_fixture(
        env!("CARGO_BIN_EXE_error-handling-and-recovery"),
        vec![answer("healthy"), answer("summary"), String::new()],
        &std::env::temp_dir(),
        Some(2),
    );
    assert!(
        stdout.contains("Next check unavailable:") && stdout.contains("Retained status: healthy"),
        "{stdout}"
    );
    assert!(stdout.to_lowercase().contains("timeout"), "{stdout}");
}

#[test]
fn hierarchical_market_analysis_assigns_research_and_saves_manager_synthesis() {
    let cwd = std::env::temp_dir().join(format!(
        "swarm-market-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&cwd).unwrap();
    let call=json!({"done":true,"message":{"tool_calls":[{"function":{"name":"web_search","arguments":{"query":"cloud infrastructure"}}}]}}).to_string();
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_competitive-market-analysis"),
        vec![
            answer("PLAN-MARKER"),
            call,
            answer("RESEARCH-MARKER"),
            answer("COMPARE-MARKER"),
            answer("STRATEGY-MARKER"),
            answer("DRAFT-MARKER"),
            answer("# Manager report"),
        ],
        &cwd,
    );
    let user = |i: usize| requests[i]["messages"][1]["content"].as_str().unwrap();
    assert!(user(0).contains("Market Researcher") && user(0).contains("cloud infrastructure"));
    assert!(requests[1]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("Market Researcher"));
    assert!(
        requests[2]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("not configured")
    );
    assert!(user(3).contains("PLAN-MARKER") && user(3).contains("RESEARCH-MARKER"));
    assert!(user(4).contains("COMPARE-MARKER") && !user(4).contains("RESEARCH-MARKER"));
    for marker in [
        "RESEARCH-MARKER",
        "COMPARE-MARKER",
        "STRATEGY-MARKER",
        "DRAFT-MARKER",
    ] {
        assert_eq!(user(6).matches(marker).count(), 1);
    }
    assert!(!user(6).contains("PLAN-MARKER"));
    assert_eq!(stdout, "# Manager report\n");
    assert_eq!(
        fs::read_to_string(cwd.join("output/competitive_analysis_report.md")).unwrap(),
        "# Manager report"
    );
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn three_agents_recall_findings_across_separate_calls() {
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_conversation-memory-persistence"),
        vec![
            answer("collector finding: batteries"),
            answer("index category: storage"),
            answer("synthesis: compare storage costs"),
        ],
        &std::env::temp_dir(),
    );
    let recalled = requests[2]["messages"][1]["content"].as_str().unwrap();
    assert!(
        recalled.contains("collector finding: batteries")
            && recalled.contains("index category: storage")
    );
    assert!(recalled.contains("<<<UNTRUSTED_DATA source=\"memory\">>>"));
    assert!(
        stdout.contains("6 shared memories") && stdout.contains("Recent entries for indexer: 2")
    );
}

#[test]
fn typed_extraction_handles_nested_records_and_receipt_items() {
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_typed-structured-output"),
        vec![
            answer(r#"{"vendor":"Acme","total":1249,"currency":"USD","dueDate":"2026-05-15"}"#),
            answer(
                r#"{"name":"Jane","email":"jane@acme.test","billingAddress":{"street":"Baker Street","city":"London","country":"UK"}}"#,
            ),
            answer(
                r#"{"orderId":"ORD-9912","items":[{"description":"Widget A","quantity":3,"unitPrice":4.5}],"total":13.5}"#,
            ),
        ],
        &std::env::temp_dir(),
    );
    assert!(requests[1]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("billingAddress"));
    assert!(
        out.contains("1249.00 USD")
            && out.contains("London, UK")
            && out.contains("Widget A x3 @ 4.50")
    );
}

#[test]
fn quickstart_returns_the_calculated_discount_to_the_model() {
    let call=json!({"done":true,"message":{"tool_calls":[{"function":{"name":"calculator","arguments":{"expression":"4.75*13*0.82"}}}]}}).to_string();
    let (requests, stdout) = run(
        env!("CARGO_BIN_EXE_quickstart-template"),
        vec![call, answer("The total is $50.64.")],
        &std::env::temp_dir(),
    );
    let tool = requests[1]["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(tool["tool_name"], "calculator");
    let price: f64 = tool["content"].as_str().unwrap().parse().unwrap();
    assert!((price - 50.635).abs() < 1e-9);
    assert!(stdout.contains("$50.64"));
}

#[test]
fn composite_yaml_example_runs_three_processes_to_approval() {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/yaml-workflow-definition/composite.yaml"
    );
    let responses = [
        "first finding",
        "first gap",
        "first brief",
        "manager plan",
        "second finding",
        "second gap",
        "second brief",
        "manager synthesis",
        "final finding",
        "final gap",
        "final brief",
        "APPROVED",
    ];
    let (requests, stdout) = run_with_args(
        env!("CARGO_BIN_EXE_yaml-workflow-definition"),
        responses.map(answer).to_vec(),
        &std::env::temp_dir(),
        None,
        &["Rust", source],
    );
    assert!(requests[4]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("first brief"));
    assert!(requests[8]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("manager synthesis"));
    assert!(requests[11]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("Distinguish established findings"));
    assert_eq!(stdout, "final brief\n");
}

#[test]
fn rejected_deployment_reaches_replanner_and_amendments_are_gated() {
    let amendments = json!({"newEntries":[{"summary":"Review metrics","risk":"low"},{"summary":"Rollback production","risk":"high"}],"supersessions":[],"rationale":"deployment held"});
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_evolving-plan-loop"),
        vec![
            answer("Latency high\nHOLD"),
            answer(&amendments.to_string()),
        ],
        std::path::Path::new("."),
    );
    assert!(requests[1].to_string().contains("Latency high"));
    assert!(out.contains("Approved replanner:llm \"Review metrics\""));
    assert!(out.contains("Proposed replanner:llm \"Rollback production\""));
    assert!(out.contains("tool:deploy:MEDIUM observations=2"));
}

#[test]
fn auditor_proceed_completes_the_deployment() {
    let (_, out) = run(
        env!("CARGO_BIN_EXE_evolving-plan-loop"),
        vec![answer("Stable metrics\nPROCEED")],
        std::path::Path::new("."),
    );
    assert!(out.contains("Executed tool:deploy \"promote_prod\""));
}

#[test]
fn canary_signal_resumes_model_with_external_metrics() {
    let call=json!({"done":true,"message":{"content":"","tool_calls":[{"function":{"name":"wait_for_signal","arguments":{"signalKey":"deploy.canary.healthy","reason":"inspect metrics","timeoutSeconds":10}}}]}}).to_string();
    let started = Instant::now();
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_wait-for-signal"),
        vec![call, answer("Promote: p99=42ms and zero errors.")],
        &std::env::temp_dir(),
    );
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert!(
        requests[1]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("5/5 cells green")
    );
    assert!(out.contains("Completed 1 wait; dropped signals: 0"));
}

#[test]
fn typed_history_records_failed_calculation_and_successful_clock() {
    let call=json!({"done":true,"message":{"content":"","tool_calls":[{"function":{"name":"calculator","arguments":{"expression":"1/0"}}},{"function":{"name":"current_time","arguments":{"zone":"Asia/Tokyo"}}}]}}).to_string();
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_typed-message-history"),
        vec![call, answer("The calculation failed. Tokyo is UTC+9.")],
        &std::env::temp_dir(),
    );
    assert!(out.contains("[tool_err]"));
    assert!(out.contains("calculator calls: 1, errors: 1"));
    assert!(
        requests[1]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .ends_with("+09:00")
    );
}

#[test]
fn support_triage_routes_specialists_and_escalates_the_original_ticket() {
    let bin = env!("CARGO_BIN_EXE_customer-support-routing");
    for (label, node) in [
        ("ACCOUNT", "account"),
        ("TECHNICAL", "technical"),
        ("UNRECOGNIZED", "general"),
    ] {
        let escalate = node == "general";
        let mut responses = vec![
            answer(label),
            answer("initial proposal"),
            answer(if escalate {
                "ESCALATE: unresolved"
            } else {
                "APPROVED"
            }),
        ];
        if escalate {
            responses.push(answer("director resolution"));
        }
        let (requests, stdout) = run_with_args(
            bin,
            responses,
            &std::env::temp_dir(),
            None,
            &["custom support ticket"],
        );
        assert!(stdout.contains(&format!("classify -> {node} -> satisfaction")));
        assert_eq!(requests[1]["stream"], true);
        assert!(requests[2]["messages"]
            .to_string()
            .contains("initial proposal"));
        if escalate {
            assert!(stdout.contains("satisfaction -> escalate"));
            assert!(stdout.contains("director resolution"));
            assert!(requests[3]["messages"]
                .to_string()
                .contains("custom support ticket"));
        }
    }
}

#[test]
fn billing_specialist_fetches_mock_account_before_qa() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/users/1", server.local_addr().unwrap());
    let account = thread::spawn(move || {
        let (mut client, _) = server.accept().unwrap();
        let mut request = String::new();
        BufReader::new(&client).read_line(&mut request).unwrap();
        assert!(request.starts_with("GET /users/1 "));
        let body = r#"{"name":"Morgan","company":{"name":"Example Co"}}"#;
        write!(
            client,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let call=json!({"done":true,"message":{"content":"","tool_calls":[{"function":{"name":"http_request","arguments":{"method":"GET","url":url}}}]}}).to_string();
    let (req, out) = run_configured(
        env!("CARGO_BIN_EXE_customer-support-routing"),
        vec![
            answer("BILLING"),
            call,
            answer("Morgan at Example Co: here is your resolution."),
            answer("APPROVED"),
        ],
        &std::env::temp_dir(),
        None,
        &[],
        &[("SUPPORT_ACCOUNT_URL", &url)],
    );
    account.join().unwrap();
    assert!(
        req[2]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("Example Co")
    );
    assert!(out.contains("classify -> billing -> satisfaction"));
}

#[test]
fn multilingual_report_preserves_independent_regions_and_hands_all_outputs_to_review() {
    let dir = std::env::temp_dir().join(format!("swarm-multilingual-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bin = env!("CARGO_BIN_EXE_multi-language-translation");
    let (req, out) = run_with_args(
        bin,
        [
            "English findings",
            "hallazgos españoles",
            "résultats français",
            "Combined findings",
            "## Outliers and Specific Examples",
        ]
        .map(answer)
        .to_vec(),
        &dir,
        None,
        &["climate policy"],
    );
    assert!(req.iter().all(|r| r["stream"] == true));
    assert!(!req[1]["messages"].to_string().contains("English findings"));
    for msg in &req[3..] {
        for finding in [
            "English findings",
            "hallazgos españoles",
            "résultats français",
        ] {
            assert!(msg["messages"].to_string().contains(finding));
        }
    }
    assert!(req[4]["messages"].to_string().contains("Combined findings"));
    assert!(out.contains("## Outliers and Specific Examples"));
    assert_eq!(
        fs::read_to_string(dir.join("output/multi_language_synthesis.md")).unwrap(),
        "Combined findings"
    );
    assert_eq!(
        fs::read_to_string(dir.join("output/multi_language_outliers.md")).unwrap(),
        "## Outliers and Specific Examples"
    );
    let (req, _) = run_with_args(
        bin,
        vec![answer("Analisi regionale"), answer("Rapporto finale")],
        &dir,
        None,
        &["--language", "Italian", "climate policy"],
    );
    assert!(req.iter().all(|r| r["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("Write your response in Italian")));
    assert!(req[1]["messages"].to_string().contains("Analisi regionale"));
    assert_eq!(
        fs::read_to_string(dir.join("output/multilanguage_report.md")).unwrap(),
        "Rapporto finale"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn debate_judge_receives_three_complete_rounds_in_speaking_order() {
    let arguments = [
        "opening libraries case",
        "first counterpoint",
        "second libraries case",
        "second counterpoint",
        "final libraries case",
        "final counterpoint",
    ];
    let mut responses: Vec<_> = arguments.iter().map(|text| answer(text)).collect();
    responses.push(answer("WINNER: PROPONENT"));
    let (requests, out) = run_with_args(
        env!("CARGO_BIN_EXE_multi-agent-debate"),
        responses,
        &std::env::temp_dir(),
        None,
        &["Libraries should lend tools"],
    );
    assert_eq!(requests.len(), 7);
    for (i, request) in requests.iter().enumerate() {
        assert_eq!(request["stream"], true);
        let prompt = request["messages"][1]["content"].as_str().unwrap();
        assert!(prompt.contains("Libraries should lend tools"));
        if i < 6 {
            assert!(prompt.contains(&format!("Round {} of 3", i / 2 + 1)));
        }
        if i > 0 {
            assert!(prompt.contains(arguments[i - 1]));
        }
    }
    let judge = requests[6]["messages"][1]["content"].as_str().unwrap();
    for text in [judge, out.as_str()] {
        let mut rest = text;
        for argument in arguments {
            rest = rest.split_once(argument).unwrap().1;
        }
    }
    assert!(out.ends_with("WINNER: PROPONENT\n"));
}

#[test]
fn yaml_graphs_update_counters_append_transcripts_and_select_specialists() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let bin = env!("CARGO_BIN_EXE_yaml-workflow-definition");
    let (req, out) = run_with_args(
        bin,
        ["pro1", "opp1", "pro2", "opp2", "pro3", "opp3", "decision"]
            .map(answer)
            .to_vec(),
        root,
        None,
        &["Museum access", "multi-agent-debate/workflow.yaml"],
    );
    let judge = req[6]["messages"].to_string();
    for item in [
        "Museum access",
        "pro1",
        "opp1",
        "pro2",
        "opp2",
        "pro3",
        "opp3",
    ] {
        assert!(judge.contains(item));
    }
    assert_eq!(out.trim(), "decision");
    for (label, role) in [
        ("ACCOUNT", "Account Manager"),
        ("UNKNOWN", "General Support Representative"),
    ] {
        let (req, _) = run_with_args(
            bin,
            vec![answer(label), answer("support reply")],
            root,
            None,
            &["login help", "customer-support-routing/workflow.yaml"],
        );
        assert!(req[1]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(role));
        assert!(req[1]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("login help"));
    }
}

#[test]
fn discovery_exposes_only_search_and_returns_ranked_tool_summaries() {
    let mut replies = Vec::new();
    for (query, name) in [
        ("CSV", "csv_analysis"),
        ("dates", "date_diff"),
        ("arithmetic", "calculator"),
    ] {
        replies.push(json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"tool_search","arguments":{"query":query,"maxResults":3}}}]},"done":true}).to_string());
        replies.push(answer(name));
    }
    let (req, _) = run(
        env!("CARGO_BIN_EXE_tool-search"),
        replies,
        &std::env::temp_dir(),
    );
    for (pair, name) in req
        .chunks_exact(2)
        .zip(["csv_analysis", "date_diff", "calculator"])
    {
        assert!(pair
            .iter()
            .all(|r| r["tools"].as_array().unwrap().len() == 1
                && r["tools"][0]["function"]["name"] == "tool_search"));
        let result = pair[1]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap();
        assert!(result.contains(name) && result.contains("args:"));
    }
}

#[test]
fn deferred_loading_materializes_only_requested_tools_between_turns() {
    let call = |name: &str, args: Value| {
        json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":name,"arguments":args}}]},"done":true}).to_string()
    };
    let (requests, out) = run_with_args(
        env!("CARGO_BIN_EXE_deferred-tool-loading"),
        vec![
            call("tool_search", json!({"query":"math"})),
            call("tool_load", json!({"name":"calculator"})),
            answer("Waiting for calculator"),
            call("calculator", json!({"expression":"12 + 12"})),
            answer("24"),
        ],
        &std::env::temp_dir(),
        None,
        &["Add 12 and 12"],
    );
    for (i, request) in requests.iter().enumerate() {
        let names: Vec<_> = request["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            if i < 3 {
                vec!["tool_search", "tool_load"]
            } else {
                vec!["tool_search", "tool_load", "calculator"]
            }
        );
    }
    assert!(requests[3]["messages"]
        .to_string()
        .contains("Loaded since last turn: calculator"));
    assert_eq!(
        requests[4]["messages"].as_array().unwrap().last().unwrap()["content"],
        "24"
    );
    assert_eq!(out.trim(), "24");
}

#[test]
fn release_planning_passes_user_decisions_back_to_model() {
    let questions = [
        (
            json!({"question":"Environment?", "options":["staging","production"]}),
            "User selected: production",
        ),
        (
            json!({"question":"Branch?"}),
            "User answered (freeform): release/v2.0",
        ),
        (
            json!({"question":"Approved?", "options":["yes","no"]}),
            "User selected: yes",
        ),
        (
            json!({"question":"Notify whom?"}),
            "User answered (freeform): notify slack channel #releases on success",
        ),
    ];
    let mut replies=questions.iter().map(|(args,_)| json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"ask_user_question","arguments":args}}]},"done":true}).to_string()).collect::<Vec<_>>();
    replies.push(answer(
        "Deploy release/v2.0 to production and notify #releases.",
    ));
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_ask-user-question"),
        replies,
        &std::env::temp_dir(),
    );
    for (request, (_, expected)) in requests.iter().skip(1).zip(questions) {
        assert_eq!(request["tools"].as_array().unwrap().len(), 1);
        assert_eq!(
            request["messages"].as_array().unwrap().last().unwrap()["content"],
            expected
        );
    }
    assert!(out.contains("Deploy release/v2.0 to production"));
}

#[test]
fn spi_sends_the_same_task_to_two_providers_and_reports_native_usage() {
    let remote = json!({"type":"message","model":"native-fixture","stop_reason":"end_turn","content":[{"type":"text","text":"Native response"}],"usage":{"input_tokens":21,"output_tokens":8}});
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_llm-client-spi"),
        vec![answer("Baseline"), remote.to_string()],
        &std::env::temp_dir(),
    );
    assert_eq!(
        requests[0]["messages"][0]["content"],
        requests[1]["system"][0]["text"]
    );
    assert_eq!(
        requests[0]["messages"][1]["content"],
        requests[1]["messages"][0]["content"][0]["text"]
    );
    assert_eq!(requests[1]["model"], "native-fixture");
    assert!(
        out.contains("21 input / 8 output tokens")
            && out.contains("Native response")
            && out.contains("Baseline")
    );
}

#[test]
fn slash_commands_only_send_model_backed_inputs_to_ollama() {
    let (requests, out) = run(
        env!("CARGO_BIN_EXE_slash-commands"),
        vec![
            answer("Mitochondria generate ATP."),
            answer("Bonjour, le monde !"),
            answer("Coffee haiku"),
        ],
        &std::env::temp_dir(),
    );
    assert_eq!(requests.len(), 3);
    assert!(requests[0]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("mitochondrion"));
    assert!(requests[1]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("French"));
    assert_eq!(requests[1]["messages"][1]["content"], "Hello, world!");
    assert_eq!(
        requests[2]["messages"][0]["content"],
        "Tell me a haiku about coffee."
    );
    for expected in [
        "/help",
        "/summarise",
        "/translate",
        "[unknown command: /nonexistent]",
        "Mitochondria generate ATP.",
        "Bonjour, le monde !",
        "Coffee haiku",
    ] {
        assert!(out.contains(expected));
    }
}

#[test]
fn editorial_gate_publishes_on_threshold_or_after_the_second_draft() {
    let bin = env!("CARGO_BIN_EXE_human-approval-gate");
    let cases = [
        (
            vec![
                answer("Original"),
                answer(r#"{"score":70,"feedback":"ready"}"#),
                answer("Published first"),
            ],
            "Published first",
            70,
        ),
        (
            vec![
                answer("Original"),
                answer("Needs sources"),
                answer("Revised"),
                answer(r#"{"score":35,"feedback":"Needs context"}"#),
                answer("Published second"),
            ],
            "Published second",
            35,
        ),
    ];
    for (responses, expected, score) in cases {
        let (requests, out) = run(bin, responses, &std::env::temp_dir());
        if requests.len() == 5 {
            let revision = requests[2]["messages"][1]["content"].as_str().unwrap();
            assert!(revision.contains("Original") && revision.contains("Needs sources"));
            assert!(requests[3]["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("Revised"));
        }
        let publish = requests.last().unwrap()["messages"][1]["content"]
            .as_str()
            .unwrap();
        assert!(publish.contains(&format!("{score}/100")));
        assert_eq!(out.trim(), expected);
    }
}

#[test]
fn data_pipeline_uses_sample_statistics_and_writes_both_reports() {
    let dir = std::env::temp_dir().join(format!("swarm-data-pipeline-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let call = json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"csv_analysis","arguments":{"operation":"stats","column":"salary"}}}]},"done":true});
    let (requests, _) = run(
        env!("CARGO_BIN_EXE_data-processing-pipeline"),
        vec![
            call.to_string(),
            answer("Profile facts"),
            answer("Segment evidence"),
            answer("# Executive findings"),
            answer("## Outliers and Specific Examples"),
        ],
        &dir,
    );
    let stats: Value = serde_json::from_str(
        requests[1]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(stats["numeric"]["max"], 115000.0);
    for (i, text) in [
        (2, "Profile facts"),
        (3, "Segment evidence"),
        (4, "# Executive findings"),
    ] {
        assert!(requests[i]["messages"].to_string().contains(text));
    }
    assert_eq!(
        fs::read_to_string(dir.join("output/sample_data.csv"))
            .unwrap()
            .lines()
            .count(),
        21
    );
    assert_eq!(
        fs::read_to_string(dir.join("output/data_pipeline_report.md")).unwrap(),
        "# Executive findings"
    );
    assert_eq!(
        fs::read_to_string(dir.join("output/data_pipeline_outliers.md")).unwrap(),
        "## Outliers and Specific Examples"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_and_xml_records_reach_the_report_and_outlier_stages() {
    let dir = std::env::temp_dir().join(format!("swarm-records-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, source) in [
        ("sales.json", r#"[{"sales":12},{"sales":18}]"#),
        (
            "sales.xml",
            "<orders><order><sales>12</sales></order><order><sales>18</sales></order></orders>",
        ),
    ] {
        fs::write(dir.join(name), source).unwrap();
        let call = json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"csv_analysis","arguments":{"operation":"stats","column":"sales"}}}]},"done":true});
        let (requests, _) = run_with_args(
            env!("CARGO_BIN_EXE_data-processing-pipeline"),
            vec![
                call.to_string(),
                answer("Two sales"),
                answer("Average 15"),
                answer("Report: average 15"),
                answer("Outliers: 12 and 18"),
            ],
            &dir,
            None,
            &[name],
        );
        let stats: Value = serde_json::from_str(
            requests[1]["messages"].as_array().unwrap().last().unwrap()["content"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(stats["numeric"]["mean"], 15.0);
        assert!(requests[3]["messages"].to_string().contains("Average 15"));
        assert!(requests[4]["messages"]
            .to_string()
            .contains("Report: average 15"));
        assert_eq!(
            fs::read_to_string(dir.join("output/data_pipeline_outliers.md")).unwrap(),
            "Outliers: 12 and 18"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn multi_turn_research_compacts_old_findings_and_persists_report() {
    let dir = std::env::temp_dir().join(format!("swarm-deep-research-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let first = format!(
        "Original finding\n{}\n\nInvestigate accessibility <CONTINUE>",
        "old detail ".repeat(50)
    );
    let mut replies = vec![
        json!({"message":{"role":"assistant","content":first},"eval_count":4000,"done":true})
            .to_string(),
    ];
    for i in 2..=4 {
        replies.push(answer(&format!("Finding {i} <CONTINUE>")));
    }
    replies.push(json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"file_write","arguments":{"path":"output/multi-turn-report.md","content":"# Findings\nFinal synthesis."}}}]},"done":true}).to_string());
    replies.push(answer("Report saved. <DONE>"));
    let (requests, out) = run_with_args(
        env!("CARGO_BIN_EXE_multi-turn-deep-reasoning"),
        replies,
        &dir,
        None,
        &["Public libraries"],
    );
    let last = requests[4]["messages"][1]["content"].as_str().unwrap();
    for expected in [
        "Public libraries",
        "compacted",
        "Original finding",
        "Investigate accessibility",
        "Finding 2",
        "Finding 3",
        "Finding 4",
    ] {
        assert!(last.contains(expected), "{expected} missing");
    }
    assert!(!last.contains("old detail"));
    assert!(requests[3]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("old detail"));
    assert_eq!(out.trim(), "Report saved.");
    assert_eq!(
        fs::read_to_string(dir.join("output/multi-turn-report.md")).unwrap(),
        "# Findings\nFinal synthesis."
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cited_pipeline_repeats_cache_prefix_and_validates_document_offsets() {
    let doc = include_str!("../citation-required-pipeline/filing.txt");
    let cited = "$1,200 million";
    let start = doc[..doc.find(cited).unwrap()].chars().count();
    let citation = json!({"type":"char_location","document_index":0,"start_char_index":start,"end_char_index":start+cited.chars().count(),"cited_text":cited});
    let response = |read| {
        json!({"stop_reason":"end_turn","content":[{"type":"thinking","thinking":"fixture"},{"type":"text","text":"Revenue reached $1,200 million.","citations":[citation]}],"usage":{"cache_read_input_tokens":read}}).to_string()
    };
    let (req, out) = run(
        env!("CARGO_BIN_EXE_citation-required-pipeline"),
        vec![response(0), response(50)],
        &std::env::temp_dir(),
    );
    assert_eq!(req[0], req[1]);
    assert_eq!(req[0]["system"][0]["cache_control"]["ttl"], "1h");
    let block = &req[0]["messages"][0]["content"][0];
    assert_eq!(block["cache_control"]["ttl"], "5m");
    assert_eq!(block["citations"]["enabled"], true);
    assert_eq!(block["source"]["data"], doc);
    assert_eq!(req[0]["thinking"]["type"], "adaptive");
    assert!(out.contains("50 cache-read tokens") && out.trim().ends_with("PASS"));
}
