//! Score lane (det): hard gates, then weighted factors, then a meets-criteria %, with a per-factor trace.
//! Factor weights and thresholds come from weights.json; values flagged `estimate` come from hand estimates.
use super::ingest::parse_csv;
use super::text_fit::role_fit_from_parts;
use crate::sweep::{title_family, Posting};
use crate::time::parse_ts;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

pub struct City {
    pub name: String,
    pub region: String,
    pub matches: Vec<String>,
    pub total: Option<f64>,
}

pub struct Company {
    /// "estimated" (hand estimate) or "sourced" (checked against a cited source).
    pub provenance: String,
    pub si_native: String,
    pub flow: Option<f64>,
    pub spacex_path: String,
}

/// HQ origin of a company: ISO country, US-founded flag, source, confidence 0-1.
pub struct Origin {
    pub hq_country: String,
    pub us_founded: bool,
    pub source: String,
    pub confidence: f64,
}

pub struct Config {
    pub weights: Value,
    pub origins: BTreeMap<String, Origin>,
    /// (skill id, aliases, he has it): his public profile skills plus skill_vocab terms he does not list.
    pub skills: Vec<(String, Vec<String>, bool)>,
    pub cities: Vec<City>,
    pub companies: BTreeMap<String, Company>,
    pub profile_ids: BTreeSet<String>,
    pub families: Vec<(String, Regex)>,
    pub private: Value,
    pub company_basis: String,
    pub city_basis: String,
    /// General-layer facts {"postings": {posting_id or firm: facts}} (local file); Null = none given.
    pub general: Value,
}

const FACTORS: [&str; 7] = ["role_fit", "city", "flow", "si_wave", "spacex_path", "freshness", "us_origin"];
/// A factor below this confidence is an estimate that cannot by itself turn a met criterion set into a miss.
pub const LOW_CONFIDENCE: f64 = 0.5;
const FAMILY_ORDER: [&str; 5] = ["fullstack", "frontend", "product", "agentic", "general"];

impl Config {
    /// `private` = runtime local file (work rights, home city, history). Never committed except a synthetic fixture.
    pub fn load(
        weights: &Value,
        cities: &str,
        companies: &str,
        profile: &str,
        private: &Value,
    ) -> Result<Self, String> {
        let mut c = Config {
            weights: weights.clone(),
            origins: BTreeMap::new(),
            skills: vec![],
            cities: vec![],
            companies: BTreeMap::new(),
            profile_ids: BTreeSet::new(),
            families: vec![],
            private: private.clone(),
            company_basis: String::new(),
            city_basis: String::new(),
            general: Value::Null,
        };
        for r in parse_csv(cities)? {
            c.city_basis = r["basis"].clone();
            c.cities.push(City {
                name: r["city"].clone(),
                region: r["region"].clone(),
                matches: r["match"].split('|').map(str::to_string).collect(),
                total: r["weighted_total_0_100"].parse::<f64>().ok().map(|x| x / 100.0),
            });
        }
        for r in parse_csv(companies)? {
            c.company_basis = r["basis"].clone();
            let co = Company {
                provenance: r.get("provenance").cloned().unwrap_or_else(|| "estimated".into()),
                si_native: r["si_native"].clone(),
                flow: r["flow_est_0_5"].parse::<f64>().ok().map(|x| x / 5.0),
                spacex_path: r["spacex_path"].clone(),
            };
            c.companies.insert(r["co"].to_lowercase(), co);
        }
        for l in profile.lines().filter(|l| !l.trim().is_empty()) {
            let v: Value = serde_json::from_str(l).map_err(|e| format!("profile: {e}"))?;
            if v["visibility"] != "public" {
                return Err(format!("profile: non-public node {} must not be loaded from the repo", v["id"]));
            }
            let id = v["id"].as_str().unwrap_or_default().to_string();
            if v["type"] == "Skill" {
                let mut al: Vec<String> = v["aliases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str().map(str::to_lowercase))
                    .collect();
                al.push(v["label"].as_str().unwrap_or_default().to_lowercase());
                al.sort();
                al.dedup();
                c.skills.push((id.clone(), al, true));
            }
            c.profile_ids.insert(id);
        }
        for (id, al) in weights["skill_vocab"].as_object().into_iter().flatten() {
            let al = al.as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_lowercase)).collect();
            c.skills.push((id.clone(), al, false));
        }
        let fam = weights["title_families"].as_object().ok_or("weights: title_families missing")?;
        for name in FAMILY_ORDER {
            let pat = fam.get(name).and_then(Value::as_str).ok_or(format!("weights: family {name} missing"))?;
            c.families.push((name.into(), Regex::new(&format!("(?i){pat}")).map_err(|e| e.to_string())?));
        }
        for f in FACTORS {
            weights["factor_weights"][f].as_f64().ok_or(format!("weights: factor_weights.{f} missing"))?;
            weights["thresholds"][f].as_f64().ok_or(format!("weights: thresholds.{f} missing"))?;
        }
        Ok(c)
    }

    /// General expert-layer facts per posting (see general.rs).
    pub fn with_general(mut self, facts: &Value) -> Self {
        self.general = facts.clone();
        self
    }

    /// company_origin.csv: co,hq_country,us_founded,hq_source,hq_confidence.
    pub fn with_origins(mut self, csv: &str) -> Result<Self, String> {
        for r in parse_csv(csv)? {
            let confidence =
                r["hq_confidence"].parse::<f64>().map_err(|e| format!("company_origin {}: {e}", r["co"]))?;
            let o = Origin {
                hq_country: r["hq_country"].to_uppercase(),
                us_founded: r["us_founded"] == "yes",
                source: r["hq_source"].clone(),
                confidence,
            };
            self.origins.insert(r["co"].to_lowercase(), o);
        }
        Ok(self)
    }
}

