//! S1 provider interface: `decide()` returns a typed label with calibrated probabilities;
//! `extract()` returns typed values with source spans and never guesses (absent => None, p_null 1).
//! Providers are interchangeable; the router only sees `model` (id@version).
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq)]
pub enum S1Error {
    /// No such provider in this build.
    NotRegistered(String),
    /// Provider exists in the plan but needs his key or terms decision first.
    PendingKey(String),
    /// Bad task, schema or state.
    Invalid(String),
}

impl fmt::Display for S1Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            S1Error::NotRegistered(n) => write!(f, "S1 provider '{n}' not registered"),
            S1Error::PendingKey(n) => write!(f, "S1 provider '{n}' is pending-key"),
            S1Error::Invalid(m) => write!(f, "invalid S1 call: {m}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Accept,
    NeedsUser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Date,
    Email,
    Url,
    Money,
    BoolRemote,
    Phone,
}

impl FieldType {
    pub fn parse(s: &str) -> Result<Self, S1Error> {
        Ok(match s {
            "text" => FieldType::Text,
            "date" => FieldType::Date,
            "email" => FieldType::Email,
            "url" => FieldType::Url,
            "money" => FieldType::Money,
            "bool_remote" => FieldType::BoolRemote,
            "phone" => FieldType::Phone,
            other => return Err(S1Error::Invalid(format!("unknown field type {other}"))),
        })
    }
}

/// A provider-neutral task: name, the closed label set (at most 255, Jev's limit), version.
#[derive(Debug, Clone, PartialEq)]
pub struct S1Task {
    pub name: String,
    pub labels: Vec<String>,
    pub version: u32,
}

impl S1Task {
    pub fn new(name: &str, labels: &[&str]) -> Self {
        S1Task { name: name.into(), labels: labels.iter().map(|s| s.to_string()).collect(), version: 1 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Decision {
    /// None => abstain (needs_user).
    pub label: Option<String>,
    /// Calibrated probability per label; sums to 1 when the provider commits.
    pub probs: BTreeMap<String, f64>,
    pub confidence: f64,
    pub model: String,
    pub latency_ms: f64,
    pub cost_micro_usd: f64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extracted {
    pub name: String,
    pub value: Option<Value>,
    pub span: Option<(usize, usize)>,
    pub confidence: f64,
    pub p_null: f64,
}

impl Extracted {
    pub fn absent(name: &str) -> Self {
        Extracted { name: name.into(), value: None, span: None, confidence: 0.0, p_null: 1.0 }
    }
}

pub trait S1Provider {
    fn model(&self) -> &str;
    fn decide(&self, task: &S1Task, state: &Value) -> Result<Decision, S1Error>;
    fn extract(&self, text: &str, schema: &[(&str, FieldType)]) -> Result<Vec<Extracted>, S1Error>;
}

/// Jev price (TypeSafe, 15 Sep 2026): $0.042 per million input tokens, output free.
pub const JEV_MICRO_USD_PER_TOKEN: f64 = 0.042;

/// Rough token count for cost accounting (4 chars per token).
pub fn tokens(text: &str) -> f64 {
    (text.chars().count() as f64 / 4.0).ceil()
}

/// Compiled once per field type; extraction runs per posting.
fn compiled(t: FieldType) -> Option<&'static Regex> {
    static CELLS: [OnceLock<Option<Regex>>; 7] = [const { OnceLock::new() }; 7];
    CELLS[t as usize].get_or_init(|| LocalFallback::pattern(t).map(|p| Regex::new(p).expect("static regex"))).as_ref()
}

/// `Key: value` line lookup (case-insensitive key) returning the value's byte span.
fn key_line(text: &str, key: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some((k, v)) = body.split_once(':') {
            let v_trim = v.trim();
            if k.trim().eq_ignore_ascii_case(key) && !v_trim.is_empty() {
                let start = at + k.len() + 1 + (v.len() - v.trim_start().len());
                return Some((start, start + v_trim.len()));
            }
        }
        at += line.len();
    }
    None
}

fn check_task(task: &S1Task) -> Result<(), S1Error> {
    if task.labels.is_empty() || task.labels.len() > 255 {
        return Err(S1Error::Invalid(format!("{}: 1..=255 labels", task.name)));
    }
    Ok(())
}

/// Deterministic, offline baseline. Decides only when a rule is exact; extracts with tiny regexes.
pub struct LocalFallback;

impl LocalFallback {
    pub const MODEL: &'static str = "local:fallback@1";
    fn pattern(t: FieldType) -> Option<&'static str> {
        Some(match t {
            FieldType::Date => {
                r"(?i)\b(\d{4}-\d{2}-\d{2}|(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.? \d{1,2}(?:st|nd|rd|th)?,? \d{4}|\d{1,2} (?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]* \d{4})\b"
            }
            FieldType::Email => r"\b([\w.+-]+@[\w-]+\.[\w.-]*\w)\b",
            FieldType::Url => r"(https?://[^\s,]*[^\s,.])",
            FieldType::Money => {
                r"((?:[$€£]\s?(?:\d{1,3}(?:[,.]\d{3})+(?:\.\d{2})?|\d{4,}|\d{2,3}\s?[kK])(?:\s?(?:-|–|to)\s?[$€£]?\s?(?:\d{1,3}(?:[,.]\d{3})+(?:\.\d{2})?|\d{4,}|\d{2,3}\s?[kK]))?(?:\s?(?:USD|EUR|GBP|SEK))?)|\b\d[\d ,.]*\s?(?:SEK|EUR|USD|GBP|kr)\b)"
            }
            FieldType::BoolRemote => r"(?i)\b(remote)\b",
            FieldType::Phone => r"(\+\d{1,3}[\d ()-]{6,}\d)",
            FieldType::Text => return None,
        })
    }
}

impl S1Provider for LocalFallback {
    fn model(&self) -> &str {
        Self::MODEL
    }

