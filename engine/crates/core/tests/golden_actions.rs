//! Golden run + user actions + focus_field (contract v0, Fleet Desk additions 3 and 4).
mod common;
use common::*;
use kanithanj_core::contract::validate_event;
use kanithanj_core::golden::run_scenario;
use kanithanj_core::session::Session;
use serde_json::{json, Value};

/// Read one JSON fixture from contract/fixtures.
fn json(name: &str) -> Value {
    let path = common::contract_dir().join("fixtures").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

const TOP: [&str; 6] = ["system", "si_used", "confidence", "model", "escalated_from", "cache"];

#[test]
fn golden_run_matches_fixture_field_for_field() {
    let want = jsonl("events.jsonl");
    let got = run_scenario(&json("scenario-run-0007.json")).expect("scenario runs");
    assert_eq!(got.len(), want.len(), "event count");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        for k in TOP {
            assert_eq!(g[k], w[k], "line {} field {k}", i + 1);
        }
        assert_eq!(g, w, "line {}", i + 1);
        assert_eq!(validate_event(g), Ok(()), "line {}", i + 1);
    }
}

#[test]
fn golden_lanes_come_from_the_core_not_the_scenario() {
    let sc = json("scenario-run-0007.json");
    for it in sc["items"].as_array().unwrap() {
        for k in TOP {
            assert!(it.get(k).is_none(), "scenario must not carry {k}: {it}");
        }
    }
}

/// A session parked at the given point of the synthetic run (items before index `upto`).
fn session_upto(upto: usize) -> Session {
    let sc = json("scenario-run-0007.json");
    let mut s = Session::from_scenario(&sc).unwrap();
    for it in &sc["items"].as_array().unwrap()[..upto] {
        s.step_item(it).unwrap();
    }
    s
}

fn idx(pred: impl Fn(&Value) -> bool) -> usize {
    let sc = json("scenario-run-0007.json");
    sc["items"].as_array().unwrap().iter().position(pred).unwrap()
}

fn act(s: &mut Session, a: Value) -> Result<Vec<Value>, String> {
    s.act(&a, None)
}

#[test]
fn action_choose_pick_is_human() {
    let mut s = session_upto(idx(|i| i["action"]["target"] == "pick"));
    let out = act(&mut s, json!({"action": "approve", "target": "pick", "run_id": "run-0007", "id": "j1"})).unwrap();
    assert_eq!(
        (out[0]["step"].as_str(), out[0]["status"].as_str(), out[0]["system"].as_str()),
        (Some("pick"), Some("done"), Some("human"))
    );
    assert_eq!(out[0]["data"]["id"], "j1");
}

#[test]
fn action_choose_unknown_id_rejected() {
    let mut s = session_upto(idx(|i| i["action"]["target"] == "pick"));
    assert!(act(&mut s, json!({"action": "approve", "target": "pick", "run_id": "run-0007", "id": "j9"})).is_err());
}

#[test]
fn action_approve_answer_closes_pack() {
    let mut s = session_upto(idx(|i| i["action"]["target"] == "answer"));
    let bad = act(&mut s, json!({"action": "approve", "target": "answer", "run_id": "run-0007", "answer_id": "nope"}));
    assert!(bad.is_err());
    let out =
        act(&mut s, json!({"action": "approve", "target": "answer", "run_id": "run-0007", "answer_id": "incident"}))
            .unwrap();
    assert_eq!((out[0]["step"].as_str(), out[0]["status"].as_str()), (Some("pack"), Some("done")));
}

#[test]
fn action_show_field_focus_done() {
    let mut s = session_upto(idx(|i| i["action"]["action"] == "show_field"));
    let out = act(&mut s, json!({"action": "show_field", "run_id": "run-0007", "field": "start_date"})).unwrap();
    assert_eq!(out[0]["status"], "focus_field.done");
    assert_eq!(out[0]["data"], json!({"field": "start_date", "host": "laptop-1"}));
}

#[test]
fn action_show_field_focus_failed_for_unknown_field() {
    let mut s = session_upto(idx(|i| i["action"]["action"] == "show_field"));
    let out = act(&mut s, json!({"action": "show_field", "run_id": "run-0007", "field": "ghost"})).unwrap();
    assert_eq!(out[0]["status"], "focus_field.failed");
    assert_eq!(out[0]["step"], "apply");
    assert_eq!(out[0]["data"]["reason"], "unknown_field");
    assert_eq!(validate_event(&out[0]), Ok(()));
}

