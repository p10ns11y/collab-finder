//! Eval harness contract (card 05).
use kanithanj_eval::{check, generate, scoreboard, Scoreboard};
use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../eval")
}

#[test]
fn fifty_synthetic_postings_regenerate_exactly() {
    let ps = generate();
    assert_eq!(ps.len(), 50);
    let committed = std::fs::read_to_string(root().join("postings.jsonl")).unwrap();
    let lines: Vec<String> = ps.iter().map(|p| serde_json::to_string(p).unwrap()).collect();
    assert_eq!(committed.trim_end(), lines.join("\n"));
    let labels: std::collections::BTreeSet<&str> = ps.iter().map(|p| p.gold_eligibility.as_str()).collect();
    assert_eq!(labels.len(), 3, "yes, no and unknown all present");
    assert!(ps.iter().all(|p| p.synthetic));
}

#[test]
fn scoreboard_has_every_row_and_metric() {
    let sb = scoreboard(&generate());
    let ids: Vec<&str> = sb.decide.iter().map(|r| r.provider.as_str()).collect();
    assert!(ids.contains(&"mock:clef@0") && ids.contains(&"local:fallback@1"));
    let jev = sb.decide.iter().find(|r| r.provider == "jev").unwrap();
    assert_eq!(jev.status, "pending-key");
    assert!(jev.accuracy.is_none());
    let clef = sb.decide.iter().find(|r| r.provider == "clef").unwrap();
    assert_eq!(clef.status, "pending-decision");
    for r in sb.decide.iter().filter(|r| r.status == "ok") {
        let (a, e) = (r.accuracy.unwrap(), r.ece.unwrap());
        assert!((0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&e), "{}", r.provider);
        assert!(r.p50_latency_ms.is_some() && r.cost_micro_usd_per_50.is_some());
    }
    for r in sb.extract.iter().filter(|r| r.status == "ok") {
        assert!((0.0..=1.0).contains(&r.field_f1.unwrap()));
        assert!((0.0..=1.0).contains(&r.empty_when_absent.unwrap()));
    }
}

#[test]
fn committed_scoreboard_is_current_and_not_regressed() {
    let text = std::fs::read_to_string(root().join("scoreboard.json")).unwrap();
    let committed: Scoreboard = serde_json::from_str(&text).unwrap();
    let now = scoreboard(&generate());
    assert_eq!(check(&committed, &now), Ok(()));
    let v: Value = serde_json::to_value(&now).unwrap();
    assert_eq!(v, serde_json::from_str::<Value>(&text).unwrap(), "re-run `cargo run -p kanithanj-eval -- --write`");
}

#[test]
fn check_flags_a_worse_metric() {
    let base = scoreboard(&generate());
    let mut worse = base.clone();
    let r = worse.decide.iter_mut().find(|r| r.provider == "mock:clef@0").unwrap();
    r.accuracy = r.accuracy.map(|a| a - 0.1);
    assert!(check(&base, &worse).is_err());
    let mut costly = base.clone();
    let r = costly.decide.iter_mut().find(|r| r.provider == "mock:clef@0").unwrap();
    r.cost_micro_usd_per_50 = r.cost_micro_usd_per_50.map(|c| c + 1.0);
    assert!(check(&base, &costly).is_err());
}

#[test]
fn ece_and_f1_reference_values() {
    use kanithanj_eval::{ece, f1};
    assert_eq!(ece(&[(1.0, true), (1.0, true)]), 0.0);
    assert!((ece(&[(0.9, false), (0.9, false)]) - 0.9).abs() < 1e-12);
    assert_eq!(f1(2, 0, 0), 1.0);
    assert_eq!(f1(0, 0, 0), 0.0);
    assert!((f1(1, 1, 1) - 0.5).abs() < 1e-12);
}
