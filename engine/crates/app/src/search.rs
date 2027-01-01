//! Live search index (moved from surfaces/lab/src/live/search.ts into the core, session 5).
//! One index from the kanithanj pipeline (ingest + select) and the job index file, deduped by canonical URL,
//! with posting checks, past applications and packs marked. Pure and deterministic: every filter and the
//! ranking are rules. Fit is the pipeline's score, shown as received. Nothing here submits anything.
use crate::postings::canon_url;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Posting {
    pub url: String,
    pub key: String,
    pub firm: String,
    pub title: String,
    pub location: String,
    pub region: Option<String>,
    pub workplace: String,
    pub posted: Option<String>,
    pub fit: Option<f64>,
    pub fit_by: Option<String>,
    pub gates: Option<bool>,
    pub role: String,
    pub seniority: String,
    pub sources: Vec<String>,
    pub status: String,
    pub past: Option<String>,
    pub pack: Option<String>,
}

fn re(cell: &'static OnceLock<Regex>, src: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(src).unwrap())
}
macro_rules! rx {
    ($src:expr) => {{
        static C: OnceLock<Regex> = OnceLock::new();
        re(&C, $src)
    }};
}

pub fn region_of(location: &str, given: Option<&str>) -> Option<String> {
    if let Some(g @ ("SE" | "EU" | "US")) = given {
        return Some(g.into());
    }
    if rx!(r"(?i)sweden|stockholm|gothenburg|göteborg|malm[öo]|uppsala|\bSE\b").is_match(location) {
        return Some("SE".into());
    }
    if rx!(r"(?i)europe|\bEU\b|emea|germany|berlin|munich|france|paris|netherlands|amsterdam|spain|madrid|barcelona|ireland|dublin|poland|warsaw|portugal|lisbon|italy|milan|denmark|copenhagen|finland|helsinki|austria|vienna|belgium|brussels|czech|prague|estonia|tallinn|norway|oslo").is_match(location) {
        return Some("EU".into());
    }
    if rx!(r"(?i)united states|\bUSA?\b|new york|san francisco|seattle|boston|austin|chicago|los angeles|\bNYC?\b|\bSF\b|americas").is_match(location) {
        return Some("US".into());
    }
    let t = location.trim();
    (!t.is_empty() && !t.eq_ignore_ascii_case("remote")).then(|| "other".into())
}

pub fn workplace_of(location: &str, remote: &Value) -> String {
    if let Some(r @ ("remote" | "hybrid" | "onsite")) = remote.as_str() {
        return r.into();
    }
    if rx!(r"(?i)hybrid").is_match(location) {
        return "hybrid".into();
    }
    if remote == &Value::Bool(true) || rx!(r"(?i)remote").is_match(location) {
        return "remote".into();
    }
    "onsite".into()
}

pub fn role_of(title: &str) -> &'static str {
    let rules: [(&Regex, &str); 6] = [
        (rx!(r"(?i)forward.?deployed|\bFDE\b|solutions? engineer"), "fde"),
        (rx!(r"(?i)full.?stack"), "fullstack"),
        (rx!(r"(?i)front.?end|\bUI\b|design engineer"), "frontend"),
        (rx!(r"(?i)platform|infra|\bSRE\b|devops|reliability|sdk|developer tools"), "platform"),
        (rx!(r"(?i)back.?end"), "backend"),
        (rx!(r"(?i)applied|agent|machine learning|\bML\b|research engineer"), "applied"),
    ];
    rules.iter().find(|(r, _)| r.is_match(title)).map_or("other", |(_, v)| v)
}

pub fn seniority_of(title: &str) -> &'static str {
    if rx!(r"(?i)staff|principal|distinguished").is_match(title) {
        "staff"
    } else if rx!(r"(?i)\blead\b|head of|manager|director").is_match(title) {
        "lead"
    } else if rx!(r"(?i)senior|\bsr\.?(\b|$)").is_match(title) {
        "senior"
    } else if rx!(r"(?i)junior|\bjr\.?(\b|$)|intern|graduate|new grad").is_match(title) {
        "junior"
    } else {
        "mid"
    }
}

/// YYYY-MM-DD of any ISO-ish date, else None.
pub fn day_of(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    rx!(r"^\d{4}-\d{2}-\d{2}").is_match(s).then(|| s[..10].to_string())
}