/// us_origin value, basis, confidence: US HQ 1.0, US-founded with non-US HQ 0.6, other 0.0, unknown 0.3 (estimate).
fn us_origin(o: Option<&Origin>) -> (f64, String, f64, bool) {
    match o {
        Some(o) if o.hq_country == "US" => (1.0, format!("HQ US: {}", o.source), o.confidence, false),
        Some(o) if o.us_founded => (0.6, format!("US-founded, HQ {}: {}", o.hq_country, o.source), o.confidence, false),
        Some(o) => (0.0, format!("HQ {}: {}", o.hq_country, o.source), o.confidence, false),
        None => (0.3, "HQ unknown: no company_origin row (estimate)".into(), 0.3, true),
    }
}

/// Pairs (a above b) where b is US-HQ, a is not, and every other factor of b is >= a's: should be empty.
pub fn ordering_violations(traces: &[Value]) -> Vec<(String, String)> {
    let pass: Vec<&Value> = traces.iter().filter(|t| t["gates_passed"] == true).collect();
    let fv = |t: &Value, n: &str| {
        t["factors"].as_array().into_iter().flatten().find(|f| f["name"] == n).and_then(|f| f["value"].as_f64())
    };
    let mut out = vec![];
    for (i, a) in pass.iter().enumerate() {
        for b in &pass[i + 1..] {
            let (ua, ub) = (fv(a, "us_origin"), fv(b, "us_origin"));
            if ub != Some(1.0) || ua == Some(1.0) {
                continue;
            }
            let dominates = FACTORS
                .iter()
                .filter(|n| **n != "us_origin")
                .all(|n| fv(b, n).unwrap_or(0.0) >= fv(a, n).unwrap_or(0.0));
            if dominates {
                out.push((
                    a["posting_id"].as_str().unwrap_or("").into(),
                    b["posting_id"].as_str().unwrap_or("").into(),
                ));
            }
        }
    }
    out
}

/// (name, value, basis, estimate, provenance, confidence)
type FactorRow<'a> = (&'a str, Option<f64>, String, bool, String, f64);

pub struct Scorer {
    cfg: Config,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Live,
    /// Historical application: posting age and its own history row are not applicable.
    Eval,
}

pub const FDE_FRESH_DAYS: i64 = 7;

pub fn is_fde_title(title: &str) -> bool {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)forward[\s-]?deployed|\bfde\b").expect("static regex"));
    R.is_match(title)
}

pub fn has_skill_pairing(text: &str) -> bool {
    static PY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bpython\b").expect("static regex"));
    static LLM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bllms?\b").expect("static regex"));
    static SQL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bsql\b|\bpostgres(?:ql)?\b").expect("static regex"));
    static TS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\btypescript\b|\bts\b").expect("static regex"));
    PY.is_match(text) && LLM.is_match(text) && SQL.is_match(text) && TS.is_match(text)
}

fn posting_pairing_text(p: &Posting) -> String {
    format!("{} {}", p.title, p.description.as_deref().unwrap_or(""))
}

fn fde_demoted(p: &Posting, now: &str) -> bool {
    if !is_fde_title(&p.title) {
        return false;
    }
    let Some(published) = p.published_at.as_deref() else {
        return true;
    };
    match (parse_ts(now), parse_ts(published)) {
        (Ok(n), Ok(t)) => (n - t).num_days() > FDE_FRESH_DAYS,
        _ => true,
    }
}