    fn decide(&self, task: &S1Task, state: &Value) -> Result<Decision, S1Error> {
        check_task(task)?;
        let exact = (task.name == "eligibility")
            .then(|| state["work_permit"].as_str())
            .flatten()
            .filter(|v| task.labels.iter().any(|l| l == v));
        let mut probs = BTreeMap::new();
        if let Some(v) = exact {
            probs.insert(v.to_string(), 1.0);
        }
        Ok(Decision {
            label: exact.map(String::from),
            confidence: if exact.is_some() { 1.0 } else { 0.0 },
            probs,
            model: Self::MODEL.into(),
            latency_ms: 0.0,
            cost_micro_usd: 0.0,
            reasons: vec![if exact.is_some() { "exact field" } else { "abstain: no local rule" }.into()],
        })
    }

    fn extract(&self, text: &str, schema: &[(&str, FieldType)]) -> Result<Vec<Extracted>, S1Error> {
        Ok(schema
            .iter()
            .map(|(name, t)| {
                let hit =
                    compiled(*t).and_then(|r| r.captures(text)).and_then(|c| c.get(1)).map(|m| (m.start(), m.end()));
                // Text fields have no regex: they read a `Name: value` line.
                let hit = if *t == FieldType::Text { hit.or_else(|| key_line(text, name)) } else { hit };
                match hit {
                    Some((a, b)) => {
                        let m = &text[a..b];
                        let v = if *t == FieldType::BoolRemote { json!(true) } else { json!(m.trim()) };
                        Extracted {
                            name: name.to_string(),
                            value: Some(v),
                            span: Some((a, b)),
                            confidence: 0.6,
                            p_null: 0.0,
                        }
                    }
                    None => Extracted::absent(name),
                }
            })
            .collect())
    }
}

/// Offline stand-in for Cloudflare Clef (decide) and Clairic (extract). Keyword evidence, calibrated
/// by a simple smoothed vote; deterministic latency and Jev-priced cost so the scoreboard is stable.
/// It is a mock: numbers describe this heuristic, not the real models.
pub struct MockClef;

const YES: [&str; 9] = ["eu", "europe", "emea", "sweden", "stockholm", "nordics", "cet", "gothenburg", "malmö"];
const NO: [&str; 7] = ["us only", "united states", "usa", "americas", "pst", "us time", "apac only"];

impl MockClef {
    pub const MODEL: &'static str = "mock:clef@0";
}

fn words(s: &str) -> String {
    format!(" {} ", s.to_lowercase().replace([',', '.', '(', ')', '/', ';'], " "))
}

impl S1Provider for MockClef {
    fn model(&self) -> &str {
        Self::MODEL
    }

