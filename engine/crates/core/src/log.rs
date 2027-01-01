//! Append-only JSONL event log. Validate before write; corrections are new events.
use crate::contract::validate_event;
use serde_json::{json, Map, Value};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// Builds a contract event with every required field present (null where n/a).
#[derive(Debug, Clone)]
pub struct EventBuilder {
    t: Option<f64>,
    ts: Option<String>,
    run_id: String,
    step: String,
    status: String,
    system: String,
    confidence: Option<f64>,
    model: Option<String>,
    escalated_from: Option<String>,
    cache: Option<String>,
    data: Value,
}

pub fn event(run_id: &str, step: &str, status: &str) -> EventBuilder {
    EventBuilder {
        t: None,
        ts: None,
        run_id: run_id.into(),
        step: step.into(),
        status: status.into(),
        system: "det".into(),
        confidence: None,
        model: None,
        escalated_from: None,
        cache: None,
        data: json!({}),
    }
}

impl EventBuilder {
    pub fn t(mut self, t: Option<f64>) -> Self {
        self.t = t;
        self
    }
    pub fn ts(mut self, ts: &str) -> Self {
        self.ts = Some(ts.into());
        self
    }
    pub fn system(mut self, s: &str) -> Self {
        self.system = s.into();
        self
    }
    pub fn model(mut self, m: &str) -> Self {
        self.model = Some(m.into());
        self
    }
    pub fn model_opt(mut self, m: Option<&str>) -> Self {
        self.model = m.map(String::from);
        self
    }
    pub fn confidence(mut self, c: Option<f64>) -> Self {
        self.confidence = c;
        self
    }
    pub fn escalated_from(mut self, e: Option<&str>) -> Self {
        self.escalated_from = e.map(String::from);
        self
    }
    pub fn cache(mut self, c: Option<&str>) -> Self {
        self.cache = c.map(String::from);
        self
    }
    pub fn data(mut self, d: Value) -> Self {
        self.data = d;
        self
    }
    /// `si_used` is derived: true exactly when the system is s2.
    pub fn build(self) -> Value {
        let mut e = Map::new();
        if let Some(t) = self.t {
            e.insert("t".into(), json!(t));
        }
        if let Some(ts) = self.ts {
            e.insert("ts".into(), json!(ts));
        }
        e.insert("run_id".into(), json!(self.run_id));
        e.insert("step".into(), json!(self.step));
        e.insert("status".into(), json!(self.status));
        e.insert("si_used".into(), json!(self.system == "s2"));
        e.insert("system".into(), json!(self.system));
        e.insert("confidence".into(), json!(self.confidence));
        e.insert("model".into(), json!(self.model));
        e.insert("escalated_from".into(), json!(self.escalated_from));
        e.insert("cache".into(), json!(self.cache));
        e.insert("data".into(), self.data);
        Value::Object(e)
    }
}

pub fn validate_line(line: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    validate_event(&v).map_err(|e| e.join("; "))?;
    Ok(v)
}

/// Validate, then append one line and fsync. Never rewrites. Single writer per run (the CLI process).
pub fn append(path: &Path, ev: &Value) -> Result<(), String> {
    validate_event(ev).map_err(|e| e.join("; "))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(ev).map_err(|e| e.to_string())?;
    line.push('\n');
    f.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())
}

pub fn read_run(path: &Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(|e| e.to_string())).collect()
}