/// CET time-window wording that means a remote role can be done from Stockholm.
/// `explicit_only` (description text) needs a window of at most 3 hours, "CET hours" or "CET overlap";
/// in the location a bare "CET" also counts. A wider window ("CET ±5h") never counts.
fn cet_window_ok(text: &str, explicit_only: bool) -> Option<bool> {
    #![deny(dead_code, unused)]
    static CET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bcet\b\s*(?:(±|\+/-|\+-|-\+/)\s*(\d+)\s*(?:h\b|hrs?\b|hours?\b))?").expect("static regex")
    });
    static PHRASE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bcet\s+(?:hours|overlap)\b").expect("static regex"));
    let mut seen = false;
    let mut ok = false;
    for c in CET.captures_iter(text) {
        seen = true;
        match c.get(2) {
            Some(n) => ok |= n.as_str().parse::<u32>().is_ok_and(|h| h <= 3),
            None => ok |= !explicit_only,
        }
    }
    if explicit_only && PHRASE.is_match(text) {
        seen = true;
        ok = true;
    }
    seen.then_some(ok)
}

impl Scorer {
    pub fn new(cfg: Config) -> Self {
        Scorer { cfg }
    }

    pub fn into_config(self) -> Config {
        self.cfg
    }

    /// Remote-from-Sweden state for a role whose work rights are not "yes" (needs a visa or permit).
    fn remote_from_se(&self, p: &Posting, rights: &str) -> super::general::RemoteSe {
        use super::general::RemoteSe;
        let tz = self.tz_offset(p);
        if rights == "yes" {
            return RemoteSe {
                needs_visa: false,
                status: "not_needed",
                basis: "work rights yes".into(),
                remote: None,
                tz_offset_h: tz,
            };
        }
        // Only an explicit remote scope counts: `remote_from_se` from the posting, pack or recruiter, or a remote
        // posting whose LOCATION field names the scope (e.g. "Remote - EMEA"). The job title never counts, and
        // "London, remote allowed" stays pending.
        let loc = format!(" {} ", p.location.as_deref().unwrap_or_default().to_lowercase());
        let scope = ["sweden", "emea", "europe", "eu"].iter().find(|k| has_word(&loc, k));
        // Location first; only when the location names no CET does the description count, and only with an explicit phrase.
        let cet = match cet_window_ok(p.location.as_deref().unwrap_or_default(), false) {
            Some(v) => Some(v),
            None => cet_window_ok(p.description.as_deref().unwrap_or_default(), true).filter(|v| *v),
        };
        let (remote, basis) = match (p.remote_from_se, p.remote, scope) {
            (Some(v), _, _) => (Some(v), "stated remote scope (posting, pack or recruiter)".to_string()),
            (None, Some(true), Some(k)) => (Some(true), format!("remote location scoped to {}", k.to_uppercase())),
            (None, Some(true), None) if cet == Some(true) => {
                (Some(true), "remote within a CET window of Stockholm".to_string())
            }
            (None, Some(false), _) => (Some(false), "posting is on-site".to_string()),
            _ => (None, "remote from Sweden not stated".to_string()),
        };
        let status = match remote {
            Some(true) => "remote_from_se_eligible",
            Some(false) => "visa_required",
            None => "pending_remote_eligibility",
        };
        RemoteSe { needs_visa: true, status, basis, remote, tz_offset_h: tz }
    }

    /// Hour offset of the listed office from Stockholm, from weights.json `general.visa_remote.tz_offset_h` (keyword map).
    fn tz_offset(&self, p: &Posting) -> Option<f64> {
        let loc = format!(" {} ", p.location.as_deref().unwrap_or_default().to_lowercase());
        self.cfg.weights["general"]["visa_remote"]["tz_offset_h"]
            .as_object()?
            .iter()
            .find(|(k, _)| has_word(&loc, k))
            .and_then(|(_, v)| v.as_f64())
    }