#[test]
fn action_undo_fill_compensates_without_rewriting_history() {
    let mut s = session_upto(idx(|i| i["sub"] == "apply.field_escalation"));
    let before = s.events().len();
    let out = act(&mut s, json!({"action": "undo_fill", "run_id": "run-0007", "field": "phone"})).unwrap();
    assert_eq!(s.events().len(), before + 1, "append only");
    assert_eq!(out[0]["data"]["phase"], "undo");
    assert_eq!(out[0]["data"]["field"], "phone");
    assert!(s.filled().iter().all(|f| f != "phone"));
    assert!(
        act(&mut s, json!({"action": "undo_fill", "run_id": "run-0007", "field": "phone"})).is_err(),
        "double undo"
    );
}

#[test]
fn action_confirm_submitted_and_not_yet() {
    let at = idx(|i| i["action"]["action"] == "confirm_submitted");
    let mut s = session_upto(at);
    let wait = act(&mut s, json!({"action": "not_yet", "run_id": "run-0007"})).unwrap();
    assert_eq!((wait[0]["step"].as_str(), wait[0]["status"].as_str()), (Some("confirm"), Some("needs_user")));
    let done = act(&mut s, json!({"action": "confirm_submitted", "run_id": "run-0007"})).unwrap();
    assert_eq!((done[0]["status"].as_str(), done[0]["system"].as_str()), (Some("done"), Some("human")));
}

#[test]
fn confirm_submitted_before_confirm_step_is_illegal() {
    let mut s = session_upto(idx(|i| i["action"]["target"] == "pick"));
    assert!(act(&mut s, json!({"action": "confirm_submitted", "run_id": "run-0007"})).is_err());
}

#[test]
fn invalid_action_rejected() {
    let mut s = session_upto(3);
    assert!(act(&mut s, json!({"action": "undo_fill", "run_id": "run-0007"})).is_err());
}

#[test]
fn core_emits_exact_confirm_needs_user() {
    let got = run_scenario(&json("scenario-run-0007.json")).unwrap();
    let names: Vec<String> =
        got.iter().map(|e| format!("{}.{}", e["step"].as_str().unwrap(), e["status"].as_str().unwrap())).collect();
    assert!(names.iter().any(|n| n == "confirm.needs_user"), "lab expects confirm.needs_user");
    let c = got.iter().find(|e| e["step"] == "confirm" && e["status"] == "needs_user").unwrap();
    assert_eq!(c["data"]["awaits"], "confirm_submitted");
}

fn at_apply() -> Session {
    session_upto(idx(|i| i["sub"] == "apply.field_match"))
}

#[test]
fn field_match_fills_only_high_confidence_matches_with_values() {
    let mut s = at_apply();
    let item = json!({"sub": "apply.field_match", "status": "running", "data": {"phase": "hint"}, "s1": {"matches": [
        {"field": "name", "label": "Name", "value": "Sam Okoro", "p": 0.95},
        {"field": "city", "label": "City", "p": 0.99},
        {"field": "notice", "label": "Notice", "value": "1 month", "p": 0.89}]}});
    let e = s.step_item(&item).unwrap().remove(0);
    assert_eq!(s.filled(), vec!["name".to_string()]);
    assert_eq!(e["confidence"], 0.95);
    let esc: Vec<&str> =
        e["data"]["escalate"].as_array().unwrap().iter().map(|x| x["field"].as_str().unwrap()).collect();
    assert_eq!(esc, ["city", "notice"]);
}

#[test]
fn escalation_requires_prior_s1_handoff() {
    let mut s = at_apply();
    let item =
        json!({"sub": "apply.field_escalation", "status": "running", "data": {"field": "name"}, "cache_key": "k"});
    assert!(s.step_item(&item).is_err());
}

#[test]
fn reversible_s1_below_threshold_does_not_act() {
    let mut s = session_upto(3);
    let item = json!({"sub": "pick.fit_rank", "status": "running", "data": {"ranked": []}, "s1": {"confidence": 0.5}});
    let e = s.step_item(&item).unwrap().remove(0);
    assert_eq!(e["data"]["mode"], "escalates");
    assert!(e["data"].get("reversible").is_none());
}

#[test]
fn s2_cache_hits_on_repeat_key() {
    let mut s = session_upto(idx(|i| i["sub"] == "why.reasons"));
    let item = json!({"sub": "why.reasons", "status": "running", "data": {"phase": "thinking"}, "cache_key": "same"});
    assert_eq!(s.step_item(&item).unwrap()[0]["cache"], "miss");
    assert_eq!(s.step_item(&item).unwrap()[0]["cache"], "hit");
}
