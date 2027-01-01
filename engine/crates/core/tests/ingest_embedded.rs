use kanithanj_core::select::ingest::{ingest_page, ScrapeTransport};
use serde_json::Value;

struct Boom;
impl ScrapeTransport for Boom {
    fn post_scrape(&self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
        panic!("firecrawl must not be called");
    }
}

const URL: &str = "https://northwind.teamtailor.com/jobs/1";

fn page(inner: &str) -> String {
    format!("<html><head><script type=\"application/ld+json\">{inner}</script></head><body></body></html>")
}

#[test]
fn json_ld_is_read_without_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let html = page(
        r#"{"@context":"https://schema.org","@type":"JobPosting","title":"Ledger Engineer","description":"Build the ledger.","hiringOrganization":{"name":"Northwind"}}"#,
    );
    let r = ingest_page(URL, None, "2026-11-18T12:00:00+00:00", dir.path(), Some(&html), "", &Boom).unwrap();
    assert_eq!(r.postings.len(), 1);
    assert_eq!(r.postings[0].title, "Ledger Engineer");
    assert_eq!(r.postings[0].source, "embedded");
    assert_eq!(r.postings[0].firm, "Northwind");
}

#[test]
fn teamtailor_phone_is_typed_and_consent_is_decided() {
    let dir = tempfile::tempdir().unwrap();
    let html = r#"<html><script>window.job = {"title":"Product Engineer","description":"TypeScript services.","questions":[{"question":"Phone","kind":"phone"},{"question":"I agree to the privacy notice","kind":"consent"},{"question":"Preferred name","kind":"text"}]};</script></html>"#;
    let r = ingest_page(URL, None, "2026-11-18T12:00:00+00:00", dir.path(), Some(html), "", &Boom).unwrap();
    let fields = &r.postings[0].extract_hint.as_ref().unwrap()["fields"];
    let class = |label: &str| {
        fields.as_array().unwrap().iter().find(|f| f["label"] == label).unwrap()["class"].as_str().unwrap().to_string()
    };
    assert_eq!(class("Phone"), "he types");
    assert_eq!(class("I agree to the privacy notice"), "he decides");
    assert!(fields.as_array().unwrap().iter().all(|f| f["label"] != "Preferred name"));
}

#[test]
fn a_page_with_no_job_still_requires_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let err =
        ingest_page(URL, None, "2026-11-18T12:00:00+00:00", dir.path(), Some("<html><p>hello</p></html>"), "", &Boom)
            .unwrap_err();
    assert!(err.contains("FIRECRAWL_API_KEY"), "{err}");
}

#[test]
fn ashby_page_state_is_a_job() {
    let dir = tempfile::tempdir().unwrap();
    let html = r#"<html><script>window.__appData = {"posting":{"title":"Tooling Engineer","descriptionPlain":"PostgreSQL services.","applicationForm":{"sections":[]}}};</script></html>"#;
    let r = ingest_page(
        "https://jobs.ashbyhq.com/northwind/abc",
        None,
        "2026-11-18T12:00:00+00:00",
        dir.path(),
        Some(html),
        "",
        &Boom,
    )
    .unwrap();
    assert_eq!(r.postings[0].title, "Tooling Engineer");
    assert_eq!(r.postings[0].source, "embedded");
}
