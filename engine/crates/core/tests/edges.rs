//! Edge cases added in ADD_DELETE (card 02), aimed at mutants the ported cases missed.
use kanithanj_core::contract::{validate_action, validate_event};
use kanithanj_core::log::event;
use kanithanj_core::machine::{legal, replay};
use kanithanj_core::rules::{apply_hard_rules, DropReason, HistoryRow, Profile};
use kanithanj_core::sweep::{normalise_url, sweep, title_family, Posting, Source};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn machine_same_step_edges() {
    assert!(legal(("pack", "failed"), ("pack", "running")));
    assert!(!legal(("pack", "failed"), ("pack", "done")));
    assert!(!legal(("pack", "done"), ("pack", "running")));
    assert!(legal(("find", "done"), ("find", "done")));
    assert!(!legal(("find", "running"), ("steer", "done")));
    assert!(!legal(("pick", "done"), ("why", "needs_user")));
}

#[test]
fn machine_cross_step_edges() {
    assert!(legal(("pick", "failed"), ("find", "running")));
    assert!(!legal(("pack", "failed"), ("apply", "running")));
    assert!(!legal(("find", "done"), ("pick", "done")), "no skipping the human pick");
    assert!(legal(("apply", "focus_field.done"), ("confirm", "needs_user")));
    assert!(!legal(("apply", "running"), ("confirm", "needs_user")));
    assert!(!legal(("pick", "done"), ("apply", "running")), "one step at a time");
}

#[test]
fn replay_skips_recorded_rejections_only() {
    let ok = event("run-1", "find", "running").build();
    let rej = event("run-1", "pick", "failed").data(json!({"error": "illegal_transition"})).build();
    assert_eq!(replay("run-1", &[ok.clone(), rej]).unwrap().state(), ("find", "running"));
    let done = event("run-1", "find", "done").build();
    let pick = event("run-1", "pick", "running").build();
    let nos = event("run-1", "pick", "failed").data(json!({"error": "no_survivors"})).build();
    assert_eq!(replay("run-1", &[ok, done, pick, nos]).unwrap().state(), ("pick", "failed"));
}

#[test]
fn contract_action_conditionals() {
    for bad in [
        json!({"action": "approve", "run_id": "run-1"}),
        json!({"action": "approve", "target": "pick", "run_id": "run-1"}),
        json!({"action": "approve", "target": "answer", "run_id": "run-1"}),
        json!({"action": "steer", "run_id": "run-1"}),
        json!({"action": "show_field", "run_id": "run-1", "field": 3}),
    ] {
        assert!(validate_action(&bad).is_err(), "{bad}");
    }
}

#[test]
fn contract_payload_types() {
    let nu = |d| event("run-1", "pack", "needs_user").data(d).build();
    assert!(validate_event(&nu(json!({"fields": "x"}))).is_err());
    assert!(validate_event(&nu(json!({"ready": 1}))).is_err());
    assert_eq!(validate_event(&nu(json!({"ready": 1, "total": 3}))), Ok(()));
    assert!(validate_event(&nu(json!({"ready": 1.5, "total": 3}))).is_err());
    assert!(validate_event(&nu(json!({"awaits": "approve", "title": 1}))).is_err());
    assert!(validate_event(&nu(json!({"awaits": "submit"}))).is_err());
    assert!(validate_event(&event("run-1", "steer", "running").data(json!({"note": "n", "target": "pick"})).build())
        .is_err());
    assert!(validate_event(&event("run-1", "steer", "done").data(json!({"note": "n"})).build()).is_err());
    assert!(validate_event(&event("run-1", "apply", "focus_field.done").data(json!({})).build()).is_err());
    assert!(validate_event(
        &event("run-1", "apply", "focus_field.done").data(json!({"field": "f", "host": 1})).build()
    )
    .is_err());
}

fn post(id: &str, firm: &str, title: &str, published: &str) -> Posting {
    Posting {
        posting_id: id.into(),
        firm: firm.into(),
        title: title.into(),
        open: true,
        work_permit: Some("yes".into()),
        published_at: Some(published.into()),
        ..Posting::default()
    }
}
fn hist(firm: &str, title: &str, outcome: &str) -> HistoryRow {
    HistoryRow { firm: firm.into(), title: title.into(), outcome: outcome.into(), at: "2026-10-10T00:00:00Z".into() }
}
const NOW: &str = "2026-10-19T12:00:00+00:00";

#[test]
fn rules_edges() {
    let p = || post("1", "F", "Engineer", "2026-10-18T00:00:00Z");
    let two = Profile { max_active_per_firm: 2, ..Profile::default() };
    let h = vec![hist("F", "Designer", "applied"), hist("F", "Writer", "in_flight")];
    assert_eq!(apply_hard_rules(&[p()], &two, &h, NOW).unwrap().drops[0].reason, DropReason::Duplicate);
    let other_family = vec![hist("F", "Designer", "rejected")];
    let out = apply_hard_rules(&[p()], &Profile::default(), &other_family, NOW).unwrap();
    assert!(out.survivors.is_empty(), "{out:?}");
    assert_eq!(out.drops[0].reason, DropReason::SameFirmReject);
    assert!(out.drops[0].detail.contains("Designer"), "{}", out.drops[0].detail);
    assert!(out.drops[0].detail.contains("2026-10-10"), "{}", out.drops[0].detail);
    let edge = post("1", "F", "Engineer", "2026-09-28T12:00:00Z");
    assert_eq!(
        apply_hard_rules(&[edge], &Profile::default(), &[], NOW).unwrap().survivors.len(),
        1,
        "21 days is fresh"
    );
}

#[test]
fn sweep_edges() {
    assert_eq!(normalise_url("https://x.io/a?b=1&utm_x=2"), "https://x.io/a?b=1");
    assert_eq!(title_family("Senior Backend Engineer"), "backend engineer");
    let src = |kind: &str| Source { kind: kind.into(), firm: "Firm".into(), path: "-".into() };
    let lever = json!([{"hostedUrl": "https://jobs.lever.co/f/1", "text": "A", "createdAt": 1760600000000_i64,
        "categories": {"location": "Berlin"}, "state": "published", "workplaceType": "remote"}]);
    let tt = json!({"data": [{"links": {"careersite-job-url": "https://t.example/2"},
        "attributes": {"title": "B", "created-at": "2026-10-16T10:00:00+02:00", "location": "Berlin", "remote-status": "fully"}}]});
    let r = sweep(&[(src("lever"), lever), (src("teamtailor"), tt)], NOW, &BTreeMap::new());
    assert_eq!(r.accepted.len(), 2);
    assert!(r.accepted.iter().all(|p| p.remote == Some(true)));
    assert!(r.accepted.iter().all(|p| p.work_permit.as_deref() == Some("unknown")));
}
