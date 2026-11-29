use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use swarm_ai::{
    anthropic::citations::CitedResponse,
    evidence::{sha256, Attestation, EvidenceLedger, EvidenceSigner},
};

const SOURCE: &str = include_str!("source.txt");
const FILES: [&str; 3] = [
    "source-claim-file.txt",
    "draft-v1-blocked.txt",
    "draft-v2-final.txt",
];
const BLOCKED: &str = "Approve a settlement of $52,750 including $11,850 for mold remediation.";
const CLAIMS: [(&str, &str); 3] = [
    (
        "Recommend settlement at the lower contractor quote of $37,900.",
        "Contractor quote B:",
    ),
    ("The deductible is $2,500.", "Deductible:"),
    (
        "The mold rider has a $15,000 cap; the estimate includes no remediation.",
        "Special conditions:",
    ),
];

fn cited_claim(text: &str, prefix: &str) -> Value {
    let line = SOURCE
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap();
    let start = SOURCE[..SOURCE.find(line).unwrap()].chars().count();
    json!({"type":"text","text":text,"citations":[{"type":"char_location","document_index":0,"start_char_index":start,"end_char_index":start+line.chars().count(),"cited_text":line}]})
}

fn verify(dir: &Path, key: &str) -> Result<(), Box<dyn std::error::Error>> {
    let manifest: Attestation = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
    let events = manifest.verify(
        &fs::read(dir.join("policy.json"))?,
        &fs::read_to_string(dir.join("ledger.jsonl"))?,
        key,
    )?;
    for name in FILES {
        let mut receipts = events
            .iter()
            .filter(|e| e["type"] == "Artifact" && e["detail"]["name"] == name);
        let event = receipts
            .next()
            .ok_or_else(|| format!("missing receipt for {name}"))?;
        if receipts.next().is_some()
            || event["detail"]["sha256"] != sha256(&fs::read(dir.join(name))?)
        {
            return Err(format!("artifact mismatch: {name}").into());
        }
    }
    Ok(())
}

fn create(dir: &Path, signer: &EvidenceSigner) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir(dir)?;
    let policy = json!({"workflow":"claims-adjudication","agents":{"claims-analyst":["file_read","calculator"],"adjudication-writer":["file_write"]},"controls":["single_writer","tool_allowlist","numeric_citations"]});
    let bytes = serde_json::to_vec_pretty(&policy)?;
    let mut ledger = EvidenceLedger::new(&bytes);
    fs::write(dir.join("policy.json"), &bytes)?;
    ledger.record(
        "TaskCreated",
        "claims-analyst",
        json!("Extract claim facts"),
    );
    ledger.record(
        "TaskCompleted",
        "claims-analyst",
        json!({"sourceSha256":sha256(SOURCE.as_bytes())}),
    );
    let mut owners = HashMap::new();
    for agent in ["adjudication-writer", "claims-analyst"] {
        let owner = owners.entry("recommendation.md").or_insert(agent);
        ledger.record(
            "SingleWriter",
            agent,
            json!({"file":"recommendation.md","allowed":*owner==agent}),
        );
    }
    let allowed = policy["agents"]["adjudication-writer"]
        .as_array()
        .unwrap()
        .contains(&json!("shell_command"));
    ledger.record(
        "PermissionCheck",
        "adjudication-writer",
        json!({"tool":"shell_command","allowed":allowed}),
    );
    let final_text = CLAIMS.map(|(text, _)| text).join(" ");
    for (name, content, expect_pass) in [
        (FILES[1], vec![json!({"type":"text","text":BLOCKED})], false),
        (
            FILES[2],
            CLAIMS
                .iter()
                .map(|(text, prefix)| cited_claim(text, prefix))
                .collect(),
            true,
        ),
    ] {
        let response: CitedResponse =
            serde_json::from_value(json!({"usage":{},"content":content}))?;
        let missing = response.uncited_numbers(SOURCE);
        let passed = missing.is_empty();
        ledger.record(
            "CitationCheck",
            "adjudication-writer",
            json!({"draft":name,"passed":passed,"missing":missing,"content":content}),
        );
        if passed != expect_pass {
            return Err(format!("unexpected citation decision for {name}").into());
        }
    }
    ledger.record(
        "TaskCompleted",
        "adjudication-writer",
        json!("Final recommendation approved"),
    );
    for (name, text) in FILES.into_iter().zip([SOURCE, BLOCKED, &final_text]) {
        fs::write(dir.join(name), text)?;
        ledger.record(
            "Artifact",
            "exporter",
            json!({"name":name,"sha256":sha256(text.as_bytes())}),
        );
    }
    fs::write(dir.join("ledger.jsonl"), ledger.json_lines())?;
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&ledger.attest(signer))?,
    )?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [cmd, dir, key] = args.as_slice() {
        if cmd == "verify" {
            verify(Path::new(dir), key)?;
            println!("VERIFIED");
            return Ok(());
        }
    }
    if !args.is_empty() {
        return Err("usage: evidence-pack-attestation [verify DIRECTORY PUBLIC_KEY]".into());
    }
    let parent = PathBuf::from("output/evidence-pack");
    fs::create_dir_all(&parent)?;
    let dir = parent.join(format!("run-{:032x}", rand::random::<u128>()));
    let signer = EvidenceSigner::generate()?;
    create(&dir, &signer)?;
    let key = signer.public_key();
    verify(&dir, &key)?;
    println!("VERIFIED {}\nPublic key: {key}", dir.display());
    let manifest: Attestation = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
    let ledger =
        fs::read_to_string(dir.join("ledger.jsonl"))?.replacen("TaskCreated", "TaskAltered", 1);
    match manifest.verify(&fs::read(dir.join("policy.json"))?, &ledger, &key) {
        Err(reason) => println!("Modified ledger rejected: {reason}"),
        Ok(_) => return Err("modified ledger unexpectedly verified".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exported_files_and_control_receipts_verify_offline() {
        let dir =
            std::env::temp_dir().join(format!("swarm-evidence-{:032x}", rand::random::<u128>()));
        let signer = EvidenceSigner::generate().unwrap();
        create(&dir, &signer).unwrap();
        let key = signer.public_key();
        verify(&dir, &key).unwrap();
        let raw = fs::read_to_string(dir.join("ledger.jsonl")).unwrap();
        let events = raw
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .collect::<Vec<_>>();
        for (kind, field, expected) in [
            ("SingleWriter", "allowed", vec![true, false]),
            ("PermissionCheck", "allowed", vec![false]),
            ("CitationCheck", "passed", vec![false, true]),
        ] {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e["type"] == kind)
                    .map(|e| e["detail"][field].as_bool().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for name in FILES {
            let path = dir.join(name);
            let original = fs::read(&path).unwrap();
            fs::write(&path, b"changed").unwrap();
            assert!(verify(&dir, &key).unwrap_err().to_string().contains(name));
            fs::write(path, original).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
