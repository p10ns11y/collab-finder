//! Contract v0: the 10 canonical contract tests, ported.
mod common;
use common::*;
use kanithanj_core::contract::{validate_action, validate_event, LOOP};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn base(over: Value) -> Value {
    let mut e = json!({"run_id": "run-1", "step": "why", "status": "done", "system": "s2",
        "si_used": true, "confidence": null, "model": "si:why@1",
        "escalated_from": null, "cache": "hit", "data": {}});
    for (k, v) in over.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

#[test]
fn actions_valid() {
    for a in jsonl("actions.jsonl") {
        assert_eq!(validate_action(&a), Ok(()), "{a}");
    }
}

#[test]
fn undo_fill_needs_field() {
    assert!(validate_action(&json!({"action": "undo_fill", "run_id": "run-1"})).is_err());
}

#[test]
fn s2_must_set_si_used() {
    assert!(validate_event(&base(json!({"si_used": false}))).is_err());
}

#[test]
fn s2_requires_model() {
    assert!(validate_event(&base(json!({"model": null, "cache": "miss"}))).is_err());
}

#[test]
fn pick_done_must_be_human() {
    let e = base(json!({"step": "pick", "system": "s1", "si_used": false, "confidence": 0.9,
        "model": "own:fit-ranker@1", "cache": "miss"}));
    assert!(validate_event(&e).is_err());
}

#[test]
fn model_needs_version() {
    let e = base(json!({"step": "pick", "status": "running", "system": "s1", "si_used": false,
        "confidence": 0.8, "model": "fit-ranker", "cache": "miss"}));
    assert!(validate_event(&e).is_err());
}

#[test]
fn design_fixture_valid() {
    let evs = jsonl("events.jsonl");
    assert_eq!(evs.len(), 29);
    for (i, e) in evs.iter().enumerate() {
        assert_eq!(validate_event(e), Ok(()), "line {}", i + 1);
    }
}

#[test]
fn fernway_actions_valid() {
    for a in jsonl("lab-actions.jsonl") {
        assert_eq!(validate_action(&a), Ok(()), "{a}");
    }
}

#[test]
fn fernway_loop_order_and_lanes() {
    let evs = jsonl("events.jsonl");
    let mut order: Vec<&str> = vec![];
    for e in &evs {
        let s = e["step"].as_str().unwrap();
        if s != "steer" && !order.contains(&s) {
            order.push(s);
        }
    }
    assert_eq!(order, LOOP);
    let systems: BTreeSet<&str> = evs.iter().map(|e| e["system"].as_str().unwrap()).collect();
    assert_eq!(systems, BTreeSet::from(["det", "s1", "s2", "human"]));
    assert!(evs.iter().any(|e| e["escalated_from"] == "s1"));
}

#[test]
fn invalid_cases_rejected() {
    let cases = jsonl("invalid-cases.jsonl");
    assert_eq!(cases.len(), 15);
    for c in cases {
        assert!(validate_event(&c["event"]).is_err(), "accepted invalid: {}", c["why_invalid"]);
    }
}

#[test]
fn a_misspelled_step_is_an_error_not_an_empty_list() {
    use kanithanj_core::contract::{statuses_for, STEPS};
    let err = statuses_for("aply").unwrap_err();
    assert!(err.contains("aply"), "{err}");
    for s in STEPS {
        assert!(!statuses_for(s).unwrap().is_empty(), "step {s} has statuses");
    }
}
