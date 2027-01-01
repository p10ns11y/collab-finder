//! Today (session 4): filters, rule-based ranking with reasons, and the SE40/EU20/US40 quota on the shortlist.
//! Ported from the job index rules (title family, agentic, SI/LLM, physical product, quality bar, useful product,
//! seniority, freshness, region, work rights). A field we can't read shows as pending and never excludes silently.
use crate::matching::{match_posting, Fact, Match, Profile};
use crate::posting::Parsed;
use crate::store::{e, now, Store};
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

fn rx(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).expect("valid regex"))
}

pub fn region(location: &str) -> &'static str {
    static SE: OnceLock<Regex> = OnceLock::new();
    static UK: OnceLock<Regex> = OnceLock::new();
    static EU: OnceLock<Regex> = OnceLock::new();
    static US: OnceLock<Regex> = OnceLock::new();
    static ANY: OnceLock<Regex> = OnceLock::new();
    let l = location;
    if rx(&SE, r"(?i)\b(sweden|sverige|stockholm|göteborg|gothenburg|malmö|malmo|uppsala|linköping|lund|umeå|västerås|örebro|solna|kista)\b").is_match(l) {
        "SE"
    } else if rx(&EU, r"(?i)\b(germany|berlin|munich|hamburg|france|paris|netherlands|amsterdam|spain|madrid|barcelona|portugal|lisbon|italy|milan|ireland|dublin|denmark|copenhagen|finland|helsinki|norway|oslo|poland|warsaw|austria|vienna|switzerland|zurich|zürich|belgium|brussels|estonia|tallinn|czech|prague|europe|emea|eu)\b").is_match(l) {
        "EU"
    } else if rx(&UK, r"(?i)\b(united kingdom|uk|london|england|manchester|edinburgh|scotland)\b").is_match(l) {
        "UK"
    } else if rx(&US, r"(?i)\b(united states|usa|us|san francisco|sf|bay area|new york|nyc|seattle|austin|boston|los angeles|chicago|denver|palo alto|mountain view|menlo park|california|texas)\b").is_match(l) {
        "US"
    } else if rx(&ANY, r"(?i)\b(anywhere|worldwide|global|fully remote)\b|^\s*remote\s*$").is_match(l) {
        "remote-anywhere"
    } else {
        "other"
    }
}

/// Target role family from the title, or None when the title is outside target engineering roles.
pub fn family(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    let has = |p: &str| p.split('|').any(|x| t.contains(x));
    // People-management and executive titles are not target roles, even when they say "engineer(ing)". Only the
    // role part counts: "Software Engineer, Ads Manager" names a product after the comma and stays a target.
    static MGMT: OnceLock<Regex> = OnceLock::new();
    let role_part = t
        .split([',', '(', '|'])
        .next()
        .unwrap_or("")
        .split(" - ")
        .next()
        .unwrap_or("")
        .split(" – ")
        .next()
        .unwrap_or("");
    if rx(&MGMT, r"(?i)\b(manager|director|head of|vp|vice president|chief|cto)\b").is_match(role_part) {
        return None;
    }
    if has("full stack|full-stack|fullstack|product engineer|frontend|front-end|front end|ui engineer|web engineer|design engineer") {
        Some("product")
    } else if has("ai implementation specialist|ai solutions engineer|agentic consumer")
        || (has("forward deployed|agent|applied ai|applied si|llm") && has("engineer|developer"))
    {
        Some("agentic")
    } else if has("software engineer|developer|utvecklare|member of technical staff|founding engineer|platform engineer|backend engineer|back-end engineer|infrastructure engineer") {
        Some("general")
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filters {
    #[serde(default = "yes")]
    pub target_only: bool,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub seniority: Vec<String>,
    /// Drop postings that say no sponsorship for a region outside SE/EU.
    #[serde(default = "yes")]
    pub hide_visa_no: bool,
    pub salary_floor_sek: Option<f64>,
    pub max_age_days: Option<i64>,
    #[serde(default)]
    pub text: String,
}

fn yes() -> bool {
    true
}

impl Default for Filters {
    fn default() -> Self {
        Filters {
            target_only: true,
            regions: vec![],
            seniority: vec![],
            hide_visa_no: true,
            salary_floor_sek: None,
            max_age_days: Some(30),
            text: String::new(),
        }
    }
}

pub const QUOTA: [(&str, f64); 3] = [("SE", 0.4), ("EU", 0.2), ("US", 0.4)];

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub id: i64,
    pub url: String,
    pub company: String,
    pub title: String,
    pub location: String,
    pub region: &'static str,
    pub age_days: Option<i64>,
    pub score: i64,
    pub reasons: Vec<String>,
    pub pending: Vec<String>,
    pub seniority: String,
    pub visa: String,
    pub salary: Value,
    #[serde(rename = "match")]
    pub matched: Match,
    #[serde(skip)]
    pub pairing: bool,
    #[serde(skip)]
    pub fde_demoted: bool,
}

pub struct Input<'a> {
    pub id: i64,
    pub url: &'a str,
    pub company: &'a str,
    pub title: &'a str,
    pub location: &'a str,
    pub description: &'a str,
    pub parsed: &'a Parsed,
    pub age_days: Option<i64>,
}

