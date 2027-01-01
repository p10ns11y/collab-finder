//! Firecrawl scrape fallback: career pages with no ATS API. Synthetic fixtures only. No network.
use kanithanj_core::select::ingest::{
    ats_board_of, fields_from_markdown, firecrawl_source_stat, ingest_scrape, require_firecrawl_key,
    scrape_request_body, ScrapeTransport, EXTRACT_PROMPT, FIRECRAWL_SCRAPE_URL, FIRECRAWL_SOURCE,
};
use kanithanj_core::sweep::sha256_hex;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;

const KEY: &str = "test-key-not-secret";
const PAGE: &str = "https://careers.example.test/jobs/senior-software-engineer";
const NOW: &str = "2026-11-10T12:00:00+00:00";

fn fixture() -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/firecrawl/acme.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

struct Rec {
    calls: RefCell<Vec<(String, bool, Value)>>,
    resp: Result<Value, String>,
}

impl ScrapeTransport for Rec {
    fn post_scrape(&self, endpoint: &str, api_key: &str, body: &Value) -> Result<Value, String> {
        self.calls.borrow_mut().push((endpoint.to_string(), !api_key.is_empty(), body.clone()));
        match &self.resp {
            Ok(v) => Ok(v.clone()),
            Err(e) => Err(e.clone()),
        }
    }
}

fn rec(resp: Result<Value, String>) -> Rec {
    Rec { calls: RefCell::new(vec![]), resp }
}

fn json_keys(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                out.insert(k.clone());
                json_keys(val, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| json_keys(x, out)),
        _ => {}
    }
}

#[test]
fn scrape_request_body_contains_only_url_formats_and_prompt() {
    let body = scrape_request_body(PAGE);
    let mut keys = BTreeSet::new();
    json_keys(&body, &mut keys);
    let allowed: BTreeSet<&str> = ["url", "formats", "type", "prompt"].into_iter().collect();
    assert!(keys.iter().all(|k| allowed.contains(k.as_str())), "{keys:?}");
    assert_eq!(body["url"], PAGE);
    assert_eq!(body["formats"][0], "markdown");
    assert_eq!(body["formats"][1]["type"], "json");
    assert_eq!(body["formats"][1]["prompt"], EXTRACT_PROMPT);
    let blob = body.to_string().to_lowercase();
    for banned in ["resume", "cv", "profile", "claims", "history", "curriculum"] {
        assert!(!blob.contains(banned), "request body must not mention {banned}: {blob}");
    }
}

#[test]
fn extract_prompt_does_not_ask_about_a_person_or_eligibility() {
    let p = EXTRACT_PROMPT.to_lowercase();
    for banned in ["resume", "cv", "profile", "claims", "history", "sweden", "who may apply"] {
        // "who may apply" IS in the prompt as a prohibition ("Do not infer who may apply").
        // Check the prohibited *inputs* only here.
        if banned == "who may apply" {
            assert!(EXTRACT_PROMPT.contains("Do not infer who may apply"), "{EXTRACT_PROMPT}");
            continue;
        }
        assert!(!p.contains(banned), "{banned} in prompt: {EXTRACT_PROMPT}");
    }
}

#[test]
fn known_ats_hosts_are_detected() {
    let cases = [
        ("https://jobs.ashbyhq.com/acme/abc", Some("ashby")),
        ("https://api.ashbyhq.com/posting-api/job-board/acme", Some("ashby")),
        ("https://boards.greenhouse.io/acme/jobs/1", Some("greenhouse")),
        ("https://boards-api.greenhouse.io/v1/boards/acme/jobs", Some("greenhouse")),
        ("https://job-boards.greenhouse.io/acme/jobs/1", Some("greenhouse")),
        ("https://jobs.lever.co/acme/abc", Some("lever")),
        ("https://api.eu.lever.co/v0/postings/acme", Some("lever")),
        ("https://apply.workable.com/acme/j/ABC/", Some("workable")),
        (PAGE, None),
        ("https://jobs.example.test/acme/role", None),
    ];
    for (url, want) in cases {
        assert_eq!(ats_board_of(url), want, "{url}");
    }
}

#[test]
fn missing_key_fails_closed_and_does_not_call_transport() {
    assert!(require_firecrawl_key(None).unwrap_err().contains("FIRECRAWL_API_KEY"));
    assert!(require_firecrawl_key(Some("")).unwrap_err().contains("FIRECRAWL_API_KEY"));
    assert!(require_firecrawl_key(Some("   ")).unwrap_err().contains("FIRECRAWL_API_KEY"));
    let t = rec(Ok(fixture()));
    let dir = tempfile::tempdir().unwrap();
    let err = ingest_scrape(PAGE, Some("Acme"), NOW, dir.path(), "", &t).unwrap_err();
    assert!(err.contains("FIRECRAWL_API_KEY"), "{err}");
    assert!(t.calls.borrow().is_empty());
}

