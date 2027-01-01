//! Eval harness over 50 synthetic postings: extract (Clairic role) -> decide (Clef/Jev role).
//! Offline and deterministic so CI can check it. Synthetic data only.
use kanithanj_s1::provider::{get, FieldType, S1Provider, S1Task};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const N: usize = 50;

/// Extraction schema (plan: title, company, location, remote, salary, deadline, apply URL, contact).
pub const SCHEMA: [(&str, FieldType); 8] = [
    ("title", FieldType::Text),
    ("company", FieldType::Text),
    ("location", FieldType::Text),
    ("remote", FieldType::BoolRemote),
    ("salary", FieldType::Money),
    ("deadline", FieldType::Date),
    ("apply_url", FieldType::Url),
    ("email", FieldType::Email),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Posting {
    pub id: String,
    pub synthetic: bool,
    pub text: String,
    /// Gold values; absent fields are omitted (extractors must return null for them).
    pub gold: BTreeMap<String, Value>,
    /// Eligibility from the free-text location: yes | no | unknown.
    pub gold_eligibility: String,
}

const TITLES: [&str; 10] = [
    "Platform Engineer",
    "Backend Engineer",
    "Site Reliability Engineer",
    "Tools Engineer",
    "Full-stack Engineer",
    "Data Engineer",
    "Security Engineer",
    "Frontend Engineer",
    "Infrastructure Engineer",
    "Developer Productivity Engineer",
];
const FIRMS: [&str; 7] = [
    "Marigold Systems",
    "Quillmark",
    "Brightline Robotics",
    "Alder & Finch",
    "Cobalt Harbor",
    "Northwind Labs",
    "Tailspin",
];
/// (location text, gold eligibility). Includes hard cases a keyword model should miss.
const LOCS: [(&str, &str); 17] = [
    ("Remote, EU", "yes"),
    ("Stockholm, Sweden", "yes"),
    ("Remote (EMEA timezones)", "yes"),
    ("Berlin or remote in Europe", "yes"),
    ("Gothenburg, hybrid", "yes"),
    ("Remote, CET +/- 2h", "yes"),
    ("Remote, US only", "no"),
    ("New York, United States", "no"),
    ("Remote (Americas)", "no"),
    ("San Francisco, USA", "no"),
    ("Singapore, APAC only", "no"),
    ("Toronto, Canada", "no"),
    ("Remote", "unknown"),
    ("Anywhere", "unknown"),
    ("London", "unknown"),
    ("Lisbon, Portugal", "yes"),
    ("Remote, GMT-5 to GMT+1", "unknown"),
];

fn gold_remote(loc: &str) -> Option<bool> {
    loc.to_lowercase().contains("remote").then_some(true)
}

/// The 50 postings, generated from index arithmetic only (no RNG, no personal data).
pub fn generate() -> Vec<Posting> {
    (0..N)
        .map(|i| {
            let (t, f, (loc, elig)) = (TITLES[i % 10], FIRMS[(i * 3) % 7], LOCS[(i * 7) % 17]);
            let salary = (i % 4 != 3).then(|| format!("{} 000 SEK", 45 + (i % 6) * 5));
            let deadline = (i % 5 != 4).then(|| format!("2026-11-{:02}", 1 + (i % 28)));
            let url = format!("https://jobs.example.test/{}/{}", i, t.to_lowercase().replace(' ', "-"));
            let email = (i % 3 == 0).then(|| format!("jobs{i}@example.test"));
            let mut text = match i % 3 {
                0 => format!("Title: {t}\nCompany: {f}\nLocation: {loc}\n"),
                1 => format!("{f} is hiring a {t}. Based in {loc}.\n"),
                _ => format!("Role: {t} at {f}\nLocation: {loc}\n"),
            };
            if let Some(s) = &salary {
                text.push_str(&format!("Salary {s} per month.\n"));
            }
            match &deadline {
                Some(d) => text.push_str(&format!("Apply by {d} at {url}\n")),
                None => text.push_str(&format!("Apply at {url}\n")),
            }
            if let Some(e) = &email {
                text.push_str(&format!("Contact {e}.\n"));
            }
            let mut gold = BTreeMap::new();
            gold.insert("title".into(), json!(t));
            gold.insert("company".into(), json!(f));
            gold.insert("location".into(), json!(loc));
            gold.insert("apply_url".into(), json!(url));
            if let Some(r) = gold_remote(loc) {
                gold.insert("remote".into(), json!(r));
            }
            for (k, v) in [("salary", salary), ("deadline", deadline), ("email", email)] {
                if let Some(v) = v {
                    gold.insert(k.into(), json!(v));
                }
            }
            Posting { id: format!("syn-{i:02}"), synthetic: true, text, gold, gold_eligibility: elig.into() }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractRow {
    pub provider: String,
    pub role: String,
    pub status: String,
    pub field_f1: Option<f64>,
    pub empty_when_absent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecideRow {
    pub provider: String,
    pub role: String,
    pub status: String,
    /// Extractor that fed the location into this decision.
    pub after: Option<String>,
    pub accuracy: Option<f64>,
    pub ece: Option<f64>,
    pub p50_latency_ms: Option<f64>,
    pub cost_micro_usd_per_50: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scoreboard {
    pub postings: usize,
    pub synthetic: bool,
    pub task: String,
    pub note: String,
    pub extract: Vec<ExtractRow>,
    pub decide: Vec<DecideRow>,
}

fn r4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

pub fn f1(tp: usize, fp: usize, fn_: usize) -> f64 {
    let denom = 2 * tp + fp + fn_;
    if denom == 0 {
        0.0
    } else {
        2.0 * tp as f64 / denom as f64
    }
}

/// Expected calibration error, 10 equal-width confidence bins.
pub fn ece(pairs: &[(f64, bool)]) -> f64 {
    if pairs.is_empty() {
        return 0.0;
    }
    let mut bins = [(0usize, 0.0f64, 0usize); 10];
    for (c, ok) in pairs {
        let b = ((c * 10.0).floor() as usize).min(9);
        bins[b].0 += 1;
        bins[b].1 += c;
        bins[b].2 += usize::from(*ok);
    }
    let n = pairs.len() as f64;
    bins.iter()
        .filter(|b| b.0 > 0)
        .map(|(k, cs, ok)| (*k as f64 / n) * (cs / *k as f64 - *ok as f64 / *k as f64).abs())
        .sum()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.is_empty() {
        0.0
    } else if v.len() % 2 == 1 {
        v[m]
    } else {
        (v[m - 1] + v[m]) / 2.0
    }
}

type Extraction = Vec<BTreeMap<String, Value>>;

fn run_extract(p: &dyn S1Provider, ps: &[Posting]) -> (ExtractRow, Extraction) {
    let (mut tp, mut fp, mut fn_, mut absent, mut empty) = (0, 0, 0, 0, 0);
    let mut all = vec![];
    for post in ps {
        let out = p.extract(&post.text, &SCHEMA).unwrap_or_default();
        let mut got = BTreeMap::new();
        for x in out {
            let gold = post.gold.get(&x.name);
            match (&x.value, gold) {
                (Some(v), Some(g)) if v == g => tp += 1,
                (Some(_), Some(_)) => {
                    fp += 1;
                    fn_ += 1;
                }
                (Some(_), None) => fp += 1,
                (None, Some(_)) => fn_ += 1,
                (None, None) => {}
            }
            if gold.is_none() {
                absent += 1;
                empty += usize::from(x.value.is_none());
            }
            if let Some(v) = x.value {
                got.insert(x.name, v);
            }
        }
        all.push(got);
    }
    let row = ExtractRow {
        provider: p.model().into(),
        role: "extract".into(),
        status: "ok".into(),
        field_f1: Some(r4(f1(tp, fp, fn_))),
        empty_when_absent: Some(r4(if absent == 0 { 1.0 } else { empty as f64 / absent as f64 })),
    };
    (row, all)
}

fn run_decide(p: &dyn S1Provider, after: &str, ps: &[Posting], ex: &Extraction) -> DecideRow {
    let task = S1Task::new("eligibility_free_text", &["yes", "no", "unknown"]);
    let (mut pairs, mut lat, mut cost) = (vec![], vec![], 0.0);
    for (post, got) in ps.iter().zip(ex) {
        let state = json!({"location": got.get("location").cloned().unwrap_or(Value::Null)});
        let Ok(d) = p.decide(&task, &state) else { continue };
        let ok = d.label.as_deref() == Some(post.gold_eligibility.as_str());
        pairs.push((d.confidence, ok));
        lat.push(d.latency_ms);
        cost += d.cost_micro_usd;
    }
    let acc = pairs.iter().filter(|(_, ok)| *ok).count() as f64 / ps.len() as f64;
    DecideRow {
        provider: p.model().into(),
        role: "decide".into(),
        status: "ok".into(),
        after: Some(after.into()),
        accuracy: Some(r4(acc)),
        ece: Some(r4(ece(&pairs))),
        p50_latency_ms: Some(r4(median(lat))),
        cost_micro_usd_per_50: Some(r4(cost)),
    }
}

fn pending(provider: &str, role: &str, status: &str) -> DecideRow {
    DecideRow {
        provider: provider.into(),
        role: role.into(),
        status: status.into(),
        after: None,
        accuracy: None,
        ece: None,
        p50_latency_ms: None,
        cost_micro_usd_per_50: None,
    }
}

pub fn scoreboard(ps: &[Posting]) -> Scoreboard {
    let local = get("local").expect("local provider");
    let mock = get("mock-clef").expect("mock provider");
    let (ex_local, got_local) = run_extract(local.as_ref(), ps);
    let (ex_mock, got_mock) = run_extract(mock.as_ref(), ps);
    let clairic = ExtractRow {
        provider: "clairic".into(),
        role: "extract".into(),
        status: "pending-decision".into(),
        field_f1: None,
        empty_when_absent: None,
    };
    Scoreboard {
        postings: ps.len(),
        synthetic: true,
        task: "eligibility_free_text (yes/no/unknown) from the extracted location".into(),
        note: "mock:clef@0 is an offline keyword stand-in; its numbers describe the mock, not Clef. Latency is the provider's declared ms; cost uses Jev's $0.042 per million input tokens.".into(),
        extract: vec![ex_local, ex_mock.clone(), clairic],
        decide: vec![
            run_decide(local.as_ref(), &ex_mock.provider, ps, &got_mock),
            run_decide(mock.as_ref(), &ex_mock.provider, ps, &got_mock),
            run_decide(mock.as_ref(), "local:fallback@1", ps, &got_local),
            pending("clef", "decide", "pending-decision"),
            pending("jev", "decide", "pending-key"),
        ],
    }
}

fn worse(name: &str, base: Option<f64>, now: Option<f64>, higher_better: bool, errs: &mut Vec<String>) {
    if let (Some(b), Some(n)) = (base, now) {
        let bad = if higher_better { n < b - 1e-9 } else { n > b + 1e-9 };
        if bad {
            errs.push(format!("{name}: {b} -> {n}"));
        }
    } else if base.is_some() && now.is_none() {
        errs.push(format!("{name}: metric disappeared"));
    }
}

/// No metric may get worse than the committed scoreboard.
pub fn check(base: &Scoreboard, now: &Scoreboard) -> Result<(), String> {
    let mut errs = vec![];
    for b in &base.extract {
        let Some(n) = now.extract.iter().find(|n| n.provider == b.provider) else {
            errs.push(format!("extract row {} missing", b.provider));
            continue;
        };
        worse(&format!("{} field_f1", b.provider), b.field_f1, n.field_f1, true, &mut errs);
        worse(&format!("{} empty_when_absent", b.provider), b.empty_when_absent, n.empty_when_absent, true, &mut errs);
    }
    for b in &base.decide {
        let Some(n) = now.decide.iter().find(|n| n.provider == b.provider && n.after == b.after) else {
            errs.push(format!("decide row {} missing", b.provider));
            continue;
        };
        let id = format!("{} after {}", b.provider, b.after.as_deref().unwrap_or("-"));
        worse(&format!("{id} accuracy"), b.accuracy, n.accuracy, true, &mut errs);
        worse(&format!("{id} ece"), b.ece, n.ece, false, &mut errs);
        worse(&format!("{id} p50_latency_ms"), b.p50_latency_ms, n.p50_latency_ms, false, &mut errs);
        worse(
            &format!("{id} cost_micro_usd_per_50"),
            b.cost_micro_usd_per_50,
            n.cost_micro_usd_per_50,
            false,
            &mut errs,
        );
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("\n"))
    }
}
