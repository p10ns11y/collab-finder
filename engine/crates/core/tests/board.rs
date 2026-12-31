//! KSP-51 gap 3: plain job-board rows normalise into the full Posting schema; full rows stay strict.
//! gap 2: why reasons are sourced, Unknown when the data is missing. Synthetic fixtures only.
use kanithanj_core::rules::Profile;
use kanithanj_core::sweep::{load_postings, normalise_url, sha256_hex};
use kanithanj_core::why::why_reasons;
use serde_json::{json, Value};
use std::path::PathBuf;

const NOW: &str = "2026-10-26T21:00:00+00:00";

fn board() -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/board/postings.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn board_rows_normalise_deterministically() {
    let (a, fmt) = load_postings(&board(), NOW).unwrap();
    let (b, _) = load_postings(&board(), NOW).unwrap();
    assert_eq!(fmt, "board");
    assert_eq!(a, b);
    assert_eq!(a.len(), 3);
    let p = &a[0];
    let want =
        format!("p-{}", &sha256_hex(&normalise_url("https://jobs.example.com/acme/1111?utm_source=board"))[..12]);
    assert_eq!(p.posting_id, want);
    assert_eq!(p.content_hash, sha256_hex(&board()[0].to_string()));
    assert_eq!((p.source.as_str(), p.fetched_at.as_str(), p.open), ("board_file", NOW, true));
    assert_eq!(p.firm, "Acme Synthetic");
    assert_eq!(p.published_at.as_deref(), Some("2026-10-20T00:00:00+00:00"));
    assert_eq!(p.published_at_source.as_deref(), Some("read"));
    assert_eq!(p.remote, Some(true));
    assert_eq!(p.work_permit.as_deref(), Some("unknown"));
    assert_eq!(a[1].firm, "Borealis Synthetic");
    assert_eq!(a[1].remote, None);
    assert_eq!(
        (a[2].published_at.as_ref(), a[2].published_at_source.as_ref(), a[2].location.as_ref()),
        (None, None, None)
    );
}

#[test]
fn content_hash_changes_with_text() {
    let mut v = board();
    v[0]["description"] = json!("changed");
    let (a, _) = load_postings(&v, NOW).unwrap();
    let (b, _) = load_postings(&board(), NOW).unwrap();
    assert_eq!(a[0].posting_id, b[0].posting_id);
    assert_ne!(a[0].content_hash, b[0].content_hash);
}

#[test]
fn board_rows_reject_missing_or_bad_fields() {
    for bad in [
        json!([{"title": "t", "company": "c"}]),
        json!([{"url": "https://x.example/1", "company": "c"}]),
        json!([{"url": "https://x.example/1", "title": "t"}]),
        json!([{"url": "ftp://x.example/1", "title": "t", "company": "c"}]),
        json!([{"url": "https://x.example/1", "title": "t", "company": "c", "posted": "last week"}]),
        json!([{"url": "https://x.example/1", "title": "t", "company": "c"}, {"url": "https://x.example/1#a", "title": "u", "company": "c"}]),
        json!({"url": "https://x.example/1"}),
    ] {
        assert!(load_postings(&bad, NOW).is_err(), "{bad}");
    }
}

#[test]
fn full_schema_stays_strict() {
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/top5-2026-10-17/postings.json");
    let full: Value = serde_json::from_str(&std::fs::read_to_string(fx).unwrap()).unwrap();
    let (p, fmt) = load_postings(&full, NOW).unwrap();
    assert_eq!((fmt, p.len()), ("full", 7));
    // A row that claims the full schema but lacks a required field is rejected, not treated as a board row.
    let mut partial = full[0].clone();
    partial.as_object_mut().unwrap().remove("content_hash");
    assert!(load_postings(&json!([partial]), NOW).is_err());
    let mut partial = full[0].clone();
    partial.as_object_mut().unwrap().remove("open");
    assert!(load_postings(&json!([partial]), NOW).is_err());
}

#[test]
fn why_reasons_are_sourced_and_mark_unknowns() {
    let (p, _) = load_postings(&board(), NOW).unwrap();
    let r = why_reasons(&p[0], &Profile::default(), NOW, None, None, None).unwrap();
    let get = |c: &str| r.iter().find(|x| x["claim"].as_str().unwrap().starts_with(c)).unwrap().clone();
    assert_eq!(get("fresh")["value"], 6);
    assert_eq!(get("work permit")["value"], "Unknown");
    assert_eq!(get("work permit")["known"], false);
    assert_eq!(get("fit score")["value"], "Unknown");
    assert!(r.iter().all(|x| !x["basis"].as_str().unwrap().is_empty()));
    let r2 = why_reasons(&p[2], &Profile::default(), NOW, None, None, None).unwrap();
    assert!(r2.iter().any(|x| x["claim"] == "published date" && x["known"] == false));
    assert!(r2.iter().any(|x| x["claim"] == "location" && x["value"] == "Unknown"));
    let row = json!({"posting_id": p[0].posting_id, "score": 74.0, "score_kind": "rubric_estimate"});
    let r3 = why_reasons(&p[0], &Profile::default(), NOW, Some((1, 5, &row)), None, None).unwrap();
    assert!(r3.iter().any(|x| x["claim"] == "ranked 2 of 5"));
    assert!(r3.iter().any(|x| x["claim"] == "fit score (rubric_estimate)" && x["value"] == 74.0));
}
