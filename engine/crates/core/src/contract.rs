//! Contract v0 validator. Mirrors `contract/schemas/*.json` rule for rule (no network, no codegen).
//! The shared-schema CI job checks the same fixtures with the canonical JSON Schema validator.
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::OnceLock;

pub const LOOP: [&str; 7] = ["find", "pick", "why", "pack", "apply", "confirm", "followup"];
pub const STEPS: [&str; 8] = ["find", "pick", "why", "pack", "apply", "confirm", "followup", "steer"];
pub const STATUSES: [&str; 6] = ["running", "done", "failed", "needs_user", "focus_field.done", "focus_field.failed"];
pub const SYSTEMS: [&str; 4] = ["det", "s1", "s2", "human"];
pub const ACTIONS: [&str; 6] = ["approve", "undo_fill", "show_field", "confirm_submitted", "not_yet", "steer"];
pub const LISTENERS: [&str; 6] = ["idle", "working", "listening", "thinking", "needs_user", "done"];
pub const AWAITS: [&str; 3] = ["confirm_submitted", "approve", "show_field"];
pub const REQUIRED: [&str; 10] =
    ["run_id", "step", "status", "system", "si_used", "confidence", "model", "escalated_from", "cache", "data"];
const OPTIONAL: [&str; 3] = ["t", "ts", "listener"];

/// Statuses each step may carry (schema `allOf` per-step rows). An unknown step is an error, never an empty list.
pub fn statuses_for(step: &str) -> Result<&'static [&'static str], String> {
    Ok(match step {
        "find" | "why" => &["running", "done", "failed"],
        "pick" | "pack" => &["running", "done", "needs_user", "failed"],
        "apply" => &["running", "done", "needs_user", "focus_field.done", "focus_field.failed", "failed"],
        "confirm" => &["needs_user", "done"],
        "followup" => &["running", "done", "failed", "needs_user"],
        "steer" => &["done", "failed"],
        _ => return Err(format!("unknown step {step:?}")),
    })
}

fn run_id_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^run-[0-9a-z-]+$").expect("static regex"))
}

fn model_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9_.:-]*@[A-Za-z0-9_.-]+$").expect("static regex"))
}

pub fn valid_run_id(s: &str) -> bool {
    run_id_re().is_match(s)
}

struct Errs(Vec<String>);
impl Errs {
    fn check(&mut self, ok: bool, msg: impl Into<String>) {
        if !ok {
            self.0.push(msg.into());
        }
    }
    fn done(self) -> Result<(), Vec<String>> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(self.0)
        }
    }
}