/// A region code in plain words, for the reasons.
fn place(reg: &str) -> &'static str {
    match reg {
        "SE" => "Sweden",
        "EU" => "Europe",
        "US" => "the United States",
        "UK" => "the United Kingdom",
        "remote-anywhere" => "no fixed place (remote, anywhere)",
        _ => "a place outside your regions",
    }
}

/// The words every skill reason holds, so `refresh_matches` can find and replace that one line.
const SKILL_REASON: &str = "of what the job asks is in your confirmed facts";
/// Score one posting with reasons. `None` when a filter excludes it.
pub fn score(i: &Input, p: &Profile, f: &Filters) -> Option<Row> {
    static AGENT: OnceLock<Regex> = OnceLock::new();
    static SI: OnceLock<Regex> = OnceLock::new();
    static PHYS: OnceLock<Regex> = OnceLock::new();
    static QUAL: OnceLock<Regex> = OnceLock::new();
    static USE: OnceLock<Regex> = OnceLock::new();
    let agent = rx(&AGENT, r"(?i)\bagent(s|ic)?\b");
    let d = i.description;
    let reg = region(i.location);
    let fam = family(i.title);
    let sen = i.parsed.seniority;
    let mut pending = vec![];
    // ---- filters
    if f.target_only && fam.is_none() {
        return None;
    }
    if !f.regions.is_empty() && !f.regions.iter().any(|r| r == reg) {
        // A location we can't place is unknown, not a mismatch: keep it and say so.
        if reg != "other" {
            return None;
        }
        pending.push(format!("region unknown ({})", i.location));
    }
    if !f.seniority.is_empty() && sen != "unknown" && !f.seniority.iter().any(|s| s == sen) {
        return None;
    }
    if sen == "unknown" && !f.seniority.is_empty() {
        pending.push("seniority unknown".to_string());
    }
    let eu = matches!(reg, "SE" | "EU");
    if f.hide_visa_no && !eu && i.parsed.visa == "no" {
        return None;
    }
    if let Some(floor) = f.salary_floor_sek {
        match &i.parsed.salary {
            Some(s) if s.sek_year_max < floor => return None,
            Some(_) => {}
            None => pending.push("salary not stated".into()),
        }
    }
    let fde = is_fde_title(i.title);
    match (f.max_age_days, i.age_days) {
        (Some(m), Some(a)) if a > m && !fde => return None,
        (Some(_), None) => pending.push("posted date unknown".into()),
        _ => {}
    }
    if !f.text.is_empty() {
        let hay = format!("{} {} {}", i.company, i.title, i.location).to_lowercase();
        if !f.text.to_lowercase().split_whitespace().all(|w| hay.contains(w)) {
            return None;
        }
    }
    // ---- score
    let mut s = 0i64;
    let mut why = vec![];
    let mut add = |n: i64, r: String| {
        s += n;
        why.push(format!("{}{n} {r}", if n >= 0 { "+" } else { "" }));
    };
    match fam {
        Some("product") => add(25, "the title is full-stack, product or frontend".into()),
        Some(_) => add(15, "the title is an engineering role you look for".into()),
        None => add(-40, "the title is outside the roles you look for".into()),
    }
    if agent.is_match(i.title) {
        add(10, "agents are in the title".into());
    } else if agent.is_match(d) {
        add(5, "the job text mentions work with agents".into());
    } else if rx(&SI, r"(?i)\bllm|\bai\b|machine learning|genai|generative").is_match(d) {
        add(6, "the job text mentions SI or language-model work".into());
    }
    if rx(&PHYS, r"(?i)robot|autonomous vehicle|self.driving|drone|uav|satellite|aerospace|spacecraft|rocket|lidar|humanoid|electric vehicle|ev charging|battery cell|hardware product|consumer (device|hardware)|wearable").is_match(&format!("{} {d}", i.title)) {
        add(8, "a physical product (devices, robots, vehicles, energy)".into());
    }
    if rx(&QUAL, r"(?i)craft|quality bar|high quality|polish|reliab|correctness|well.tested|testing culture|type.?safe|attention to detail").is_match(d) {
        add(4, "the job text asks for quality and craft".into());
    }
    if rx(&USE, r"(?i)customers|users love|millions of (users|people)|used by").is_match(d) {
        add(2, "a product with real users".into());
    }
    match sen {
        "senior" | "staff" | "principal" | "lead" => add(12, format!("{sen} level")),
        "mid" => add(2, "mid level".into()),
        _ => {}
    }
    match i.age_days {
        Some(a) if a <= 7 => add(15, format!("posted in the last week ({a} days ago)")),
        Some(a) if a <= 14 => add(10, format!("posted in the last two weeks ({a} days ago)")),
        Some(a) if a <= 30 => add(5, format!("posted in the last month ({a} days ago)")),
        Some(a) if a > 90 => add(-8, format!("posted over three months ago ({a} days ago)")),
        _ => {}
    }
    let rb = match reg {
        "SE" => 10,
        "EU" | "remote-anywhere" => 5,
        "US" => 3,
        "UK" => 2,
        _ => -10,
    };
    add(rb, format!("based in {}", place(reg)));
    if eu {
        add(6, "you may work there (EU/EEA)".into());
    } else if i.parsed.visa == "no" {
        add(-30, "the job text says no visa sponsorship".into());
    } else {
        pending.push(format!("work rights: {reg} role, visa {}", i.parsed.visa));
    }
    let m = match_posting(i.parsed, p);
    let sm = (m.skill_match * 20.0).round() as i64;
    add(sm, format!("{:.0}% {SKILL_REASON}", m.skill_match * 100.0));
    Some(Row {
        id: i.id,
        url: i.url.into(),
        company: i.company.into(),
        title: i.title.into(),
        location: i.location.into(),
        region: reg,
        age_days: i.age_days,
        score: s.clamp(0, 100),
        reasons: why,
        pending,
        seniority: sen.into(),
        visa: i.parsed.visa.into(),
        salary: serde_json::to_value(&i.parsed.salary).unwrap_or(Value::Null),
        matched: m,
        pairing: profile_pairing(p) && has_skill_pairing(&format!("{} {}", i.title, i.description)),
        fde_demoted: fde && i.age_days.is_none_or(|a| a > 7),
    })
}