pub fn age_days(posted: Option<&str>, today: &str) -> Option<i64> {
    let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    Some((d(today)? - d(posted?)?).num_days())
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

#[allow(clippy::too_many_arguments)]
fn make(
    url: &str,
    firm: &str,
    title: &str,
    location: &str,
    remote: &Value,
    posted: &Value,
    fit: Option<f64>,
    fit_by: &str,
    gates: &Value,
    region: Option<&str>,
    source: String,
    status: &Value,
    seniority: &Value,
) -> Posting {
    let st = status.as_str().filter(|s| matches!(*s, "open" | "closed")).unwrap_or("unknown");
    let sen = match seniority.as_str() {
        Some("principal") => "staff",
        Some(s @ ("staff" | "lead" | "senior" | "mid" | "junior")) => s,
        _ => seniority_of(title),
    };
    Posting {
        url: url.into(),
        key: canon_url(url),
        firm: firm.into(),
        title: title.into(),
        location: location.into(),
        region: region_of(location, region),
        workplace: workplace_of(location, remote),
        posted: day_of(posted),
        fit,
        fit_by: fit.map(|_| fit_by.to_string()),
        gates: gates.as_bool(),
        role: role_of(title).into(),
        seniority: sen.into(),
        sources: vec![source],
        status: st.into(),
        past: None,
        pack: None,
    }
}

/// kanithanj ingest postings.json + select traces.json, joined on posting_id. An ingested posting was open at pull time.
pub fn from_pipeline(postings: &[Value], traces: &[Value]) -> Vec<Posting> {
    let t: HashMap<String, &Value> = traces.iter().map(|x| (x["posting_id"].to_string(), x)).collect();
    postings
        .iter()
        .filter(|p| p["url"].is_string())
        .map(|p| {
            let x = t.get(&p["posting_id"].to_string()).copied().unwrap_or(&Value::Null);
            let status = if p["open"] == Value::Bool(false) { Value::from("closed") } else { Value::Null };
            make(
                text(p, "url"),
                text(p, "firm"),
                text(p, "title"),
                text(p, "location"),
                &p["remote"],
                &p["published_at"],
                x["score"].as_f64(),
                "pipeline",
                &x["gates_passed"],
                x["region"].as_str(),
                "pipeline".into(),
                &status,
                &Value::Null,
            )
        })
        .collect()
}

/// Job index lines (jobs.jsonl from the index worker). Field names are read tolerantly; a line with no URL is skipped.
pub fn from_index(lines: &str) -> Vec<Posting> {
    let mut out = vec![];
    for l in lines.lines() {
        let Ok(j) = serde_json::from_str::<Value>(l) else { continue };
        let url = [&j["url"], &j["apply_url"], &j["link"]].into_iter().find(|v| !v.is_null()).and_then(Value::as_str);
        let Some(url) = url.filter(|u| u.starts_with("http://") || u.starts_with("https://")) else { continue };
        let loc = match (&j["location"], &j["locations"]) {
            (Value::Null, Value::Array(a)) => a
                .iter()
                .map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string))
                .collect::<Vec<_>>()
                .join(", "),
            (Value::String(s), _) => s.clone(),
            _ => String::new(),
        };
        let first = |ks: &[&str]| ks.iter().map(|k| &j[*k]).find(|v| !v.is_null()).cloned().unwrap_or(Value::Null);
        let firm = first(&["company", "firm", "org"]);
        let remote = match first(&["remote", "is_remote"]) {
            Value::Null if j["workplace"] == "remote" => Value::Bool(true),
            v => v,
        };
        let fit = j["fit_score"].as_f64().map(|f| if f > 1.0 { f / 100.0 } else { f });
        let source = format!("index:{}", j["source"].as_str().unwrap_or("jobs"));
        let mut row = make(
            url,
            firm.as_str().unwrap_or(""),
            text(&j, "title"),
            &loc,
            &remote,
            &first(&["posted_at", "published_at", "posted_date", "date"]),
            fit,
            "index",
            &Value::Null,
            j["region"].as_str(),
            source,
            &j["status"],
            &j["seniority"],
        );
        // also_seen_in names other sources of the same posting; prior_application is the index's own history match.
        if let Some(a) = j["also_seen_in"].as_array() {
            row.sources.extend(a.iter().filter_map(Value::as_str).map(|x| format!("index:{x}")));
        }
        if let Some(p) = j["prior_application"].as_str().filter(|p| !p.is_empty()) {
            row.past = Some(if p.to_lowercase().contains("reject") { "rejected" } else { "applied" }.into());
        }
        out.push(row);
    }
    out
}