    /// Named city first, then a named country or area, then remote. Remote maps to the home region only
    /// when the location holds nothing but remote words; any other unmatched place is "unknown" (no default).
    fn place(&self, p: &Posting) -> (Option<String>, Option<String>, &'static str, &'static str) {
        let loc = p.location.as_deref().unwrap_or_default().to_lowercase();
        let pv = &self.cfg.private;
        for c in &self.cfg.cities {
            if c.matches.iter().any(|m| !m.is_empty() && loc.contains(m.as_str())) {
                return (Some(c.region.clone()), Some(c.name.clone()), "known", "city table");
            }
        }
        for (name, c) in pv["countries"].as_object().into_iter().flatten() {
            if has_word(&format!(" {loc} "), name) {
                return (c["region"].as_str().map(String::from), None, "known", "country table");
            }
        }
        let us = Regex::new(r"united states|\busa?\b|, [a-z]{2}$").expect("static regex");
        let region = if loc.contains("united kingdom") || loc.contains("england") {
            Some("UK")
        } else if us.is_match(&loc) {
            Some("US")
        } else if loc.contains("europe") || loc.contains("emea") {
            Some("EU")
        } else {
            None
        };
        if let Some(r) = region {
            return (Some(r.into()), None, "known", "region keywords");
        }
        const REMOTE_WORDS: [&str; 5] = ["remote", "anywhere", "worldwide", "global", "hybrid"];
        let words: Vec<&str> = loc.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let only_remote = words.iter().all(|w| REMOTE_WORDS.contains(w));
        let says_remote = p.remote == Some(true) || words.contains(&"remote");
        if says_remote && only_remote {
            let home = pv["home_city"].as_str().map(String::from);
            return (pv["remote_region"].as_str().map(String::from), home, "remote", "remote rule (home region)");
        }
        (None, None, "unknown", "none")
    }

    pub fn score(&self, p: &Posting, now: &str) -> Result<Value, String> {
        self.score_mode(p, now, Mode::Live)
    }

