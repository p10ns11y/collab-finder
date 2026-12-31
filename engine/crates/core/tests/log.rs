//! Ported from prototype tests/test_events.py (9 cases).
mod common;
use kanithanj_core::contract::{validate_action, validate_event, REQUIRED};
use kanithanj_core::log::{append, event, read_run, validate_line};
use serde_json::{json, Value};

#[test]
fn event_has_all_required_fields_and_validates() {
    let e = event("run-1", "find", "running").model("det:sweep@1").build();
    for k in REQUIRED {
        assert!(e.get(k).is_some(), "{k}");
    }
    assert_eq!(validate_event(&e), Ok(()));
}

#[test]
fn append_only_and_read_back() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("r.jsonl");
    append(&p, &event("run-1", "find", "running").build()).unwrap();
    append(&p, &event("run-1", "find", "done").build()).unwrap();
    let st: Vec<Value> = read_run(&p).unwrap().iter().map(|e| e["status"].clone()).collect();
    assert_eq!(st, [json!("running"), json!("done")]);
}

fn rejected_and_not_written(over: Value) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("r.jsonl");
    let mut e = event("run-1", "find", "running").build();
    for (k, v) in over.as_object().unwrap() {
        e[k] = v.clone();
    }
    assert!(append(&p, &e).is_err(), "{over}");
    assert!(!p.exists());
}

#[test]
fn invalid_run_id_pattern() {
    rejected_and_not_written(json!({"run_id": "RUN_1"}));
}
#[test]
fn invalid_s1_needs_confidence() {
    rejected_and_not_written(json!({"system": "s1"}));
}
#[test]
fn invalid_det_si_used() {
    rejected_and_not_written(json!({"system": "det", "si_used": true}));
}
#[test]
fn invalid_pick_done_human_only() {
    rejected_and_not_written(json!({"step": "pick", "status": "done"}));
}
#[test]
fn invalid_find_needs_user() {
    rejected_and_not_written(json!({"step": "find", "status": "needs_user"}));
}

#[test]
fn needs_user_must_name_what_is_needed() {
    assert!(validate_event(&event("run-1", "pick", "needs_user").data(json!({})).build()).is_err());
    assert_eq!(
        validate_event(&event("run-1", "pick", "needs_user").data(json!({"awaits": "approve"})).build()),
        Ok(())
    );
    assert!(validate_line("{\"run_id\": 1}").is_err());
}

#[test]
fn contract_golden_fixtures_validate() {
    for a in common::jsonl("actions.jsonl") {
        assert_eq!(validate_action(&a), Ok(()));
    }
}