/// One row per canonical URL. Pipeline fit beats index fit beats none; sources merged; closed wins over open.
pub fn dedupe(rows: Vec<Posting>) -> Vec<Posting> {
    let mut order: Vec<String> = vec![];
    let mut m: HashMap<String, Posting> = HashMap::new();
    let w = |x: &Posting| match x.fit_by.as_deref() {
        Some("pipeline") => 2,
        Some("index") => 1,
        _ => 0,
    };
    for r in rows {
        let Some(a) = m.get(&r.key) else {
            order.push(r.key.clone());
            m.insert(r.key.clone(), r);
            continue;
        };
        let mut base = if w(&r) > w(a) { r.clone() } else { a.clone() };
        base.posted = base.posted.clone().or(a.posted.clone()).or(r.posted.clone());
        base.past = if a.past.as_deref() == Some("rejected") || r.past.as_deref() == Some("rejected") {
            Some("rejected".into())
        } else {
            a.past.clone().or(r.past.clone())
        };
        let mut sources = a.sources.clone();
        for s in &r.sources {
            if !sources.contains(s) {
                sources.push(s.clone());
            }
        }
        base.sources = sources;
        base.status = if a.status == "closed" || r.status == "closed" {
            "closed"
        } else if a.status == "open" || r.status == "open" {
            "open"
        } else {
            "unknown"
        }
        .into();
        m.insert(r.key.clone(), base);
    }
    order.into_iter().map(|k| m.remove(&k).unwrap()).collect()
}

/// posting_check.py results: status replaces ours; its posted date fills a missing one.
pub fn apply_checks(rows: Vec<Posting>, checks: &[Value]) -> Vec<Posting> {
    let c: HashMap<String, &Value> = checks.iter().map(|x| (canon_url(text(x, "url")), x)).collect();
    rows.into_iter()
        .map(|mut r| {
            if let Some(x) = c.get(&r.key) {
                r.status = text(x, "status").into();
                r.posted = r.posted.or_else(|| day_of(&x["posted_date"]));
            }
            r
        })
        .collect()
}

fn ft(f: &str, t: &str) -> String {
    let n = |s: &str| s.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    format!("{}|{}", n(f), n(t))
}

/// Marks from the imported history: by URL, else by firm + title. Rejected wins over applied.
pub fn mark_past(rows: Vec<Posting>, past: &[Value]) -> Vec<Posting> {
    let (mut by_url, mut by_ft) = (HashMap::<String, String>::new(), HashMap::<String, String>::new());
    let put = |m: &mut HashMap<String, String>, k: String, v: &str| {
        if m.get(&k).map(String::as_str) != Some("rejected") {
            m.insert(k, v.into());
        }
    };
    for p in past {
        if let Some(u) = p["url"].as_str() {
            put(&mut by_url, canon_url(u), text(p, "kind"));
        }
        put(&mut by_ft, ft(text(p, "firm"), text(p, "title")), text(p, "kind"));
    }
    rows.into_iter()
        .map(|mut r| {
            r.past = by_url.get(&r.key).or_else(|| by_ft.get(&ft(&r.firm, &r.title))).cloned().or(r.past);
            r
        })
        .collect()
}

pub fn mark_packs(rows: Vec<Posting>, packs: &[Value]) -> Vec<Posting> {
    let m: HashMap<String, String> =
        packs.iter().filter_map(|p| Some((canon_url(p["url"].as_str()?), text(p, "id").to_string()))).collect();
    rows.into_iter()
        .map(|mut r| {
            r.pack = m.get(&r.key).cloned();
            r
        })
        .collect()
}

/// Everything the index is built from. Paths are read by the core; lists are passed in.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Inputs {
    /// pipeline postings.json and traces.json (paths; missing files count as empty)
    pub pipeline_postings: Option<String>,
    pub pipeline_traces: Option<String>,
    /// job index jsonl (path)
    pub jobs: Option<String>,
    /// packs: [{id, url, firm, role}]
    pub packs: Vec<Value>,
    /// posting checks: [{url, status, posted_date}]
    pub checks: Vec<Value>,
    /// past applications: [{url, firm, title, kind}]
    pub past: Vec<Value>,
}

