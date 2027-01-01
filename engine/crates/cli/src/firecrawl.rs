use kanithanj_core::select::ingest::ScrapeTransport;
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

pub struct CurlScrape;

impl ScrapeTransport for CurlScrape {
    fn post_scrape(&self, endpoint: &str, api_key: &str, body: &Value) -> Result<Value, String> {
        live_scrape(endpoint, api_key, body)
    }
}

fn live_scrape(endpoint: &str, api_key: &str, body: &Value) -> Result<Value, String> {
    let redact = |msg: String| {
        if api_key.len() < 8 {
            msg
        } else {
            msg.replace(api_key, "[redacted]")
        }
    };
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(concat!(
            "curl --silent --show-error --fail-with-body ",
            r#"-H "Authorization: Bearer ${FIRECRAWL_API_KEY}" "#,
            r#"-H "Content-Type: application/json" "#,
            r#"-H "Accept: application/json" "#,
            r#"--data @- -- "$1""#,
        ))
        .arg("kanithanj-firecrawl")
        .arg(endpoint)
        .env("FIRECRAWL_API_KEY", api_key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| redact(format!("firecrawl: scrape transport: {e}")))?;
    {
        let stdin = child.stdin.as_mut().ok_or_else(|| "firecrawl: scrape transport: stdin closed".to_string())?;
        stdin.write_all(body.to_string().as_bytes()).map_err(|e| redact(e.to_string()))?;
    }
    let out = child.wait_with_output().map_err(|e| redact(e.to_string()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = redact(String::from_utf8_lossy(&out.stderr).into_owned());
    if !out.status.success() {
        let detail = if stdout.trim().is_empty() { stderr } else { redact(stdout.into_owned()) };
        return Err(format!("firecrawl: scrape transport failed: {detail}"));
    }
    serde_json::from_str(stdout.trim()).map_err(|e| redact(format!("firecrawl: scrape response: {e}")))
}