fn is_fde_title(title: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"(?i)forward[\s-]?deployed|\bfde\b").is_match(title)
}

fn has_skill_pairing(text: &str) -> bool {
    static PY: OnceLock<Regex> = OnceLock::new();
    static LLM: OnceLock<Regex> = OnceLock::new();
    static SQL: OnceLock<Regex> = OnceLock::new();
    static TS: OnceLock<Regex> = OnceLock::new();
    rx(&PY, r"(?i)\bpython\b").is_match(text)
        && rx(&LLM, r"(?i)\bllms?\b").is_match(text)
        && rx(&SQL, r"(?i)\bsql\b|\bpostgres(?:ql)?\b").is_match(text)
        && rx(&TS, r"(?i)\btypescript\b|\bts\b").is_match(text)
}

fn profile_pairing(p: &Profile) -> bool {
    let text = p.facts.iter().map(|f| f.skill.as_str()).collect::<Vec<_>>().join(" ");
    has_skill_pairing(&text)
}

/// The shortlist: SE 40 / EU 20 / US 40 of `n` slots; a region that runs short gives its slots to the next best.
/// Postings outside those regions only fill leftover slots. Never pads with weak postings: only rows given.
pub fn quota(mut rows: Vec<Row>, n: usize) -> Vec<Row> {
    rows.sort_by(|a, b| {
        a.fde_demoted
            .cmp(&b.fde_demoted)
            .then(b.score.cmp(&a.score))
            .then(b.pairing.cmp(&a.pairing))
            .then(a.id.cmp(&b.id))
    });
    let mut picked: BTreeSet<i64> = BTreeSet::new();
    for (r, share) in QUOTA {
        let slots = (n as f64 * share).round() as usize;
        for row in rows.iter().filter(|x| x.region == r).take(slots) {
            picked.insert(row.id);
        }
    }
    for row in &rows {
        if picked.len() >= n {
            break;
        }
        picked.insert(row.id);
    }
    rows.into_iter().filter(|r| picked.contains(&r.id)).collect()
}

