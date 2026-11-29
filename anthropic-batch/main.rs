use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};
use swarm_ai::{
    anthropic::{
        batches::{BatchStatus, Outcome},
        AnthropicClient,
    },
    llm::{ChatRequest, Message, Role},
};

fn run(client: &AnthropicClient, model: &str, interval: Duration) -> Result<(), String> {
    let filings: BTreeMap<String, String> =
        serde_json::from_str(include_str!("filings.json")).map_err(|e| e.to_string())?;
    let items=filings.iter().map(|(id,text)|(id.clone(),ChatRequest{model:model.into(),messages:vec![Message::text(Role::System,"Summarise the company, headline revenue and most important year-over-year change in one sentence. Preserve the exact revenue figure."),Message::text(Role::User,format!("Filing excerpt:\n{text}"))],max_output_tokens:Some(120),temperature:Some(0.0),..Default::default()})).collect::<Vec<_>>();
    let mut handle = client.submit_batch(&items)?;
    println!("Submitted batch {}", handle.id);
    let deadline = Instant::now() + Duration::from_secs(300);
    while handle.processing_status != BatchStatus::Ended {
        if Instant::now() >= deadline {
            return Err(format!("polling deadline reached for {}", handle.id));
        }
        thread::sleep(interval.min(deadline.saturating_duration_since(Instant::now())));
        handle = client.batch_status(&handle.id)?;
    }
    let mut results = BTreeMap::new();
    client.batch_results(&handle.id, |row| {
        if !filings.contains_key(&row.custom_id)
            || results.insert(row.custom_id.clone(), row.outcome).is_some()
        {
            return Err(format!("unknown or duplicate result {}", row.custom_id));
        }
        Ok(())
    })?;
    let (mut input, mut output, mut passed) = (0_u64, 0_u64, 0);
    for (id, filing) in &filings {
        match results
            .remove(id)
            .ok_or_else(|| format!("missing result {id}"))?
        {
            Outcome::Succeeded(reply) => {
                let revenue = filing
                    .split_once("revenue ")
                    .and_then(|(_, rest)| rest.split_whitespace().next())
                    .ok_or("missing reference revenue")?;
                let grounded = reply.text.contains(revenue);
                passed += usize::from(grounded);
                input += reply.usage.prompt;
                output += reply.usage.completion;
                println!("{id} revenue match={grounded}: {}", reply.text);
            }
            Outcome::Errored { kind, message } => println!("{id} errored: {kind} {message}"),
            Outcome::Canceled => println!("{id} canceled"),
            Outcome::Expired => println!("{id} expired"),
        }
    }
    let standard = (3.0 * input as f64 + 15.0 * output as f64) / 1_000_000.0;
    println!(
        "{passed}/{} filings passed. Tokens: {input} input, {output} output.",
        filings.len()
    );
    println!("Illustrative Sonnet pricing ($3/$15 per million input/output tokens): single ${standard:.6}, batch ${:.6}, projected savings per 100k filings ${:.2}",standard/2.0,standard/2.0*100_000.0/filings.len() as f64);
    if passed != filings.len() {
        return Err("one or more filings failed the batch evaluation".into());
    }
    Ok(())
}
fn main() -> Result<(), String> {
    let client = AnthropicClient::from_env()?;
    let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-sonnet-4-5".into());
    run(&client, &model, Duration::from_secs(5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };

    #[test]
    fn polls_and_joins_unordered_batch_results() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = AnthropicClient::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            "fixture".into(),
        );
        let server = thread::spawn(move || {
            let mut results = Vec::new();
            for (method, path) in [
                ("POST", "/v1/messages/batches"),
                ("GET", "/v1/messages/batches/b1"),
                ("GET", "/v1/messages/batches/b1/results"),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("{method} {path} ")));
                let mut size = 0;
                let mut authenticated = false;
                loop {
                    line.clear();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    let (key, value) = line.split_once(':').unwrap();
                    if key.eq_ignore_ascii_case("content-length") {
                        size = value.trim().parse().unwrap();
                    }
                    if key.eq_ignore_ascii_case("x-api-key") {
                        authenticated = value.trim() == "fixture";
                    }
                }
                assert!(authenticated);
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                if method == "POST" {
                    let submitted: Value = serde_json::from_slice(&body).unwrap();
                    let items = submitted["requests"].as_array().unwrap();
                    assert_eq!(items.len(), 5);
                    for item in items.iter().rev() {
                        let p = &item["params"];
                        assert_eq!(p["max_tokens"], 120);
                        let excerpt = p["messages"][0]["content"][0]["text"].as_str().unwrap();
                        results.push(json!({"custom_id":item["custom_id"],"result":{"type":"succeeded","message":{"model":"fixture","content":[{"type":"text","text":excerpt}],"usage":{"input_tokens":8,"output_tokens":4},"stop_reason":"end_turn"}}}).to_string());
                    }
                }
                let body = if path.ends_with("results") {
                    results.join("\n")
                } else {
                    json!({"id":"b1","processing_status":if method=="POST"{"in_progress"}else{"ended"},"expires_at":"2026-01-01T00:00:00Z","request_counts":{"processing":0,"succeeded":5,"errored":0,"canceled":0,"expired":0}}).to_string()
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                )
                .unwrap();
            }
        });
        let result = run(&client, "fixture", Duration::ZERO);
        server.join().unwrap();
        result.unwrap();
    }
}
