//! K3: frozen held-out labels vs text_fit. Labels were hash-committed before this runner existed.
use kanithanj_core::select::ranking_quality::{labels_sha256, load_set, run_dir};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../eval/ranking-quality").canonicalize().unwrap()
}

#[test]
fn frozen_hash_matches_the_committed_canonical_bytes() {
    let set = load_set(&fixtures()).unwrap();
    let computed = labels_sha256(&set.labels.roles);
    let committed = std::fs::read_to_string(fixtures().join("labels.sha256")).unwrap();
    assert_eq!(computed, committed.trim());
    assert_eq!(computed, set.expected_sha256);
    let canonical = std::fs::read_to_string(fixtures().join("labels.canonical.json")).unwrap();
    assert_eq!(kanithanj_core::select::ranking_quality::canonical_labels_bytes(&set.labels.roles), canonical);
}

#[test]
fn frozen_set_has_no_inversions_and_every_row_has_a_score_and_why() {
    let report = run_dir(&fixtures()).unwrap();
    assert!(report.ok(), "{}", report.render());
    assert_eq!(report.n_roles, 9);
    assert_eq!(report.n_pairs, 30, "3 strong × (2 mid + 2 weak + 2 off) + 2 mid × (2 weak + 2 off) + 2 weak × 2 off");
    assert_eq!(report.correct_pairs, report.n_pairs);
    assert_eq!(report.pairwise_accuracy, 1.0);
    for row in &report.rows {
        assert!(row.score.is_some(), "{} missing score\n{}", row.id, report.render());
        assert!(row.why.starts_with("score "), "{} why: {}", row.id, row.why);
        assert!(row.why.contains("(text_fit)"), "{} why: {}", row.id, row.why);
        assert!(row.why.len() > 16, "{} why too short: {}", row.id, row.why);
    }
}

#[test]
fn a_tampered_hash_file_is_not_ok() {
    let dir = fixtures();
    let set_ok = load_set(&dir).unwrap();
    let mut set = set_ok;
    set.expected_sha256 = "0".repeat(64);
    let report = kanithanj_core::select::ranking_quality::evaluate(&set);
    assert!(!report.labels_sha256_ok);
    assert!(!report.ok());
}