#[test]
fn ats_url_is_rejected_without_calling_transport() {
    let t = rec(Ok(fixture()));
    let dir = tempfile::tempdir().unwrap();
    let err = ingest_scrape("https://jobs.ashbyhq.com/acme/abc", Some("Acme"), NOW, dir.path(), KEY, &t).unwrap_err();
    assert!(err.contains("ashby"), "{err}");
    assert!(err.contains("ATS pull"), "{err}");
    assert!(t.calls.borrow().is_empty());
}

#[test]
fn scrape_keeps_markdown_as_facts_and_json_as_hint() {
    let t = rec(Ok(fixture()));
    let dir = tempfile::tempdir().unwrap();
    let r = ingest_scrape(PAGE, Some("Acme"), NOW, dir.path(), KEY, &t).unwrap();
    assert_eq!(t.calls.borrow().len(), 1);
    assert_eq!(t.calls.borrow()[0].0, FIRECRAWL_SCRAPE_URL);
    assert!(t.calls.borrow()[0].1);
    let sent = &t.calls.borrow()[0].2;
    assert_eq!(sent["url"], PAGE);
    let mut keys = BTreeSet::new();
    json_keys(sent, &mut keys);
    let allowed: BTreeSet<&str> = ["url", "formats", "type", "prompt"].into_iter().collect();
    assert!(keys.iter().all(|k| allowed.contains(k.as_str())), "{keys:?}");
    assert!(!sent.to_string().contains(KEY));

    assert_eq!(r.postings.len(), 1);
    let p = &r.postings[0];
    assert_eq!(p.source, FIRECRAWL_SOURCE);
    assert_eq!(p.firm, "Acme");
    assert_eq!(p.title, "Senior Software Engineer");
    assert_eq!(p.location.as_deref(), Some("Remote - EMEA"));
    assert_eq!(p.remote, Some(true));
    assert_eq!(p.fetched_at, NOW);
    assert!(p.description.as_deref().unwrap().contains("TypeScript and Rust"));
    assert!(!p.description.as_deref().unwrap().contains("Staff Distinguished Fellow"));
    let hint = p.extract_hint.as_ref().unwrap();
    assert_eq!(hint["title"], "Staff Distinguished Fellow");
    assert_eq!(hint["location"], "Sweden residents welcome");
    assert!(hint["sweden_eu_resident_eligibility"].as_str().unwrap().contains("equal opportunity"));
    let ev = PathBuf::from(p.evidence_path.as_ref().unwrap());
    let raw = std::fs::read_to_string(&ev).unwrap();
    assert_eq!(raw, fixture()["data"]["markdown"].as_str().unwrap().trim());
    assert_eq!(p.evidence_sha256.as_deref(), Some(sha256_hex(&raw).as_str()));
    assert_eq!(ev.file_name().unwrap().to_str().unwrap(), format!("{}.md", p.evidence_sha256.as_ref().unwrap()));
    assert!(!raw.contains(KEY));
    assert!(!raw.contains("Staff Distinguished Fellow"));
    assert_eq!(r.sources[0].name, firecrawl_source_stat().name);
    assert_eq!(r.sources[0].tier, "unofficial");
    assert_ne!(r.sources[0].tier, "official");
    assert!(r.sources[0].reliability_basis.contains("lower than ATS"));
    assert!(p.posting_id.starts_with("Acme-"));
}

#[test]
fn title_and_location_come_from_markdown_not_the_hint() {
    let (title, loc) = fields_from_markdown(fixture()["data"]["markdown"].as_str().unwrap()).unwrap();
    assert_eq!(title, "Senior Software Engineer");
    assert_eq!(loc.as_deref(), Some("Remote - EMEA"));
    let heading_block = "## Location\n\nBerlin, Germany\n";
    let (t, loc) = fields_from_markdown(&format!("# Warehouse Associate\n\n{heading_block}")).unwrap();
    assert_eq!(t, "Warehouse Associate");
    assert_eq!(loc.as_deref(), Some("Berlin, Germany"));
}

#[test]
fn empty_markdown_fails() {
    let t = rec(Ok(json!({"success": true, "data": {"markdown": "  "}})));
    let dir = tempfile::tempdir().unwrap();
    let err = ingest_scrape(PAGE, Some("Acme"), NOW, dir.path(), KEY, &t).unwrap_err();
    assert!(err.contains("no markdown"), "{err}");
}

#[test]
fn extract_hint_is_not_read_by_fit_eligibility_or_reject() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for rel in ["select/score.rs", "select/text_fit.rs", "select/general.rs", "rules.rs", "why.rs"] {
        let src = std::fs::read_to_string(root.join(rel)).unwrap();
        assert!(!src.contains("extract_hint"), "{rel} must not read extract_hint");
        assert!(!src.contains("evidence_path"), "{rel} must not read scrape evidence");
    }
}

#[test]
fn firm_falls_back_to_the_host_label() {
    let t = rec(Ok(fixture()));
    let dir = tempfile::tempdir().unwrap();
    let r = ingest_scrape(PAGE, None, NOW, dir.path(), KEY, &t).unwrap();
    assert_eq!(r.postings[0].firm, "example");
}
