//! A run in progress: turns work items and user actions into contract events.
//! Lane fields (system, si_used, confidence, model, escalated_from, cache) are always set here,
//! from the routing table, never taken from the caller.
use crate::contract::{validate_action, validate_event};
use crate::log::event;
use crate::machine::{apply_event, Run};
use crate::route::{lookup, Effect, Lane as Route};
use kanithanj_s1::policy::{lane, plan_fills, FieldMatch, FillLedger, Lane, Thresholds};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct Session {
    run: Run,
    host: String,
    events: Vec<Value>,
    cache: BTreeSet<String>,
    fills: FillLedger,
    escalated: BTreeSet<String>,
    pick_ids: Vec<String>,
    pending_answers: BTreeSet<String>,
    answers_total: u64,
    pending_fields: BTreeSet<String>,
}

struct Lanes<'a> {
    system: &'a str,
    confidence: Option<f64>,
    model: Option<&'a str>,
    escalated_from: Option<&'a str>,
    cache: Option<&'a str>,
}

const DET: Lanes<'static> = Lanes { system: "det", confidence: None, model: None, escalated_from: None, cache: None };
const HUMAN: Lanes<'static> = Lanes { system: "human", ..DET };

impl Session {
    pub fn new(run_id: &str, host: &str) -> Self {
        Session {
            run: Run::new(run_id),
            host: host.into(),
            events: vec![],
            cache: BTreeSet::new(),
            fills: FillLedger::default(),
            escalated: BTreeSet::new(),
            pick_ids: vec![],
            pending_answers: BTreeSet::new(),
            answers_total: 0,
            pending_fields: BTreeSet::new(),
        }
    }

    pub fn from_scenario(s: &Value) -> Result<Self, String> {
        let id = s["run_id"].as_str().ok_or("scenario: run_id missing")?;
        let mut me = Session::new(id, s["host"].as_str().unwrap_or("laptop-1"));
        for k in s["cache_seed"].as_array().into_iter().flatten() {
            me.cache.insert(k.as_str().unwrap_or_default().to_string());
        }
        Ok(me)
    }

    pub fn events(&self) -> &[Value] {
        &self.events
    }
    pub fn run(&self) -> &Run {
        &self.run
    }
    /// Fields S1 filled that are still in place (undo removes them).
    pub fn filled(&self) -> Vec<String> {
        self.fills.fields()
    }

    /// One scenario item: either `{action}` or a work item `{sub, status, data, s1?, cache_key?}`.
    pub fn step_item(&mut self, item: &Value) -> Result<Vec<Value>, String> {
        let t = item["t"].as_f64();
        if item.get("action").is_some() {
            return self.act(&item["action"], t);
        }
        self.work(item, t).map(|e| vec![e])
    }

    fn work(&mut self, item: &Value, t: Option<f64>) -> Result<Value, String> {
        let name = item["sub"].as_str().ok_or("work item: sub missing")?;
        let sub = lookup(name).ok_or_else(|| format!("unknown sub-decision {name}"))?;
        let status = item["status"].as_str().ok_or("work item: status missing")?;
        let mut data = item["data"].as_object().cloned().unwrap_or_default();
        let lanes = match sub.lane {
            Route::Det => Lanes { model: sub.model, ..DET },
            Route::S1 => {
                let conf = if name == "apply.field_match" {
                    self.plan_fills(&item["s1"]["matches"], sub.accept_hi, &mut data)?
                } else {
                    item["s1"]["confidence"].as_f64().ok_or("s1 item: confidence missing")?
                };
                mark_mode(&mut data, sub.effect, conf, sub.accept_hi);
                Lanes {
                    system: "s1",
                    confidence: Some(conf),
                    model: sub.model,
                    escalated_from: None,
                    cache: Some("miss"),
                }
            }
            Route::S2 | Route::S2FromS1 => {
                if sub.lane == Route::S2FromS1 {
                    let f = data.get("field").and_then(Value::as_str).unwrap_or_default();
                    if !self.escalated.contains(f) {
                        return Err(format!("{f} was not escalated by S1"));
                    }
                }
                let key = item["cache_key"].as_str().ok_or("s2 item: cache_key missing")?.to_string();
                let hit = !self.cache.insert(key);
                Lanes {
                    system: "s2",
                    confidence: None,
                    model: sub.model,
                    escalated_from: (sub.lane == Route::S2FromS1).then_some("s1"),
                    cache: Some(if hit { "hit" } else { "miss" }),
                }
            }
        };
        self.track(sub.step, status, &data);
        self.emit(t, sub.step, status, lanes, Value::Object(data))
    }

