use std::{collections::HashSet, fs};
use swarm_ai::{
    anthropic::{files::FileMetadata, AnthropicClient},
    evidence::sha256,
};

const DOCUMENT: &[u8] = include_bytes!("report.txt");
fn inspect(client: &AnthropicClient, uploaded: &FileMetadata) -> Result<(), String> {
    let file = client.file_metadata(&uploaded.id)?;
    if file.id != uploaded.id
        || file.filename != uploaded.filename
        || file.size_bytes != DOCUMENT.len() as u64
        || uploaded.size_bytes != file.size_bytes
        || file.mime_type != uploaded.mime_type
    {
        return Err("metadata differs from uploaded file".into());
    }
    let mut cursor = None;
    let mut seen = HashSet::new();
    loop {
        let page = client.list_files(cursor.as_deref())?;
        if page.data.iter().any(|entry| entry.id == file.id) {
            break;
        }
        if !page.has_more {
            return Err("uploaded file missing from workspace list".into());
        }
        let next = page.last_id.ok_or("missing pagination cursor")?;
        if !seen.insert(next.clone()) {
            return Err("repeated pagination cursor".into());
        }
        cursor = Some(next);
    }
    if file.downloadable {
        let mut bytes = Vec::new();
        client.download_file(&file.id, &mut bytes)?;
        if sha256(&bytes) != sha256(DOCUMENT) {
            return Err("download checksum mismatch".into());
        }
        println!("Download checksum verified");
    } else {
        println!("Server marked upload non-downloadable");
    }
    Ok(())
}
fn run(client: &AnthropicClient) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("acme-report.txt");
    fs::write(&path, DOCUMENT).map_err(|e| e.to_string())?;
    let file = client.upload_file(&path, "text/plain")?;
    println!("Uploaded {} (SHA-256 {})", file.id, sha256(DOCUMENT));
    let result = inspect(client, &file);
    if let Err(cleanup) = client.delete_file(&file.id) {
        return Err(format!(
            "{}cleanup failed for {}: {cleanup}",
            result.err().map(|e| format!("{e}; ")).unwrap_or_default(),
            file.id
        ));
    }
    println!("Deleted {}", file.id);
    result
}
fn main() -> Result<(), String> {
    run(&AnthropicClient::from_env()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };

    fn fixture(downloadable: bool, corrupt: bool) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let client = AnthropicClient::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            "fixture".into(),
        );
        let server = thread::spawn(move || {
            let meta = json!({"id":"file_1","filename":"acme-report.txt","mime_type":"text/plain","size_bytes":DOCUMENT.len(),"created_at":"2026-01-01T00:00:00Z","downloadable":downloadable});
            let mut expected = vec![
                "POST /v1/files",
                "GET /v1/files/file_1",
                "GET /v1/files",
                "GET /v1/files?after_id=file_old",
            ];
            if downloadable {
                expected.push("GET /v1/files/file_1/content");
            }
            expected.push("DELETE /v1/files/file_1");
            for route in expected {
                let start = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                && start.elapsed() < Duration::from_secs(3) =>
                        {
                            thread::sleep(Duration::from_millis(2))
                        }
                        Err(e) => panic!("waiting for {route}: {e}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("{route} HTTP/")), "{line}");
                let mut headers = String::new();
                loop {
                    line.clear();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line.to_ascii_lowercase());
                }
                assert!(
                    headers.contains("x-api-key: fixture")
                        && headers.contains("anthropic-beta: files-api-2025-04-14")
                );
                let response = match route {
                    "POST /v1/files" => {
                        let size = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .unwrap()
                            .parse()
                            .unwrap();
                        let mut body = vec![0; size];
                        reader.read_exact(&mut body).unwrap();
                        let body = String::from_utf8(body).unwrap();
                        let boundary = headers
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-type: multipart/form-data; boundary=")
                            })
                            .unwrap();
                        assert_eq!(body,format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"acme-report.txt\"\r\nContent-Type: text/plain\r\n\r\n{}\r\n--{boundary}--\r\n",std::str::from_utf8(DOCUMENT).unwrap()));
                        meta.to_string().into_bytes()
                    }
                    "GET /v1/files/file_1" => meta.to_string().into_bytes(),
                    "GET /v1/files" => json!({"data":[],"has_more":true,"last_id":"file_old"})
                        .to_string()
                        .into_bytes(),
                    "GET /v1/files?after_id=file_old" => json!({"data":[meta],"has_more":false})
                        .to_string()
                        .into_bytes(),
                    "GET /v1/files/file_1/content" => {
                        if corrupt {
                            b"altered".to_vec()
                        } else {
                            DOCUMENT.to_vec()
                        }
                    }
                    _ => json!({"id":"file_1","type":"file_deleted"})
                        .to_string()
                        .into_bytes(),
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    response.len()
                )
                .unwrap();
                stream.write_all(&response).unwrap();
            }
        });
        let result = run(&client);
        server.join().unwrap();
        if corrupt {
            assert_eq!(result.unwrap_err(), "download checksum mismatch");
        } else {
            result.unwrap();
        }
    }
    #[test]
    fn verifies_downloadable_file() {
        fixture(true, false);
    }
    #[test]
    fn skips_download_for_user_upload() {
        fixture(false, false);
    }
    #[test]
    fn deletes_upload_after_checksum_failure() {
        fixture(true, true);
    }
}
