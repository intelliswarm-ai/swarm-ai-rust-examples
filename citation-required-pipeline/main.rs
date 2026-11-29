use swarm_ai::anthropic::{citations::CitedDocumentRequest, AnthropicClient};

fn main() -> Result<(), String> {
    let client = AnthropicClient::from_env()?;
    let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-opus-4-7".into());
    let request=CitedDocumentRequest{
        model:&model,
        instructions:"You are a financial analyst. Cite every numeric claim back to the filing, using the same units and numeric values as the source.",
        title:"ACME Corp FY2025 10-K Excerpt",document:include_str!("filing.txt"),
        question:"Summarise ACME's FY25 financial performance in 3–4 sentences. Include revenue, margin and free cash flow with citations.",
        cache_prefix:true,adaptive_thinking:true,
    };
    for call in 1..=2 {
        let response = client.send_cited_document(&request)?;
        println!(
            "Call {call}: {} cache-write tokens, {} cache-read tokens",
            response.usage.cache_creation_input_tokens, response.usage.cache_read_input_tokens
        );
        if call == 2 {
            let text = response.text();
            println!("{text}");
            if response.stop_reason.as_deref() != Some("end_turn")
                || !text.bytes().any(|b| b.is_ascii_digit())
            {
                return Err("expected a completed summary with numeric claims".into());
            }
            let missing = response.uncited_numbers(request.document);
            if !missing.is_empty() {
                return Err(format!(
                    "FAIL: missing source anchors for {}",
                    missing.join(", ")
                ));
            }
            println!("PASS");
        }
    }
    Ok(())
}