fn read_json(p: &Option<String>) -> Vec<Value> {
    p.as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn build_index(i: &Inputs) -> Vec<Posting> {
    let mut rows = from_pipeline(&read_json(&i.pipeline_postings), &read_json(&i.pipeline_traces));
    if let Some(s) = i.jobs.as_deref().and_then(|p| std::fs::read_to_string(p).ok()) {
        rows.extend(from_index(&s));
    }
    for p in i.packs.iter().filter(|p| p["url"].is_string()) {
        let line = serde_json::json!({"url": p["url"], "company": p["firm"], "title": p["role"], "source": "pack"});
        rows.extend(from_index(&line.to_string()));
    }
    mark_packs(mark_past(apply_checks(dedupe(rows), &i.checks), &i.past), &i.packs)
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Filters {
    pub q: String,
    pub region: Vec<String>,
    pub workplace: Vec<String>,
    pub role: Vec<String>,
    pub seniority: Vec<String>,
    pub max_age: Option<i64>,
    pub keep_undated: bool,
    pub min_fit: Option<f64>,
    pub show_past: bool,
}

pub fn filter(rows: &[Posting], f: &Filters, today: &str) -> Vec<Posting> {
    let q = f.q.trim().to_lowercase();
    let within = |l: &[String], v: &str| l.is_empty() || l.iter().any(|x| x == v);
    rows.iter()
        .filter(|r| {
            r.status != "closed"
                && (r.past.is_none() || f.show_past)
                && (q.is_empty() || format!("{} {} {}", r.firm, r.title, r.location).to_lowercase().contains(&q))
                && (f.region.is_empty() || r.region.as_deref().is_some_and(|g| within(&f.region, g)))
                && within(&f.workplace, &r.workplace)
                && within(&f.role, &r.role)
                && within(&f.seniority, &r.seniority)
                && f.max_age.is_none_or(|m| age_days(r.posted.as_deref(), today).map_or(f.keep_undated, |a| a <= m))
                && f.min_fit.is_none_or(|m| r.fit.is_some_and(|x| x >= m))
        })
        .cloned()
        .collect()
}

/// Text order close to the lab's localeCompare: case- and accent-insensitive first, then exact.
fn text_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let fold = |s: &str| -> String {
        s.chars()
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'à'..='å' => 'a',
                'è'..='ë' => 'e',
                'ì'..='ï' => 'i',
                'ò'..='ö' | 'ø' => 'o',
                'ù'..='ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                c => c,
            })
            .collect()
    };
    fold(a).cmp(&fold(b)).then_with(|| a.cmp(b))
}

/// Rule order: has a pack, fit high to low (unscored last), newer first (undated last), then firm, title, key.
pub fn rank(mut rows: Vec<Posting>) -> Vec<Posting> {
    rows.sort_by(|a, b| {
        b.pack
            .is_some()
            .cmp(&a.pack.is_some())
            .then(b.fit.unwrap_or(-1.0).total_cmp(&a.fit.unwrap_or(-1.0)))
            .then(b.posted.as_deref().unwrap_or("").cmp(a.posted.as_deref().unwrap_or("")))
            .then(text_cmp(&a.firm, &b.firm))
            .then(text_cmp(&a.title, &b.title))
            .then(a.key.cmp(&b.key))
    });
    rows
}

/// The /api/search answer: total index size, rows shown after filters and ranking (capped), counts by region.
pub fn search(i: &Inputs, f: &Filters, today: &str, limit: usize) -> Value {
    let index = build_index(i);
    let hits = rank(filter(&index, f, today));
    let mut by_region: BTreeMap<String, usize> = BTreeMap::new();
    for h in &hits {
        *by_region.entry(h.region.clone().unwrap_or_else(|| "none".into())).or_default() += 1;
    }
    serde_json::json!({"total": index.len(), "matched": hits.len(), "shown": hits.len().min(limit), "by_region": by_region,
        "rows": hits.into_iter().take(limit).collect::<Vec<_>>()})
}