    fn decide(&self, task: &S1Task, state: &Value) -> Result<Decision, S1Error> {
        check_task(task)?;
        let want = ["yes", "no", "unknown"];
        if !task.labels.iter().all(|l| want.contains(&l.as_str())) {
            return Err(S1Error::Invalid(format!("{}: labels must be yes/no/unknown", task.name)));
        }
        let loc = state["location"].as_str().unwrap_or_default();
        let w = words(loc);
        let hits = |set: &[&str]| set.iter().filter(|k| w.contains(&format!(" {k} "))).count() as f64;
        let (y, n) = (hits(&YES), hits(&NO));
        let raw =
            [("yes", 0.5 + 2.0 * y), ("no", 0.5 + 2.0 * n), ("unknown", 1.0 + if y + n == 0.0 { 2.0 } else { 0.0 })];
        let total: f64 = raw.iter().filter(|(l, _)| task.labels.iter().any(|t| t == l)).map(|(_, v)| v).sum();
        let probs: BTreeMap<String, f64> = raw
            .iter()
            .filter(|(l, _)| task.labels.iter().any(|t| t == l))
            .map(|(l, v)| (l.to_string(), v / total))
            .collect();
        let (label, conf) =
            probs.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(l, p)| (l.clone(), *p)).unwrap_or_default();
        let tok = tokens(loc) + 8.0;
        Ok(Decision {
            label: Some(label),
            probs,
            confidence: conf,
            model: Self::MODEL.into(),
            latency_ms: 70.0 + tok,
            cost_micro_usd: tok * JEV_MICRO_USD_PER_TOKEN,
            reasons: vec![format!("evidence yes={y} no={n}")],
        })
    }

    /// Clairic-style extraction over "Key: value." lines; falls back to the local patterns.
    fn extract(&self, text: &str, schema: &[(&str, FieldType)]) -> Result<Vec<Extracted>, S1Error> {
        let local = LocalFallback.extract(text, schema)?;
        Ok(schema
            .iter()
            .zip(local)
            .map(|((name, _), base)| match key_line(text, name) {
                Some((a, b)) => Extracted {
                    name: name.to_string(),
                    value: Some(json!(&text[a..b])),
                    span: Some((a, b)),
                    confidence: 0.9,
                    p_null: 0.02,
                },
                None => base,
            })
            .collect())
    }
}

/// Provider registry. Live remote providers are not compiled in during Phase 1.
pub fn get(name: &str) -> Result<Box<dyn S1Provider>, S1Error> {
    match name {
        "local" => Ok(Box::new(LocalFallback)),
        "mock-clef" => Ok(Box::new(MockClef)),
        "jev" => Err(S1Error::PendingKey("jev".into())),
        other => Err(S1Error::NotRegistered(other.into())),
    }
}

/// S1 result -> accept or needs_user. Abstain or low confidence never guesses.
pub fn route(d: &Decision, threshold: f64) -> Route {
    if d.label.is_some() && d.confidence >= threshold {
        Route::Accept
    } else {
        Route::NeedsUser
    }
}