/// id, url, company, title, location, description, posted_at
type PostingRow = (i64, String, String, String, String, String, Option<String>);

fn months(start: &str, end: Option<&str>, today: &str) -> BTreeSet<i64> {
    let m = |s: &str| -> Option<i64> {
        let (y, mo) = s.split_once('-').unwrap_or((s, "1"));
        Some(y.parse::<i64>().ok()? * 12 + mo.parse::<i64>().ok()? - 1)
    };
    let (Some(a), Some(b)) = (m(start), m(end.filter(|x| !x.is_empty()).unwrap_or(today))) else {
        return BTreeSet::new();
    };
    (a..=b).collect()
}

impl Store {
    /// Skill facts (verified or not) with claim ids, and months of verified role time (overlaps counted once).
    pub fn profile_facts(&self) -> Result<Profile, String> {
        let mut st = self
            .conn
            .prepare("SELECT id, kind, predicate, value, status, tier FROM claim WHERE status IN ('verified','check') AND (kind='skill' OR (kind='project' AND (predicate='language' OR predicate LIKE 'uses:%')))")
            .map_err(e)?;
        let facts = st
            .query_map([], |r| {
                Ok(Fact {
                    claim: r.get(0)?,
                    skill: r.get(3)?,
                    status: r.get(4)?,
                    tier: r.get::<_, Option<String>>(5)?.unwrap_or_else(|| "declared".into()),
                })
            })
            .map_err(e)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(e)?;
        let today = &now()[..7];
        let mut all = BTreeSet::new();
        for r in self.export_verified()?["roles"].as_array().into_iter().flatten() {
            if let Some(s) = r["start"].as_str() {
                all.extend(months(s, r["end"].as_str(), today));
            }
        }
        Ok(Profile { facts, months: all.len() as u32 })
    }

    /// Every claim that names one skill (by value, any case) from any source: a project's language or `uses:`,
    /// or a profile/CV skill. The copies of one skill, in a stable order.
    pub fn skill_claims(&self, skill: &str, status: &str) -> Result<Vec<String>, String> {
        let mut st = self
            .conn
            .prepare("SELECT id FROM claim WHERE status=?2 AND lower(trim(value))=lower(trim(?1)) AND (kind='skill' OR (kind='project' AND (predicate='language' OR predicate LIKE 'uses:%'))) ORDER BY id")
            .map_err(e)?;
        let ids = st
            .query_map([skill, status], |r| r.get::<_, String>(0))
            .map_err(e)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(e)?;
        Ok(ids)
    }

    /// The claims of one subject (a role: its company, title and dates), in a stable order.
    pub fn subject_claims(&self, subject: &str, status: &str) -> Result<Vec<String>, String> {
        let mut st = self.conn.prepare("SELECT id FROM claim WHERE subject=?1 AND status=?2 ORDER BY id").map_err(e)?;
        let ids = st
            .query_map([subject, status], |r| r.get::<_, String>(0))
            .map_err(e)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(e)?;
        Ok(ids)
    }