    fn score_mode(&self, p: &Posting, now: &str, mode: Mode) -> Result<Value, String> {
        let w = &self.cfg.weights;
        let max_age = w["max_age_days"].as_i64().unwrap_or(21);
        let age = match &p.published_at {
            Some(t) => Some((parse_ts(now)? - parse_ts(t)?).num_days()),
            None => None,
        };
        let (region, city, loc_status, region_src) = self.place(p);
        let loc_lc = p.location.as_deref().unwrap_or_default().to_lowercase();
        let country_rights = self.cfg.private["countries"]
            .as_object()
            .into_iter()
            .flatten()
            .find(|(n, _)| has_word(&format!(" {loc_lc} "), n))
            .and_then(|(_, c)| c["work_rights"].as_str());
        let family = self.cfg.families.iter().find(|(_, r)| r.is_match(&p.title)).map(|(n, _)| n.clone());
        let rights = country_rights
            .or_else(|| region.as_ref().and_then(|r| self.cfg.private["work_rights"][r].as_str()))
            .unwrap_or("unknown");
        let mut gates = vec![];
        let mut gate =
            |name: &str, pass: bool, detail: String| gates.push(json!({"name": name, "pass": pass, "detail": detail}));
        if mode == Mode::Live {
            gate("open", p.open, "listed on a reachable board at last pull".into());
            let fde = is_fde_title(&p.title);
            gate("fresh", fde || age.is_some_and(|a| a <= max_age), format!("age {age:?} days, max {max_age}"));
        }
        gate("title_family", family.is_some(), format!("family {family:?}"));
        let rights_detail = if loc_status == "unknown" {
            format!("location {:?} not mapped to a region: unknown", p.location.as_deref().unwrap_or_default())
        } else {
            format!("region {region:?}: {rights}")
        };
        let remote = self.remote_from_se(p, rights);
        let rights_pass = rights == "yes" || remote.status == "remote_from_se_eligible";
        let rights_detail = match remote.status {
            "remote_from_se_eligible" => {
                format!("{rights_detail}; remote from SE eligible ({}): soft penalty", remote.basis)
            }
            "pending_remote_eligibility" => format!("{rights_detail}; pending remote eligibility ({})", remote.basis),
            _ => rights_detail,
        };
        gate("work_rights", rights_pass, rights_detail);
        if mode == Mode::Live {
            let (pass, detail) = self.history(p, now)?;
            gate("history", pass, detail);
        }
        if let Some(g) = gates.iter_mut().find(|g| g["name"] == "work_rights") {
            g["status"] = json!(remote.status);
        }
        let gates_passed = gates.iter().all(|g| g["pass"] == true);

        let (role_fit, skills_basis, skills) = self.role_fit(p, family.as_deref());
        let city_v = city.as_ref().and_then(|c| self.cfg.cities.iter().find(|x| &x.name == c)).and_then(|c| c.total);
        let co = self.cfg.companies.get(&p.firm.to_lowercase());
        let si = co.and_then(|c| w["si_wave"][&c.si_native].as_f64());
        let sx = co.and_then(|c| w["spacex_path"][&c.spacex_path].as_f64());
        let fresh = match mode {
            Mode::Eval => Some(1.0),
            Mode::Live => age.map(super::general::freshness),
        };
        let age_source = p.published_at_source.as_deref().unwrap_or("read");
        let fresh_conf =
            if mode == Mode::Eval { 1.0 } else { super::general::age_confidence(&w["general"], age_source) };
        let fresh_basis = if mode == Mode::Eval {
            "assumed fresh at application time".into()
        } else {
            format!("linear 1.0 at <=7 days to 0 at >=28 days; age {age_source}, confidence {fresh_conf}")
        };
        let co_prov = co.map_or("unknown", |c| c.provenance.as_str()).to_string();
        let prov = |v: Option<f64>, known: &str| if v.is_some() { known.to_string() } else { "unknown".into() };
        let co_conf = if co_prov == "sourced" { 0.8 } else { 0.4 };
        let (uo, uo_basis, uo_conf, uo_est) = us_origin(self.cfg.origins.get(&p.firm.to_lowercase()));
        let uo_prov = if uo_est { "estimated".to_string() } else { "sourced".to_string() };
        let flow_v = co.and_then(|c| c.flow);
        let rows: [FactorRow; 7] = [
            ("role_fit", role_fit, skills_basis, false, prov(role_fit, "inferred"), 0.7),
            ("city", city_v, format!("{city:?}: {}", self.cfg.city_basis), true, prov(city_v, "sourced"), 0.6),
            ("flow", flow_v, self.cfg.company_basis.clone(), true, prov(flow_v, &co_prov), co_conf),
            ("si_wave", si, self.cfg.company_basis.clone(), true, prov(si, &co_prov), co_conf),
            ("spacex_path", sx, self.cfg.company_basis.clone(), true, prov(sx, &co_prov), co_conf),
            ("freshness", fresh, fresh_basis, false, prov(fresh, "sourced"), 1.0),
            ("us_origin", Some(uo), uo_basis, uo_est, uo_prov, uo_conf),
        ];
        let (mut num, mut den, mut met_n, mut soft_n) = (0.0, 0.0, 0, 0);
        let mut factors = vec![];
        let mut unknown = vec![];
        for (name, v, basis, est, provenance, conf) in rows {
            let conf = if v.is_none() { 0.0 } else { conf };
            if v.is_none() {
                unknown.push(name);
            }
            let weight = w["factor_weights"][name].as_f64().unwrap_or(0.0);
            let th = w["thresholds"][name].as_f64().unwrap_or(1.0);
            let met = v.is_some_and(|x| x >= th);
            // A derived posting age counts at reduced weight (same rule as the general layer).
            let eff = if name == "freshness" { weight * fresh_conf } else { weight };
            if let Some(x) = v {
                num += eff * x;
                den += eff;
            }
            met_n += usize::from(met);
            // A known but low-confidence factor that misses its threshold cannot by itself turn the set into a miss.
            let soft = v.is_some() && !met && conf < LOW_CONFIDENCE;
            soft_n += usize::from(soft);
            let mut f = json!({"name": name, "value": v, "weight": weight, "threshold": th, "met": met, "basis": basis, "estimate": est || conf < LOW_CONFIDENCE, "provenance": provenance, "confidence": conf, "low_confidence_miss": soft});
            if name == "role_fit" {
                f["skills"] = skills.clone();
            }
            factors.push(f);
        }
        let counted = FACTORS.len() - soft_n;
        let pct = if gates_passed { met_n as f64 * 100.0 / counted as f64 } else { 0.0 };
        let known_n = counted - unknown.len();
        let known_pct = if gates_passed && known_n > 0 {
            Some(met_n as f64 * 100.0 / known_n as f64)
        } else if gates_passed {
            None
        } else {
            Some(0.0)
        };
        let age_src_lbl = p.published_at_source.as_deref().unwrap_or("read");
        let lbl =
            |v: Value, source: &str, confidence: &str| json!({"value": v, "source": source, "confidence": confidence});
        let fields = json!({
            "location": lbl(json!(p.location), "posting", if p.location.as_deref().is_some_and(|l| !l.is_empty()) { "stated" } else { "missing" }),
            "remote": lbl(json!(p.remote), "posting", if p.remote.is_some() { "stated" } else { "missing" }),
            "region": lbl(json!(region), region_src, if region.is_some() { "inferred" } else { "missing" }),
            "work_rights": lbl(json!(rights), "private local file", if rights == "unknown" { "missing" } else { "stated" }),
            "remote_from_se": lbl(json!(remote.remote), &remote.basis, remote.status),
            "published_at": lbl(json!(p.published_at), if age_src_lbl == "derived" { "derived age (not the board date)" } else { "board publishedAt (day precision)" }, if p.published_at.is_none() { "missing" } else if age_src_lbl == "derived" { "derived" } else { "stated" }),
            "description": lbl(json!(p.description.as_ref().map(|d| d.len())), "posting (length shown)", if p.description.is_some() { "stated" } else { "missing" }),
            "company_factors": lbl(json!(co.is_some()), "companies.csv", co.map_or("missing", |_| "estimated")),
        });
        let mut t = Map::new();
        t.insert("posting_id".into(), json!(p.posting_id));
        t.insert("firm".into(), json!(p.firm));
        t.insert("title".into(), json!(p.title));
        t.insert("region".into(), json!(region));
        t.insert("city".into(), json!(city));
        t.insert("location_status".into(), json!(loc_status));
        t.insert("gates".into(), json!(gates));
        t.insert("gates_passed".into(), json!(gates_passed));
        t.insert("factors".into(), json!(factors));
        // Joint bonus: fast clear flow together with a strong SpaceXAI path beats either alone.
        let jb = &w["joint_bonus"];
        let jw = jb["weight"].as_f64().unwrap_or(0.0);
        let met_of = |n: &str| factors.iter().find(|f| f["name"] == n).is_some_and(|f| f["met"] == true);
        let joint = match (flow_v, sx) {
            (Some(a), Some(b)) if met_of("flow") && met_of("spacex_path") => a * b,
            _ => 0.0,
        };
        let base = if den > 0.0 { Some(num / den) } else { None };
        let pref = base.map(|b| b * (1.0 - jw) + jw * joint);
        t.insert("score".into(), json!(pref));
        t.insert("preference_score".into(), json!(pref));
        let gcfg = &w["general"];
        let gf = self.cfg.general["postings"]
            .get(&p.posting_id)
            .or_else(|| self.cfg.general["postings"].get(p.firm.to_lowercase()));
        let age_src = p.published_at_source.as_deref().unwrap_or("read");
        let gage = age.map(|days| super::general::Age { days, source: age_src });
        let mut gen = super::general::score_general(gcfg, gf, gage, flow_v.is_some());
        super::general::apply_visa_remote(gcfg, &mut gen, &remote);
        let ptotal: f64 = FACTORS.iter().map(|n| w["factor_weights"][*n].as_f64().unwrap_or(0.0)).sum();
        let pcov = if ptotal > 0.0 { den / ptotal } else { 0.0 };
        let pused: Vec<&Value> = factors.iter().filter(|f| !f["value"].is_null()).map(|f| &f["name"]).collect();
        t.insert(
            "preference".into(),
            json!({"score": pref, "coverage": pcov, "factors_used": pused, "unknown_factors": unknown}),
        );
        t.insert("general_score".into(), gen["score"].clone());
        let comb = super::general::combine(gcfg, pref, &gen);
        t.insert("combined_score".into(), json!(comb));
        let ccov = super::general::combined_coverage(gcfg, pcov, &gen);
        let cused: Vec<String> = pused
            .iter()
            .map(|n| format!("preference.{}", n.as_str().unwrap_or_default()))
            .chain(
                gen["factors_used"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|n| format!("general.{}", n.as_str().unwrap_or_default())),
            )
            .collect();
        t.insert("combined".into(), json!({"score": comb, "coverage": ccov, "factors_used": cused}));
        // Row marks for views (read, never derived there): thin = a general factor rests on one thin input;
        // work_rights = the hard check as pass | fail | pending (pending = remote scope not yet stated).
        let thin = gen["factors"].as_array().is_some_and(|f| f.iter().any(|f| f["thin_coverage"] == true));
        t.insert("thin".into(), json!(thin));
        let wr = match (rights_pass, remote.status) {
            (true, _) => "pass",
            (false, "pending_remote_eligibility") => "pending",
            _ => "fail",
        };
        t.insert("work_rights".into(), json!(wr));
        t.insert("general".into(), gen);
        t.insert(
            "joint_bonus".into(),
            json!({"factors": ["flow", "spacex_path"], "weight": jw, "value": joint, "applied": joint > 0.0}),
        );
        t.insert("known_weight".into(), json!(den));
        t.insert("meets_criteria_pct".into(), json!(pct));
        t.insert("meets_known_criteria_pct".into(), json!(known_pct));
        t.insert("unknown_factors".into(), json!(unknown));
        t.insert("criteria_complete".into(), json!(unknown.is_empty()));
        t.insert("fields".into(), fields);
        Ok(Value::Object(t))
    }

