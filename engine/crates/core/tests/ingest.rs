//! c20 ingest: real public pull subset -> contract postings, dedupe, open check, source reliability (estimates labelled).
use kanithanj_core::select::ingest::{ingest, parse_csv};
use serde_json::Value;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection")
}
fn pull() -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir().join("pull.json")).unwrap()).unwrap()
}
fn rank() -> String {
    std::fs::read_to_string(dir().join("source_rank.csv")).unwrap()
}

#[test]
fn csv_handles_quotes_commas_and_empty_cells() {
    let rows = parse_csv("a,b,c\n\"x, y\",\"he said \"\"hi\"\"\",\n1,2,3\n").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["a"], "x, y");
    assert_eq!(rows[0]["b"], "he said \"hi\"");
    assert_eq!(rows[0]["c"], "");
    assert!(parse_csv("a,b\n1\n").is_err());
}

#[test]
fn ingest_normalises_dedupes_and_counts() {
    let r = ingest(&pull(), &rank()).unwrap();
    assert_eq!(r.postings.len(), 35);
    assert_eq!(r.duplicates.len(), 3);
    let p = &r.postings[0];
    assert_eq!(p.source, "ashby");
    assert_eq!(p.fetched_at, "2026-10-19T22:34:57.116300+00:00");
    assert_eq!(p.published_at.as_deref(), Some("2026-10-07T22:34:57+00:00"));
    assert!(p.open);
    assert_eq!(p.content_hash.len(), 64);
    assert!(p.posting_id.starts_with("elevenlabs-"));
    let ids: std::collections::BTreeSet<_> = r.postings.iter().map(|p| &p.posting_id).collect();
    assert_eq!(ids.len(), 35, "ids unique");
}

#[test]
fn url_variant_with_tracking_query_is_a_duplicate() {
    let r = ingest(&pull(), &rank()).unwrap();
    assert!(r.duplicates.iter().any(|d| d.reason == "same_url"), "{:?}", r.duplicates);
    assert!(r.duplicates.iter().any(|d| d.reason == "same_firm_title_location"));
}

#[test]
fn source_reliability_is_measured_and_yield_is_an_estimate() {
    let r = ingest(&pull(), &rank()).unwrap();
    let ats = r.sources.iter().find(|s| s.name == "Ashby/Greenhouse public APIs").unwrap();
    assert_eq!((ats.boards_ok, ats.boards_total), (13, 15));
    assert_eq!(ats.reliability, Some(13.0 / 15.0));
    assert_eq!(ats.reliability_basis, "measured: reachable boards / boards pulled");
    assert_eq!(ats.yield_estimate, "medium est");
    assert!(ats.yield_is_estimate);
    assert_eq!(ats.tier, "official");
    let referral = r.sources.iter().find(|s| s.name == "Referral").unwrap();
    assert_eq!(referral.reliability, None);
    assert_eq!(referral.yield_estimate, "highest est");
    assert_eq!(r.failed_boards, vec!["klarna".to_string(), "mistral".to_string()]);
}

#[test]
fn ingest_rejects_bad_input() {
    assert!(ingest(&serde_json::json!({}), &rank()).is_err());
    let mut p = pull();
    p["roles"][0]["age"] = Value::Null;
    assert!(ingest(&p, &rank()).unwrap_err().contains("age"));
}

#[test]
fn csv_crlf_and_no_trailing_newline() {
    let rows = parse_csv("a,b\r\n1,2\r\n3,4").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["b"], "2");
    assert_eq!(rows[1]["b"], "4");
    let rows = parse_csv("a,b\n5,").unwrap();
    assert_eq!(rows[0]["b"], "");
}

#[test]
fn each_required_field_is_checked_and_empty_location_is_none() {
    for k in ["co", "url", "title"] {
        let mut p = pull();
        p["roles"][0][k] = Value::String(" ".into());
        assert!(ingest(&p, &rank()).unwrap_err().contains("required"), "{k}");
    }
    let mut p = pull();
    p["roles"][0]["loc"] = Value::String(String::new());
    let r = ingest(&p, &rank()).unwrap();
    assert_eq!(r.postings[0].location, None);
    assert_eq!(r.postings[1].location.as_deref(), Some(p["roles"][1]["loc"].as_str().unwrap()));
}

#[test]
fn ingest_keeps_description_text_without_html() {
    let p: Value = serde_json::from_str(&std::fs::read_to_string(dir().join("pull_desc.json")).unwrap()).unwrap();
    let r = ingest(&p, &rank()).unwrap();
    assert!(r.postings.iter().all(|x| x.description.as_deref().is_some_and(|d| d.len() > 100)));
    assert!(r.postings.iter().all(|x| !x.description.as_deref().unwrap().contains("<p>")));
    let plain = ingest(&pull(), &rank()).unwrap();
    assert!(plain.postings.iter().all(|x| x.description.is_none()));
}

#[test]
fn a_raw_board_file_ingests_without_the_fixture_shape() {
    let ashby = serde_json::json!({
        "jobs": [{
            "title": "Backend Engineer",
            "jobUrl": "https://jobs.ashbyhq.com/northwind/aaaaaaaa-0000-4000-8000-000000000001",
            "location": "Stockholm",
            "isListed": true,
            "isRemote": false,
            "publishedAt": "2026-11-01T00:00:00Z",
            "descriptionPlain": "<p>Build ledger services.</p>"
        }]
    });
    let r = ingest(&ashby, &rank()).unwrap();
    assert_eq!(r.postings.len(), 1);
    assert_eq!(r.postings[0].firm, "northwind");
    assert_eq!(r.postings[0].source, "ashby");
    assert_eq!(r.postings[0].description.as_deref(), Some("Build ledger services."));
    assert!(r.postings[0].open);

    let greenhouse = serde_json::json!({
        "jobs": [{
            "title": "Backend Engineer",
            "absolute_url": "https://boards.greenhouse.io/brightlend/jobs/4242",
            "location": {"name": "Stockholm"},
            "content": "<p>TypeScript and React.</p>",
            "updated_at": "2026-11-02T00:00:00Z"
        }]
    });
    let g = ingest(&greenhouse, &rank()).unwrap();
    assert_eq!(g.postings[0].firm, "brightlend");
    assert_eq!(g.postings[0].source, "greenhouse");
    assert_eq!(g.postings[0].description.as_deref(), Some("TypeScript and React."));
}

#[test]
fn strip_html_keeps_text_and_bare_angle_brackets() {
    use kanithanj_core::select::ingest::strip_html;
    assert_eq!(strip_html("<p>Rust</p><b>and</b>  Go"), "Rust and Go");
    assert_eq!(strip_html("a > b"), "a > b");
}