    pub fn set_posted(&mut self, id: i64, date: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE posting SET posted_at=?2 WHERE id=?1 AND (posted_at IS NULL OR posted_at<>?2)",
                params![id, date],
            )
            .map_err(e)?;
        Ok(())
    }

    /// Build Today: filter, score, quota, and persist the list exactly as shown (a restart never re-ranks).
    pub fn build_today(&mut self, f: &Filters, n: usize, today: &str) -> Result<Value, String> {
        let p = self.profile_facts()?;
        let mut st = self
            .conn
            .prepare("SELECT id, url, company, title, location, description, posted_at FROM posting WHERE status='open' ORDER BY id")
            .map_err(e)?;
        let raw: Vec<PostingRow> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        drop(st);
        let day = |s: &str| s.get(..10).or(Some(s)).and_then(|x| chrono::NaiveDate::parse_from_str(x, "%Y-%m-%d").ok());
        let t = day(today).ok_or("today must be YYYY-MM-DD")?;
        let mut rows = vec![];
        let mut seen = 0;
        for (id, url, company, title, location, desc, posted) in &raw {
            // Re-parse from the stored text: deterministic, and always the current rules.
            let parsed: Parsed = crate::posting::parse(title, desc);
            seen += 1;
            let age = posted.as_deref().and_then(day).map(|d| (t - d).num_days());
            let text = crate::posting::html_to_text(desc);
            let i =
                Input { id: *id, url, company, title, location, description: &text, parsed: &parsed, age_days: age };
            if let Some(r) = score(&i, &p, f) {
                rows.push(r);
            }
        }
        let passed = rows.len();
        let list = quota(rows, n);
        let mut by_region: BTreeMap<&str, usize> = BTreeMap::new();
        for r in &list {
            *by_region.entry(r.region).or_default() += 1;
        }
        let out = json!({"as_of": today, "filters": f, "considered": seen, "passed_filters": passed, "shown": list.len(), "by_region": by_region, "rows": list});
        self.conn
            .execute(
                "INSERT INTO today_run(as_of, filters, list, created_at) VALUES(?1,?2,?3,?4)",
                params![today, serde_json::to_string(f).map_err(e)?, out.to_string(), now()],
            )
            .map_err(e)?;
        Ok(out)
    }

    /// Explain one posting against the verified profile: every requirement, its covering claim, and what's missing.
    pub fn match_one(&self, id: i64) -> Result<Value, String> {
        use rusqlite::OptionalExtension;
        let row: Option<(String, String, String)> = self
            .conn
            .query_row("SELECT company, title, description FROM posting WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .map_err(e)?;
        let (company, title, desc) = row.ok_or(format!("no posting {id}"))?;
        let parsed = crate::posting::parse(&title, &desc);
        let m = crate::matching::match_posting(&parsed, &self.profile_facts()?);
        Ok(json!({"posting_id": id, "company": company, "title": title, "match": m}))
    }

    /// The rows of the last Today list, in the order they were ranked, with each match re-explained against the
    /// profile as it is now: a claim you just confirmed (or reopened, or undid) shows on the card at once, and its
    /// skill points move the score. Order never changes here; `R` re-ranks.
    pub fn live_today_rows(&self) -> Result<Vec<Value>, String> {
        use rusqlite::OptionalExtension;
        let Some(t) = self.last_today()? else { return Ok(vec![]) };
        let p = self.profile_facts()?;
        let mut out = vec![];
        for r in t["rows"].as_array().into_iter().flatten() {
            let mut r = r.clone();
            let row: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT title, description FROM posting WHERE id=?1",
                    [r["id"].as_i64().unwrap_or(-1)],
                    |x| Ok((x.get(0)?, x.get(1)?)),
                )
                .optional()
                .map_err(e)?;
            if let Some((title, desc)) = row {
                let m = match_posting(&crate::posting::parse(&title, &desc), &p);
                let old = (r["match"]["skill_match"].as_f64().unwrap_or(0.0) * 20.0).round() as i64;
                let new = (m.skill_match * 20.0).round() as i64;
                if let Some(sc) = r["score"].as_i64() {
                    r["score"] = json!((sc - old + new).clamp(0, 100));
                }
                if let Some(rs) = r["reasons"].as_array_mut() {
                    for x in rs.iter_mut() {
                        if x.as_str().is_some_and(|s| s.contains(SKILL_REASON)) {
                            *x = json!(format!("+{new} {:.0}% {SKILL_REASON}", m.skill_match * 100.0));
                        }
                    }
                }
                r["match"] = serde_json::to_value(&m).map_err(e)?;
            }
            out.push(r);
        }
        Ok(out)
    }

    /// The last Today list exactly as it was shown.
    pub fn last_today(&self) -> Result<Option<Value>, String> {
        use rusqlite::OptionalExtension;
        let s: Option<String> = self
            .conn
            .query_row("SELECT list FROM today_run ORDER BY id DESC LIMIT 1", [], |r| r.get(0))
            .optional()
            .map_err(e)?;
        s.map(|x| serde_json::from_str(&x).map_err(e)).transpose()
    }
}
