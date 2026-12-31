//! Ported from prototype tests/test_machine.py (9 cases).
use kanithanj_core::contract::{statuses_for, LOOP};
use kanithanj_core::log::event;
use kanithanj_core::machine::{apply_event, legal, Run, GUARDED, IDLE};
use serde_json::{json, Value};

const HAPPY: [(&str, &str, &str); 14] = [
    ("find", "running", "det"),
    ("find", "done", "det"),
    ("find", "done", "det"),
    ("pick", "running", "det"),
    ("pick", "needs_user", "det"),
    ("pick", "done", "human"),
    ("why", "done", "det"),
    ("pack", "running", "det"),
    ("pack", "done", "det"),
    ("apply", "needs_user", "det"),
    ("confirm", "needs_user", "det"),
    ("confirm", "needs_user", "det"),
    ("confirm", "done", "human"),
    ("followup", "done", "det"),
];

fn ev(step: &str, status: &str, system: &str) -> Value {
    event("run-1", step, status).system(system).data(json!({"awaits": "approve"})).build()
}

#[test]
fn happy_path_headless() {
    let mut r = Run::new("run-1");
    for (s, st, sy) in HAPPY {
        r = apply_event(&r, &ev(s, st, sy)).unwrap_or_else(|e| panic!("{s}/{st}: {e}"));
    }
    assert_eq!(r.state(), ("followup", "done"));
}

#[test]
fn illegal_from_idle_to_pick() {
    assert!(!legal(IDLE, ("pick", "running")));
}
#[test]
fn illegal_pack_done_to_confirm_done() {
    assert!(!legal(("pack", "done"), ("confirm", "done")));
}
#[test]
fn illegal_skip_human_pick() {
    assert!(!legal(("pick", "needs_user"), ("pack", "running")));
}
#[test]
fn illegal_apply_done_ever() {
    assert!(!legal(("apply", "needs_user"), ("apply", "done")));
}

#[test]
fn illegal_transition_keeps_state() {
    let r = Run::new("run-1");
    let err = apply_event(&r, &ev("pack", "running", "det")).unwrap_err();
    assert_eq!(err.to_string(), "illegal_transition");
    assert_eq!(r.state(), IDLE);
}

#[test]
fn human_gates_enforced_even_if_unvalidated() {
    let r = Run::at("run-1", "pick", "needs_user");
    assert_eq!(apply_event(&r, &ev("pick", "done", "det")).unwrap_err().to_string(), "human_only_gate");
}

#[test]
fn no_send_or_submit_without_needs_user() {
    let mut states = vec![IDLE];
    for s in LOOP {
        for st in statuses_for(s).unwrap() {
            states.push((s, st));
        }
    }
    for from in &states {
        for to in GUARDED {
            if legal(*from, to) {
                assert_eq!(from.1, "needs_user", "{from:?} -> {to:?}");
            }
        }
    }
}

#[test]
fn steer_stores_note_only() {
    let r = Run::at("run-1", "pick", "needs_user");
    let e = event("run-1", "steer", "done").data(json!({"note": "n", "target": "pick"})).build();
    let r2 = apply_event(&r, &e).unwrap();
    assert_eq!(r2.state(), ("pick", "needs_user"));
    assert_eq!(r2.notes, ["n"]);
}
