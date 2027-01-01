//! KSP-51: rules-only why with stable rule_ids, checked against the REAL queue in KANITHANJ_DATA_DIR
//! (a local dir outside git). The real-data tests are #[ignore]d: run them with
//! `KANITHANJ_DATA_DIR=<dir> cargo test -p kanithanj-core --test why_rules -- --ignored`. No real data is in the repo.
use kanithanj_core::rules::{apply_hard_rules, HistoryRow, Profile};
use kanithanj_core::sweep::Posting;
use kanithanj_core::why::{data_dir, decide, explain, Verdict, RULE_IDS};
use std::path::PathBuf;

const NOW: &str = "2026-10-27T07:00:00+00:00";

fn real() -> Option<(Vec<Posting>, Profile, Vec<HistoryRow>, serde_json::Value)> {
    let d = match data_dir(None) {
        Ok(Some(d)) => d,
        // these tests are #[ignore]d; run on purpose without the dir they fail instead of passing empty
        other => panic!("KANITHANJ_DATA_DIR not set or refused: {other:?}"),
    };
    let rd = |n: &str| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(d.join(n)).unwrap()).unwrap();
    Some((
        serde_json::from_value(rd("postings.json")).unwrap(),
        serde_json::from_value(rd("profile.json")).unwrap(),
        serde_json::from_value(rd("history.json")).unwrap(),
        rd("scores.json"),
    ))
}

#[test]
fn rule_ids_are_stable_and_unique() {
    let mut v = RULE_IDS.to_vec();
    v.sort();
    v.dedup();
    assert_eq!(v.len(), RULE_IDS.len());
    assert!(RULE_IDS.iter().all(|r| r.starts_with("rules.") || r.starts_with("rank.")));
}

#[test]
fn data_dir_inside_the_repo_is_refused() {
    let inside = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    assert!(data_dir(Some(&inside)).is_err());
    assert!(data_dir(Some(&std::env::temp_dir())).unwrap().is_some());
}

#[test]
fn why_path_has_no_network_or_model_code() {
    let src = include_str!("../src/why.rs");
    for bad in ["std::net", "TcpStream", "reqwest", "ureq", "http://", "https://", "kanithanj_s1"] {
        assert!(!src.contains(bad), "why.rs must stay rules-only: found {bad}");
    }
}

#[test]
#[ignore = "needs KANITHANJ_DATA_DIR"]
fn every_reason_has_a_rule_id_and_first_drop_matches_hard_rules_on_real_queue() {
    let Some((posts, prof, hist, _)) = real() else { return };
    let out = apply_hard_rules(&posts, &prof, &hist, NOW).unwrap();
    let dropped: std::collections::BTreeMap<_, _> = out.drops.iter().map(|d| (d.posting_id.clone(), d)).collect();
    for p in &posts {
        let r = decide(p, &prof, &hist, NOW).unwrap();
        assert!(r.iter().all(|x| RULE_IDS.contains(&x.rule_id)));
        let first = r.iter().find(|x| x.verdict == Verdict::Drop);
        if let Some(f) = first {
            assert_eq!(f.reason, dropped.get(&p.posting_id).map(|d| d.reason), "{}", p.posting_id);
        }
    }
}

#[test]
#[ignore = "needs KANITHANJ_DATA_DIR"]
fn every_active_ledger_firm_is_hidden_on_real_queue() {
    let Some((posts, prof, hist, _)) = real() else { return };
    // Firms in the job index are slugs ("acme-labs"); the ledger uses names ("Acme Labs"). firm_key joins them.
    for h in hist.iter().filter(|h| h.outcome == "applied") {
        let key = kanithanj_core::rules::firm_key(&h.firm);
        let Some(p) = posts.iter().find(|p| kanithanj_core::rules::firm_key(&p.firm) == key && p.open) else {
            continue;
        };
        let r = explain(&posts, &prof, &hist, NOW, &p.posting_id, None, 5).unwrap();
        assert!(r.iter().any(|x| x.verdict == Verdict::Drop), "{} should be hidden: {r:?}", p.posting_id);
    }
}

#[test]
#[ignore = "needs KANITHANJ_DATA_DIR"]
fn why_works_for_any_real_posting_without_a_trace() {
    let Some((posts, prof, hist, scores)) = real() else { return };
    for p in posts.iter().step_by(997) {
        let r = explain(&posts, &prof, &hist, NOW, &p.posting_id, Some(&scores), 5).unwrap();
        assert!(!r.is_empty());
        let r2 = explain(&posts, &prof, &hist, NOW, &p.posting_id, Some(&scores), 5).unwrap();
        assert_eq!(r, r2, "deterministic");
    }
}