    /// With a description that names skills: share of required skills (text before a nice-to-have marker)
    /// that are in his public profile. Nice-to-have skills are listed but do not lower the value.
    /// Otherwise: share of the title family's profile nodes he has.
    fn role_fit(&self, p: &Posting, family: Option<&str>) -> (Option<f64>, String, Value) {
        let fam = super::text_fit::family_skills(&self.cfg.weights, family);
        role_fit_from_parts(&p.title, p.description.as_deref(), family, &self.cfg.skills, &self.cfg.profile_ids, &fam)
    }

    fn history(&self, p: &Posting, now: &str) -> Result<(bool, String), String> {
        let window = self.cfg.private["reject_window_days"].as_i64().unwrap_or(90);
        let (firm, fam) = (p.firm.to_lowercase(), title_family(&p.title));
        for h in self.cfg.private["history"].as_array().into_iter().flatten() {
            let same = h["company"].as_str().unwrap_or_default().to_lowercase() == firm
                && title_family(h["role"].as_str().unwrap_or_default()) == fam;
            if !same {
                continue;
            }
            let outcome = h["outcome"].as_str().unwrap_or("unknown");
            if outcome == "rejected" {
                let at = h["at"].as_str().map(|d| format!("{d}T00:00:00+00:00")).unwrap_or_default();
                if (parse_ts(now)? - parse_ts(&at)?).num_days() <= window {
                    return Ok((false, format!("same firm and role family rejected within {window}d")));
                }
            } else {
                return Ok((false, format!("already applied ({outcome})")));
            }
        }
        Ok((true, "no matching history".into()))
    }

