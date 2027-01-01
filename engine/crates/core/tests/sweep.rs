//! Ported from prototype tests/test_sweep.py (6 cases).
use kanithanj_core::sweep::{dedupe_location, load_postings, normalise_url, sweep_config, title_family, Swept};
use std::collections::BTreeSet;
use std::path::PathBuf;

const NOW: &str = "2026-10-19T12:00:00+00:00";

fn run() -> Swept {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/n1/sources.json");
    sweep_config(&cfg, NOW).unwrap()
}

#[test]
fn all_known_shapes_parse() {
    let s: BTreeSet<String> = run().accepted.iter().map(|p| p.source.clone()).collect();
    assert_eq!(s, ["ashby", "greenhouse", "lever", "platsbanken", "teamtailor"].map(String::from).into());
}

#[test]
fn exact_dedupe_and_closed_and_unknown() {
    let r = run();
    let mut reasons: Vec<&str> = r.dropped.iter().map(|d| d.reason.as_str()).collect();
    reasons.sort();
    assert_eq!(reasons, ["closed", "closed", "duplicate_exact", "unknown_shape"]);
    assert_eq!(r.accepted.len(), 8);
    assert_eq!(r.accepted.iter().map(|p| &p.posting_id).collect::<BTreeSet<_>>().len(), 8);
}

#[test]
fn url_normalisation_strips_tracking() {
    assert_eq!(normalise_url("HTTPS://www.X.io/a/?utm_source=q&b=1#f"), normalise_url("https://x.io/a?b=1"));
}

#[test]
fn permit_mapping() {
    let r = run();
    let by = |t: &str| r.accepted.iter().find(|p| p.title == t).unwrap().work_permit.clone();
    assert_eq!(by("Product Engineer").as_deref(), Some("no"));
    assert_eq!(by("Systemutvecklare").as_deref(), Some("yes"));
}

#[test]
fn deterministic() {
    assert_eq!(run(), run());
}

#[test]
fn title_family_strips_seniority() {
    assert_eq!(title_family("Senior Backend Engineer II"), title_family("Backend Engineer"));
}

#[test]
fn old_posting_json_without_newer_fields_still_deserializes() {
    let old = r#"{"posting_id":"p1","url":"https://example.com/j/1","firm":"Synth","title":"Engineer","source":"ashby",
        "fetched_at":"2026-01-01T00:00:00Z","content_hash":"h","open":true,"published_at":null,"location":null,
        "country":null,"remote":null,"work_permit":null}"#;
    let p: kanithanj_core::sweep::Posting = serde_json::from_str(old).unwrap();
    assert_eq!(p.published_at_source, None);
    assert_eq!(p.remote_from_se, None);
    assert_eq!(p.description, None);
    let back = serde_json::to_value(&p).unwrap();
    assert!(back.get("published_at_source").is_none() && back.get("remote_from_se").is_none());
}

#[test]
fn repeated_location_parts_collapse() {
    assert_eq!(dedupe_location("Stockholm, Stockholm, Sweden"), "Stockholm, Sweden");
    assert_eq!(dedupe_location("Stockholm, sweden, Stockholm"), "Stockholm, sweden");
    assert_eq!(dedupe_location("Remote"), "Remote");
    let raw = serde_json::json!([{
        "url": "https://jobs.example.test/n/1",
        "title": "Engineer",
        "company": "Northwind",
        "location": "Stockholm, Stockholm, Sweden"
    }]);
    let (posts, _) = load_postings(&raw, "2026-10-23T00:00:00Z").unwrap();
    assert_eq!(posts[0].location.as_deref(), Some("Stockholm, Sweden"));
}
