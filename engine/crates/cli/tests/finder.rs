//! Opportunity Finder CLI: fixture profile in, ranked shortlist out. Never submits.
use kanithanj_cli::run;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../eval/ranking-quality").canonicalize().unwrap()
}

#[test]
fn finder_prints_ranked_shortlist_with_why_and_gaps() {
    let dir = fixtures();
    let out = run(&["kanithanj", "finder", "--fixtures", dir.to_str().unwrap()]).unwrap();
    assert!(out.contains("never submits"), "{out}");
    assert!(out.contains("source: fixture"), "{out}");
    assert!(out.contains("Senior Full-stack Engineer"), "{out}");
    assert!(out.contains("Account Executive"), "{out}");
    assert!(out.contains("why:"), "{out}");
    assert!(out.contains("gaps:"), "{out}");
    // strong first, off-role last
    let fullstack = out.find("Senior Full-stack Engineer").unwrap();
    let sales = out.find("Account Executive").unwrap();
    assert!(fullstack < sales, "{out}");
}

#[test]
fn finder_json_has_a_numeric_score_and_gaps_on_every_row() {
    let dir = fixtures();
    let out = run(&["kanithanj", "finder", "--fixtures", dir.to_str().unwrap(), "--json"]).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["source"], "fixture");
    assert_eq!(v["n"], 9);
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 9);
    for row in rows {
        assert!(row["score"].as_f64().is_some(), "{row}");
        assert!(row["why"].as_str().unwrap().contains("score "), "{row}");
        assert!(row["gaps"].is_array(), "{row}");
    }
    assert_eq!(rows[0]["id"], "marigold-fullstack");
}

#[test]
fn live_without_postings_is_refused_and_labelled() {
    let dir = fixtures();
    let err = run(&["kanithanj", "finder", "--fixtures", dir.to_str().unwrap(), "--live"]).unwrap_err();
    assert!(err.contains("Live-board run is optional and must be labelled"), "{err}");
    assert!(err.contains("never fetches"), "{err}");
    assert!(err.contains("never submits"), "{err}");
}

#[test]
fn finder_help_says_it_never_submits() {
    let h = run(&["kanithanj", "finder", "--help"]).unwrap();
    assert!(h.contains("never submits"), "{h}");
    assert!(h.contains("live"), "{h}");
}