fn is_enum(v: Option<&Value>, set: &[&str]) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| set.contains(&s))
}
fn str_or_absent(o: &Map<String, Value>, k: &str) -> bool {
    o.get(k).is_none_or(Value::is_string)
}
fn str_list_or_absent(o: &Map<String, Value>, k: &str) -> bool {
    o.get(k).is_none_or(|v| v.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
}
fn int_or_absent(o: &Map<String, Value>, k: &str) -> bool {
    o.get(k).is_none_or(|v| v.is_i64() || v.is_u64())
}

pub fn validate_event(e: &Value) -> Result<(), Vec<String>> {
    let mut x = Errs(vec![]);
    let Some(o) = e.as_object() else {
        return Err(vec!["<root>: not an object".into()]);
    };
    for k in REQUIRED {
        x.check(o.contains_key(k), format!("<root>: '{k}' is required"));
    }
    for k in o.keys() {
        x.check(REQUIRED.contains(&k.as_str()) || OPTIONAL.contains(&k.as_str()), format!("<root>: extra field '{k}'"));
    }
    if let Some(t) = o.get("t") {
        x.check(t.as_f64().is_some_and(|t| t >= 0.0), "t: must be a number >= 0");
    }
    x.check(str_or_absent(o, "ts"), "ts: must be a string");
    if let Some(r) = o.get("run_id") {
        x.check(r.as_str().is_some_and(valid_run_id), "run_id: must match ^run-[0-9a-z-]+$");
    }
    let step = o.get("step").and_then(Value::as_str);
    let status = o.get("status").and_then(Value::as_str);
    let system = o.get("system").and_then(Value::as_str);
    if o.contains_key("step") {
        x.check(is_enum(o.get("step"), &STEPS), "step: not in enum");
    }
    if o.contains_key("status") {
        x.check(is_enum(o.get("status"), &STATUSES), "status: not in enum");
    }
    if o.contains_key("system") {
        x.check(is_enum(o.get("system"), &SYSTEMS), "system: not in enum");
    }
    if let Some(v) = o.get("si_used") {
        x.check(v.is_boolean(), "si_used: must be boolean");
    }
    if let Some(v) = o.get("confidence") {
        x.check(v.is_null() || v.as_f64().is_some_and(|c| (0.0..=1.0).contains(&c)), "confidence: null or 0..1");
    }
    if let Some(v) = o.get("model") {
        x.check(v.is_null() || v.as_str().is_some_and(|m| model_re().is_match(m)), "model: null or id@version");
    }
    if let Some(v) = o.get("escalated_from") {
        x.check(v.is_null() || is_enum(Some(v), &["s1", "s2"]), "escalated_from: s1|s2|null");
    }
    if let Some(v) = o.get("cache") {
        x.check(v.is_null() || is_enum(Some(v), &["hit", "miss"]), "cache: hit|miss|null");
    }
    if o.contains_key("listener") {
        x.check(is_enum(o.get("listener"), &LISTENERS), "listener: not in enum");
    }
    let data = o.get("data");
    if let Some(d) = data {
        x.check(d.is_object(), "data: must be an object");
    }
    // Lane rules.
    let si_used = o.get("si_used").and_then(Value::as_bool);
    let model = o.get("model");
    let conf = o.get("confidence");
    match system {
        Some("s2") => {
            x.check(si_used == Some(true), "s2 => si_used true");
            x.check(model.is_some_and(Value::is_string), "s2 => model string");
        }
        Some("det" | "s1" | "human") => x.check(si_used != Some(true), "det/s1/human => si_used false"),
        _ => {}
    }
    if system == Some("s1") {
        x.check(conf.is_some_and(Value::is_number), "s1 => numeric confidence");
        x.check(model.is_some_and(Value::is_string), "s1 => model string");
    } else {
        x.check(conf.is_none_or(Value::is_null), "non-s1 => confidence null");
    }
    if o.get("escalated_from").and_then(Value::as_str) == Some("s1") {
        x.check(matches!(system, Some("s2" | "human")), "escalated_from s1 => system s2|human");
    }
    // Per-status payloads.
    let dobj = data.and_then(Value::as_object);
    if status == Some("needs_user") {
        if let Some(d) = dobj {
            check_needs_user(d, &mut x);
        }
    }
    if matches!(status, Some("focus_field.done" | "focus_field.failed")) {
        x.check(step == Some("apply"), "focus_field.* only on apply");
        if let Some(d) = dobj {
            x.check(d.get("field").is_some_and(Value::is_string), "focus_field: data.field required");
            x.check(str_or_absent(d, "host") && str_or_absent(d, "reason"), "focus_field: host/reason strings");
        }
    }
    if step == Some("steer") {
        if let Some(d) = dobj {
            x.check(d.contains_key("note") && d.contains_key("target"), "steer: data.note + data.target required");
        }
    }
    if matches!((step, status), (Some("confirm" | "pick"), Some("done"))) {
        x.check(system == Some("human"), "pick/done and confirm/done must be system human");
    }
    if let (Some(st), Some(ss)) = (step, status) {
        if STEPS.contains(&st) && STATUSES.contains(&ss) {
            x.check(statuses_for(st).is_ok_and(|s| s.contains(&ss)), format!("status {ss} not allowed for step {st}"));
        }
    }
    x.done()
}

fn check_needs_user(d: &Map<String, Value>, x: &mut Errs) {
    let named = ["field", "answer_id", "fields", "awaits"].iter().any(|k| d.contains_key(*k))
        || (d.contains_key("ready") && d.contains_key("total"));
    x.check(named, "needs_user: data must name what is needed");
    for k in ["field", "answer_id", "title", "draft", "label", "needs", "phase"] {
        x.check(str_or_absent(d, k), format!("needs_user: {k} must be a string"));
    }
    for k in ["fields", "actions"] {
        x.check(str_list_or_absent(d, k), format!("needs_user: {k} must be a string list"));
    }
    for k in ["ready", "total", "answer"] {
        x.check(int_or_absent(d, k), format!("needs_user: {k} must be an integer"));
    }
    if d.contains_key("awaits") {
        x.check(is_enum(d.get("awaits"), &AWAITS), "needs_user: awaits not in enum");
    }
}

pub fn validate_action(a: &Value) -> Result<(), Vec<String>> {
    let mut x = Errs(vec![]);
    let Some(o) = a.as_object() else {
        return Err(vec!["<root>: not an object".into()]);
    };
    x.check(is_enum(o.get("action"), &ACTIONS), "action: required, in enum");
    x.check(o.get("run_id").is_some_and(Value::is_string), "run_id: required string");
    x.check(str_or_absent(o, "at"), "at: must be a string");
    x.check(o.get("t").is_none_or(Value::is_number), "t: must be a number");
    if o.contains_key("target") {
        x.check(is_enum(o.get("target"), &["pick", "answer"]), "target: pick|answer");
    }
    for k in ["id", "answer_id", "field", "note", "step"] {
        x.check(str_or_absent(o, k), format!("{k}: must be a string"));
    }
    match o.get("action").and_then(Value::as_str) {
        Some("undo_fill" | "show_field") => x.check(o.contains_key("field"), "field required"),
        Some("approve") => {
            x.check(o.contains_key("target"), "approve: target required");
            match o.get("target").and_then(Value::as_str) {
                Some("pick") => x.check(o.contains_key("id"), "approve pick: id required"),
                Some("answer") => x.check(o.contains_key("answer_id"), "approve answer: answer_id required"),
                _ => {}
            }
        }
        Some("steer") => x.check(o.contains_key("note"), "steer: note required"),
        _ => {}
    }
    x.done()
}
