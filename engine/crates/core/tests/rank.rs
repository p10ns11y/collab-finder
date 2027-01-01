//! c11 today: 17 Oct 2026 top 5 fixture (public posting data, rubric-estimate scores).
use kanithanj_core::rank::{overlap, rank_shortlist};
use kanithanj_core::rules::{apply_hard_rules, Profile};
use kanithanj_core::sweep::Posting;
use serde_json::Value;
use std::path::PathBuf;

const CLOCK: &str = "2026-10-17T19:47:00+00:00";

fn fx(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/top5-2026-10-17").join(name);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}
fn survivors() -> Vec<Posting> {
    let posts: Vec<Posting> = serde_json::from_value(fx("postings.json")).unwrap();
    let prof: Profile = serde_json::from_value(fx("profile.json")).unwrap();
    apply_hard_rules(&posts, &prof, &[], CLOCK).unwrap().survivors
}
fn ids(v: &[kanithanj_core::rank::Ranked]) -> Vec<String> {
    v.iter().map(|r| r.posting_id.clone()).collect()
}
fn reference() -> Vec<String> {
    fx("reference.json")["top5"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect()
}

#[test]
fn hard_rules_drop_only_the_85_day_old_enode_posting() {
    let s = survivors();
    assert_eq!(s.len(), 6);
    assert!(!s.iter().any(|p| p.posting_id == "enode"));
}

#[test]
fn det_ranker_orders_known_scores_first_then_unknown_by_freshness() {
    let r = rank_shortlist(&survivors(), &fx("scores.json"), 5).unwrap();
    assert_eq!(ids(&r), ["resend", "pleo", "elevenlabs", "modal", "legora"]);
    assert_eq!(r[0].score, Some(82.0));
    assert_eq!(r[0].score_kind, "rubric_estimate");
    assert_eq!(r[4].score, None);
    assert_eq!(r[4].score_kind, "unknown");
}

#[test]
fn det_baseline_reproduces_4_of_5_of_the_17_oct_top5() {
    let r = rank_shortlist(&survivors(), &fx("scores.json"), 5).unwrap();
    assert_eq!(overlap(&ids(&r), &reference()), 4);
}

#[test]
fn rank_rejects_bad_scores_file_and_respects_n() {
    assert!(rank_shortlist(&survivors(), &serde_json::json!({}), 5).is_err());
    assert_eq!(rank_shortlist(&survivors(), &fx("scores.json"), 2).unwrap().len(), 2);
    assert_eq!(rank_shortlist(&survivors(), &fx("scores.json"), 99).unwrap().len(), 6);
}

#[test]
fn overlap_counts_shared_ids_once() {
    let a: Vec<String> = ["a", "b", "b"].iter().map(|s| s.to_string()).collect();
    let b: Vec<String> = ["b", "c"].iter().map(|s| s.to_string()).collect();
    assert_eq!(overlap(&a, &b), 1);
    assert_eq!(overlap(&[], &b), 0);
}

#[test]
fn reference_engine_top5_matches_det_ranker() {
    let r = rank_shortlist(&survivors(), &fx("scores.json"), 5).unwrap();
    let pinned: Vec<String> =
        fx("reference.json")["engine_top5"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect();
    assert_eq!(ids(&r), pinned);
}