    fn profile_pairing(&self) -> bool {
        let mut text = String::new();
        for (id, aliases, mine) in &self.cfg.skills {
            if *mine {
                text.push_str(id);
                text.push(' ');
                for a in aliases {
                    text.push_str(a);
                    text.push(' ');
                }
            }
        }
        has_skill_pairing(&text)
    }

    /// Passing postings first, then criteria %, then combined score (= preference when no general facts), then id.
    pub fn rank(&self, posts: &[Posting], now: &str) -> Result<Vec<Value>, String> {
        let mut v: Vec<Value> = posts.iter().map(|p| self.score(p, now)).collect::<Result<_, _>>()?;
        let by_id: BTreeMap<&str, &Posting> = posts.iter().map(|p| (p.posting_id.as_str(), p)).collect();
        let profile_pair = self.profile_pairing();
        let f = |t: &Value, k: &str| t[k].as_f64().unwrap_or(0.0);
        let post_of = |t: &Value| t["posting_id"].as_str().and_then(|id| by_id.get(id).copied());
        v.sort_by(|a, b| {
            let demote = |t: &Value| post_of(t).is_some_and(|p| fde_demoted(p, now));
            let pair =
                |t: &Value| profile_pair && post_of(t).is_some_and(|p| has_skill_pairing(&posting_pairing_text(p)));
            (a["gates_passed"] != true)
                .cmp(&(b["gates_passed"] != true))
                .then(demote(a).cmp(&demote(b)))
                .then(f(b, "meets_criteria_pct").total_cmp(&f(a, "meets_criteria_pct")))
                .then(f(b, "combined_score").total_cmp(&f(a, "combined_score")))
                .then(pair(b).cmp(&pair(a)))
                .then(a["posting_id"].as_str().cmp(&b["posting_id"].as_str()))
        });
        Ok(v)
    }
}

