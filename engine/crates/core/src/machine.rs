//! Run state machine over the locked Fernway loop. The core owns truth; views only mirror it.
use crate::contract::{statuses_for, LOOP};
use serde_json::Value;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Illegal {
    RunIdMismatch,
    HumanOnlyGate,
    IllegalTransition,
}

impl fmt::Display for Illegal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Illegal::RunIdMismatch => "run_id_mismatch",
            Illegal::HumanOnlyGate => "human_only_gate",
            Illegal::IllegalTransition => "illegal_transition",
        })
    }
}

/// `data.error` values that record a refused transition (state unchanged).
pub const REJECTIONS: [&str; 3] = ["illegal_transition", "human_only_gate", "run_id_mismatch"];

pub const IDLE: (&str, &str) = ("idle", "idle");
/// Steps that would send mail or submit: only reachable from `needs_user`.
pub const GUARDED: [(&str, &str); 2] = [("apply", "done"), ("confirm", "done")];
pub const HUMAN_ONLY: [(&str, &str); 2] = [("pick", "done"), ("confirm", "done")];

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub id: String,
    pub step: String,
    pub status: String,
    pub notes: Vec<String>,
}

impl Run {
    pub fn new(id: &str) -> Self {
        Run { id: id.into(), step: "idle".into(), status: "idle".into(), notes: vec![] }
    }
    pub fn at(id: &str, step: &str, status: &str) -> Self {
        Run { id: id.into(), step: step.into(), status: status.into(), notes: vec![] }
    }
    pub fn state(&self) -> (&str, &str) {
        (&self.step, &self.status)
    }
}

fn next_steps(step: &str) -> &'static [&'static str] {
    match step {
        "find" => &["pick"],
        "pick" => &["why", "pack"],
        "why" => &["pack"],
        "pack" => &["apply"],
        "apply" => &["confirm"],
        "confirm" => &["followup"],
        _ => &[],
    }
}

/// Is `from -> to` a legal transition? Pure; enumerable in tests.
pub fn legal(from: (&str, &str), to: (&str, &str)) -> bool {
    let (fs, fst) = from;
    let (ts, tst) = to;
    if !LOOP.contains(&ts) || !statuses_for(ts).is_ok_and(|s| s.contains(&tst)) || to == ("apply", "done") {
        return false;
    }
    if from == IDLE {
        return to == ("find", "running");
    }
    if fs == ts {
        return match fst {
            "failed" => tst == "running",
            "done" => fs == "find" && tst == "done",
            _ => !(GUARDED.contains(&to) && fst != "needs_user"),
        };
    }
    if fst == "failed" {
        return fs == "pick" && to == ("find", "running");
    }
    let leaving = fst == "done" || (fs == "apply" && matches!(fst, "needs_user" | "focus_field.done"));
    // Entering a step: never straight into a human-only `done` (confirm has no `running`).
    let entry_ok = matches!(tst, "running" | "needs_user" | "done") && !HUMAN_ONLY.contains(&to);
    leaving && entry_ok && next_steps(fs).contains(&ts)
}

/// Advance a run by one event. Never mutates the input run.
pub fn apply_event(run: &Run, ev: &Value) -> Result<Run, Illegal> {
    if ev["run_id"].as_str() != Some(run.id.as_str()) {
        return Err(Illegal::RunIdMismatch);
    }
    let step = ev["step"].as_str().unwrap_or_default();
    let status = ev["status"].as_str().unwrap_or_default();
    if step == "steer" {
        let mut r = run.clone();
        r.notes.push(ev["data"]["note"].as_str().unwrap_or_default().to_string());
        return Ok(r);
    }
    if HUMAN_ONLY.contains(&(step, status)) && ev["system"] != "human" {
        return Err(Illegal::HumanOnlyGate);
    }
    if !legal(run.state(), (step, status)) {
        return Err(Illegal::IllegalTransition);
    }
    Ok(Run { step: step.into(), status: status.into(), ..run.clone() })
}

/// Rebuild a run from its log. Recorded rejections (`failed` + `illegal_transition`) leave state unchanged.
pub fn replay(id: &str, events: &[Value]) -> Result<Run, Illegal> {
    let mut r = Run::new(id);
    for e in events {
        if e["status"] == "failed" && e["data"]["error"].as_str().is_some_and(|x| REJECTIONS.contains(&x)) {
            continue;
        }
        r = apply_event(&r, e)?;
    }
    Ok(r)
}