    /// S1 field matches -> fills and escalations via the S1 policy. Returns the lowest filled p.
    fn plan_fills(&mut self, matches: &Value, hi: f64, data: &mut Map<String, Value>) -> Result<f64, String> {
        let mut ms = vec![];
        for m in matches.as_array().ok_or("field_match: matches[] missing")? {
            ms.push(FieldMatch {
                field: m["field"].as_str().ok_or("field_match: field missing")?.into(),
                label: m["label"].as_str().unwrap_or_default().into(),
                value: m["value"].as_str().map(String::from),
                p: m["p"].as_f64().ok_or("field_match: p missing")?,
                effect: Effect::Reversible,
            });
        }
        let plan = plan_fills(&ms, Thresholds::hi(hi));
        for f in &plan.filled {
            self.fills.fill(&f.field, None, f.value.clone().unwrap_or_default())?;
        }
        self.escalated.extend(plan.escalate.iter().map(|f| f.field.clone()));
        let filled: Vec<Value> = plan
            .filled
            .iter()
            .map(|f| json!({"field": f.field, "label": f.label, "value": f.value, "p": f.p}))
            .collect();
        let esc: Vec<Value> =
            plan.escalate.iter().map(|f| json!({"field": f.field, "label": f.label, "p": f.p})).collect();
        let conf = plan.filled.iter().map(|f| f.p).fold(f64::NAN, f64::min);
        data.insert("accept_hi".into(), json!(hi));
        data.insert("filled".into(), Value::Array(filled));
        data.insert("escalate".into(), Value::Array(esc));
        Ok(if conf.is_nan() { 0.0 } else { conf })
    }

    fn track(&mut self, step: &str, status: &str, data: &Map<String, Value>) {
        if let Some(r) = data.get("ranked").and_then(Value::as_array) {
            self.pick_ids = r.iter().filter_map(|x| x["id"].as_str().map(String::from)).collect();
        }
        if step == "pack" {
            if let Some(n) = data.get("answer").and_then(Value::as_u64) {
                self.answers_total = self.answers_total.max(n);
            }
        }
        if status == "needs_user" {
            if let Some(a) = data.get("answer_id").and_then(Value::as_str) {
                self.pending_answers.insert(a.into());
            }
            if step == "apply" {
                if let Some(f) = data.get("field").and_then(Value::as_str) {
                    self.pending_fields.insert(f.into());
                }
            }
        }
    }

    fn emit(&mut self, t: Option<f64>, step: &str, status: &str, l: Lanes, data: Value) -> Result<Value, String> {
        let e = event(&self.run.id, step, status)
            .t(t)
            .system(l.system)
            .confidence(l.confidence)
            .model_opt(l.model)
            .escalated_from(l.escalated_from)
            .cache(l.cache)
            .data(data)
            .build();
        validate_event(&e).map_err(|x| x.join("; "))?;
        self.run = apply_event(&self.run, &e)
            .map_err(|x| format!("{x}: {}/{} -> {step}/{status}", self.run.step, self.run.status))?;
        self.events.push(e.clone());
        Ok(e)
    }

    /// A user action from the view or CLI. Returns the events it produced (append only).
    pub fn act(&mut self, a: &Value, t: Option<f64>) -> Result<Vec<Value>, String> {
        validate_action(a).map_err(|x| x.join("; "))?;
        let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
        let ev = match (a["action"].as_str().unwrap_or_default(), a["target"].as_str()) {
            ("approve", Some("pick")) => {
                let id = s("id");
                if !self.pick_ids.contains(&id) {
                    return Err(format!("{id} not in today's pick queue"));
                }
                self.emit(t, "pick", "done", HUMAN, json!({"id": id, "by": "you"}))?
            }
            ("approve", _) => {
                let id = s("answer_id");
                if !self.pending_answers.contains(&id) {
                    return Err(format!("answer {id} is not waiting for approval"));
                }
                let n = self.answers_total;
                let e = self.emit(t, "pack", "done", DET, json!({"answers": format!("{n}/{n}")}))?;
                self.pending_answers.remove(&id);
                e
            }
            ("show_field", _) => {
                let f = s("field");
                if self.pending_fields.contains(&f) {
                    let e = self.emit(t, "apply", "focus_field.done", DET, json!({"field": f, "host": self.host}))?;
                    self.pending_fields.remove(&f);
                    e
                } else {
                    let d = json!({"field": f, "host": self.host, "reason": "unknown_field"});
                    self.emit(t, "apply", "focus_field.failed", DET, d)?
                }
            }
            ("undo_fill", _) => {
                let f = s("field");
                if !self.fills.fields().contains(&f) {
                    return Err(format!("{f} was not filled by S1"));
                }
                let mut probe = self.fills.clone();
                let prev = probe.undo(&f)?;
                let e =
                    self.emit(t, "apply", "running", DET, json!({"phase": "undo", "field": f, "restored": prev}))?;
                self.fills = probe;
                e
            }
            ("confirm_submitted", _) => self.emit(t, "confirm", "done", HUMAN, json!({"by": "you"}))?,
            ("not_yet", _) => {
                self.emit(t, "confirm", "needs_user", DET, json!({"awaits": "confirm_submitted", "phase": "not_yet"}))?
            }
            ("steer", _) => {
                let target = a["step"].as_str().unwrap_or("pick");
                self.emit(t, "steer", "done", DET, json!({"note": s("note"), "target": target, "compiled": null}))?
            }
            (other, _) => return Err(format!("unsupported action {other}")),
        };
        Ok(vec![ev])
    }
}

/// Tag S1 output with what the policy lets it do.
fn mark_mode(data: &mut Map<String, Value>, effect: Effect, conf: f64, hi: f64) {
    let mode = match lane(effect, conf, Thresholds::hi(hi)) {
        Lane::S1Acts => {
            data.insert("reversible".into(), json!(true));
            "acts"
        }
        Lane::S1Suggests => "suggests",
        Lane::EscalateS2 => "escalates",
        Lane::Human => "human",
    };
    data.insert("mode".into(), json!(mode));
    if effect == Effect::ToEmployer && mode == "suggests" {
        data.insert("reason".into(), json!("goes to employer"));
    }
}