/// Score past applications (company, role, location, remote, outcome) as the pipeline would have, and compare with outcomes.
/// positives = interview or offer. Without positives, a success rate cannot be measured; only rejections can be checked.
pub fn eval_outcomes(s: &Scorer, outcomes: &Value, now: &str) -> Result<Value, String> {
    let outcomes =
        Value::Array(outcomes.as_array().ok_or("outcomes: array expected")?.iter().map(migrate_outcome).collect());
    let mut rows = vec![];
    let (mut decided, mut positives, mut rejected, mut flagged, mut pos_passed) = (0, 0, 0, 0, 0);
    let (mut full_decided, mut full_pos) = (0, 0);
    for o in outcomes.as_array().ok_or("outcomes: array expected")? {
        let g = |k: &str| o[k].as_str().unwrap_or_default().to_string();
        let p = Posting {
            firm: g("company"),
            title: g("role"),
            location: o["location"]["value"].as_str().map(String::from),
            remote: o["remote"]["value"].as_bool(),
            description: o["posting_text"]["value"].as_str().map(String::from),
            ..Posting::default()
        };
        let t = s.score_mode(&p, now, Mode::Eval)?;
        let full = t["meets_criteria_pct"].as_f64() == Some(100.0);
        let outcome = g("outcome");
        if full && matches!(outcome.as_str(), "rejected" | "interview" | "offer") {
            full_decided += 1;
            full_pos += usize::from(outcome != "rejected");
        }
        match outcome.as_str() {
            "rejected" => {
                decided += 1;
                rejected += 1;
                flagged += usize::from(!full);
            }
            "interview" | "offer" => {
                decided += 1;
                positives += 1;
                pos_passed += usize::from(full);
            }
            _ => {}
        }
        rows.push(json!({"company": p.firm, "role": p.title, "outcome": outcome, "stage": o["stage"]["value"], "meets_criteria_pct": t["meets_criteria_pct"], "score": t["score"], "gates_passed": t["gates_passed"], "gates": t["gates"], "factors": t["factors"]}));
    }
    let rate = |a: usize, b: usize| if b == 0 { Value::Null } else { json!(a as f64 / b as f64) };
    // Outcome split by company origin: attention = any reply (interview/offer/rejected) over applications.
    let split = |us: bool| {
        let rs: Vec<&Value> = rows
            .iter()
            .filter(|r| {
                let v = r["factors"].as_array().into_iter().flatten().find(|f| f["name"] == "us_origin");
                v.and_then(|f| f["value"].as_f64()).is_some_and(|x| (x == 1.0) == us)
            })
            .collect();
        let replied = rs.iter().filter(|r| r["outcome"] != "waiting" && r["outcome"] != "unknown").count();
        let pos = rs.iter().filter(|r| r["outcome"] == "interview" || r["outcome"] == "offer").count();
        json!({"n": rs.len(), "replied": replied, "positive": pos, "attention_rate": rate(replied, rs.len()), "positive_rate": rate(pos, rs.len()), "insufficient_data": rs.len() < 10})
    };
    let origin_split = json!({"us_hq": split(true), "non_us": split(false)});
    Ok(json!({
        "origin_split": origin_split,
        "n": rows.len(),
        "decided": decided,
        "positives": positives,
        "rejected": rejected,
        "rejected_flagged_by_pipeline": flagged,
        "rejected_flag_rate": rate(flagged, rejected),
        "positives_meeting_100pct": rate(pos_passed, positives),
        "full_criteria_decided": full_decided,
        "precision_at_100pct": rate(full_pos, full_decided),
        "success_rate_measurable": positives > 0,
        "rows": rows,
    }))
}

pub const OUTCOME_SCHEMA: &str = "kanithanj.outcome/2";

/// A labeled fact: value plus where it came from, how sure, and whether it is an estimate.
/// Unknown = value null, source "unknown", confidence 0.
fn label(value: Value, source: &str, confidence: f64, estimate: bool) -> Value {
    json!({"value": value, "source": source, "confidence": confidence, "estimate": estimate})
}

fn unknown(why: &str) -> Value {
    json!({"value": null, "source": "unknown", "confidence": 0.0, "estimate": false, "note": why})
}

/// Outcome row v1 (flat strings) -> v2 (location, remote, stage, posting_text each labeled). v2 rows pass through.
/// Nothing is guessed: a missing fact becomes an explicit unknown; an "assumed" basis stays an estimate.
pub fn migrate_outcome(o: &Value) -> Value {
    if o["schema"] == OUTCOME_SCHEMA {
        return o.clone();
    }
    let s = |k: &str| o[k].as_str().map(String::from);
    let location = match s("location") {
        Some(l) => {
            let basis = s("location_basis").unwrap_or_else(|| "outcomes v1 row".into());
            let assumed = basis.starts_with("assumed");
            label(json!(l), &basis, if assumed { 0.3 } else { 0.8 }, assumed)
        }
        None => unknown("location not recorded at application time"),
    };
    let remote = match o["remote"].as_bool() {
        Some(r) => label(json!(r), "outcomes v1 row", 0.8, false),
        None => unknown("remote not recorded"),
    };
    let outcome = s("outcome").unwrap_or_else(|| "unknown".into());
    let stage = match outcome.as_str() {
        "waiting" => label(json!("applied"), "outcome waiting: applied, no reply yet", 0.9, false),
        "interview" => label(json!("interview"), "outcome interview", 0.9, false),
        "offer" => label(json!("offer"), "outcome offer", 1.0, false),
        "rejected" => unknown("rejected; furthest stage reached not recorded"),
        _ => unknown("outcome unknown"),
    };
    let posting_text = match s("posting_text") {
        Some(t) => label(json!(t), "saved posting text", 1.0, false),
        None => unknown("posting text not saved at application time"),
    };
    json!({
        "schema": OUTCOME_SCHEMA,
        "company": o["company"], "role": o["role"], "outcome": outcome, "at": o["at"],
        "location": location, "remote": remote, "stage": stage, "posting_text": posting_text,
    })
}

/// `needle` occurs in `hay` with no letter, digit, `+` or `#` touching either side.
fn has_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '+' || c == '#'));
    hay.match_indices(needle).any(|(i, _)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + needle.len()..].chars().next();
        edge(before) && edge(after)
    })
}
