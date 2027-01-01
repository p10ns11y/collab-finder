//! Deterministic posting-text fit with an explainable, capped breakdown.
//! Skills (core vs peripheral, required vs nice-to-have), seniority, domain,
//! and explicit penalties for lacked requirements. `prepare` uses this when no
//! ranked score exists. `role_fit_from_parts` stays the select scorer's algorithm.
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Label written on generated scores and in PACK.md.
pub const KIND: &str = "text_fit";

/// Same family order as the select scorer (first match wins).
pub const FAMILY_ORDER: [&str; 5] = ["fullstack", "frontend", "product", "agentic", "general"];

const DEFAULT_WEIGHTS: &str = include_str!("text_fit_weights.json");
const TITLE_FAMILY_SKILL_SCALE: f64 = 0.7;
const TITLE_ONLY_TOTAL_CAP: f64 = 50.0;
const SENIORITY_GAP: f64 = 3.0;

/// Bundled title families, family skills and skill vocab (same as the select fixture).
pub fn default_weights() -> Value {
    serde_json::from_str(DEFAULT_WEIGHTS).expect("bundled text_fit_weights.json")
}

pub fn families_from_weights(weights: &Value) -> Result<Vec<(String, Regex)>, String> {
    let fam = weights["title_families"].as_object().ok_or("weights: title_families missing")?;
    let mut out = vec![];
    for name in FAMILY_ORDER {
        let pat = fam.get(name).and_then(Value::as_str).ok_or(format!("weights: family {name} missing"))?;
        out.push((name.into(), Regex::new(&format!("(?i){pat}")).map_err(|e| e.to_string())?));
    }
    Ok(out)
}

pub fn family_skills(weights: &Value, family: Option<&str>) -> Vec<String> {
    family
        .and_then(|f| weights["family_skills"][f].as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

pub fn match_family(title: &str, families: &[(String, Regex)]) -> Option<String> {
    families.iter().find(|(_, r)| r.is_match(title)).map(|(n, _)| n.clone())
}

/// `needle` occurs in `hay` with no letter, digit, `+` or `#` touching either side.
pub fn has_word(hay: &str, needle: &str) -> bool {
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

/// Text from claim table rows (`| n | Claim | Source |`) and markdown list entries.
/// Only the claim cell is scanned; the source/evidence cell is ignored so a URL
/// cannot flip a vocab skill. Headings and preamble prose are also ignored.
pub fn claim_entries(claims: &str) -> String {
    let mut parts = Vec::new();
    for line in claims.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some((claim, _source)) = table_claim_row(t) {
            // Scan the claim cell only. A URL or snippet in Source must not flip a skill.
            parts.push(claim);
            continue;
        }
        if let Some(item) = list_claim_item(t) {
            parts.push(item);
        }
    }
    parts.join(" ")
}

fn table_claim_row(line: &str) -> Option<(String, String)> {
    if !line.starts_with('|') {
        return None;
    }
    let cells: Vec<&str> = line.trim().trim_matches('|').split('|').map(str::trim).collect();
    if cells.len() < 2 {
        return None;
    }
    let _: u32 = cells[0].parse().ok()?;
    let claim = cells[1];
    if claim.is_empty() {
        return None;
    }
    let source = cells.get(2).copied().unwrap_or("").to_string();
    Some((claim.to_string(), source))
}

fn list_claim_item(line: &str) -> Option<String> {
    if line.starts_with('|') {
        return None;
    }
    static RE_LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[-*+]|\d+\.)\s+(.+)$").expect("list claim"));
    RE_LIST.captures(line).map(|c| c[1].to_string())
}

/// (id, lowercase aliases, possessed).
pub type Skill = (String, Vec<String>, bool);

/// Spellings of one skill. A possessed spelling covers the others, so a vocab
/// copy of the same skill is not also a penalty.
const SYNONYMS: &[&[&str]] = &[
    &["postgres", "postgresql", "supabase"],
    &["typescript", "ts"],
    &["node", "node.js", "nodejs"],
    &["react", "react.js", "reactjs"],
];

fn expand_aliases(al: &mut Vec<String>) {
    let mut extra = vec![];
    for group in SYNONYMS {
        if al.iter().any(|a| group.contains(&a.as_str())) {
            extra.extend(group.iter().map(|s| (*s).to_string()));
        }
    }
    al.extend(extra);
    al.sort();
    al.dedup();
}

fn same_skill(a: &[String], b: &[String]) -> bool {
    SYNONYMS.iter().any(|g| {
        let hit = |xs: &[String]| xs.iter().any(|x| g.contains(&x.as_str()));
        hit(a) && hit(b)
    })
}

/// Same return as `Scorer::role_fit`: (value 0-1, basis, required/nice skill lists).
pub fn role_fit_from_parts(
    title: &str,
    description: Option<&str>,
    family: Option<&str>,
    skills: &[Skill],
    profile_ids: &BTreeSet<String>,
    family_skills: &[String],
) -> (Option<f64>, String, Value) {
    let empty = json!({"required": {"has": [], "lacks": []}, "nice": {"has": [], "lacks": []}});
    if let Some(d) = description {
        let text = format!(" {title} {d} ").to_lowercase();
        static MARKER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"nice[- ]to[- ]haves?|bonus points|\bbonus\b|preferred qualifications|would be a plus|is a plus|\bplus if\b",
            )
            .expect("static regex")
        });
        let cut = MARKER.find(&text).map_or(text.len(), |m| m.start());
        let (req, nice) = (format!("{} ", &text[..cut]), format!(" {}", &text[cut..]));
        let split = |part: &str, other: Option<&str>| {
            let (mut has, mut lacks) = (vec![], vec![]);
            for (id, aliases, mine) in skills {
                let hit = |t: &str| aliases.iter().any(|a| has_word(t, a));
                if hit(part) && !other.is_some_and(hit) {
                    if *mine {
                        has.push(id.clone());
                    } else {
                        lacks.push(id.clone());
                    }
                }
            }
            (has, lacks)
        };
        let (rh, rl) = split(&req, None);
        let (nh, nl) = split(&nice, Some(&req));
        if !(rh.is_empty() && rl.is_empty()) {
            let v = rh.len() as f64 / (rh.len() + rl.len()) as f64;
            let basis = format!(
                "description: required has {rh:?}, lacks {rl:?}; nice has {nh:?}, lacks {nl:?} (public graph + skill_vocab)"
            );
            let sk = json!({"required": {"has": rh, "lacks": rl}, "nice": {"has": nh, "lacks": nl}});
            return (Some(v), basis, sk);
        }
    }
    let v = (!family_skills.is_empty())
        .then(|| family_skills.iter().filter(|s| profile_ids.contains(*s)).count() as f64 / family_skills.len() as f64);
    (v, format!("title family {family:?} -> profile nodes {family_skills:?} (public graph)"), empty)
}

/// Public profile JSONL plus skill_vocab, with claims flipping matching vocab (and profile) nodes to possessed.
pub fn lexicon(
    profile_jsonl: Option<&str>,
    claims: Option<&str>,
    weights: &Value,
) -> Result<(Vec<Skill>, BTreeSet<String>), String> {
    let mut skills: Vec<Skill> = vec![];
    let mut ids = BTreeSet::new();
    if let Some(profile) = profile_jsonl {
        for l in profile.lines().filter(|l| !l.trim().is_empty()) {
            let v: Value = serde_json::from_str(l).map_err(|e| format!("profile: {e}"))?;
            if v["visibility"] != "public" {
                return Err(format!("profile: non-public node {} must not be loaded", v["id"]));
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
                skills.push((id.clone(), al, true));
            }
            ids.insert(id);
        }
    }
    for (id, al) in weights["skill_vocab"].as_object().into_iter().flatten() {
        let al: Vec<String> =
            al.as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_lowercase)).collect();
        skills.push((id.clone(), al, false));
    }
    for (_, al, _) in skills.iter_mut() {
        expand_aliases(al);
    }
    if let Some(claims) = claims {
        let hay = format!(" {} ", claim_entries(claims).to_lowercase());
        for (id, aliases, mine) in skills.iter_mut() {
            if aliases.iter().any(|a| has_word(&hay, a)) {
                *mine = true;
                ids.insert(id.clone());
            }
        }
    }
    let possessed: Vec<Vec<String>> = skills.iter().filter(|(_, _, mine)| *mine).map(|(_, al, _)| al.clone()).collect();
    for (id, al, mine) in skills.iter_mut() {
        if !*mine && possessed.iter().any(|p| same_skill(p, al)) {
            *mine = true;
            ids.insert(id.clone());
        }
    }
    Ok((skills, ids))
}

/// Optional posting context and profile facts used by the breakdown (never guessed when absent).
#[derive(Debug, Clone, Default)]
pub struct FitContext {
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub firm: Option<String>,
    pub facts: ProfileFacts,
}

/// Structured facts the public graph does not have to carry (years, languages, domains, degrees).
#[derive(Debug, Clone, Default)]
pub struct ProfileFacts {
    pub seniority: Option<String>,
    pub years: Option<f64>,
    pub domains: BTreeSet<String>,
    pub languages: BTreeSet<String>,
    pub location: Option<String>,
    pub country: Option<String>,
    pub onsite_ok: Vec<String>,
    pub clearance: Option<bool>,
    pub degrees: BTreeSet<String>,
}

impl ProfileFacts {
    pub fn from_value(v: &Value) -> Self {
        let strs = |k: &str| -> BTreeSet<String> {
            v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()
        };
        let onsite_ok: Vec<String> = v["onsite_ok"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(|s| s.to_lowercase()))
            .collect();
        ProfileFacts {
            seniority: v["seniority"].as_str().map(|s| s.to_lowercase()),
            years: v["years"].as_f64().or_else(|| v["years"].as_i64().map(|n| n as f64)),
            domains: strs("domains"),
            languages: strs("languages"),
            location: v["location"].as_str().map(|s| s.to_string()),
            country: v["country"].as_str().map(|s| s.to_uppercase()),
            onsite_ok,
            clearance: v["clearance"].as_bool(),
            degrees: strs("degrees"),
        }
    }

    /// Domain / Language / Seniority nodes in the public JSONL (visibility already checked by lexicon).
    pub fn merge_public_nodes(&mut self, profile_jsonl: &str) {
        for l in profile_jsonl.lines().filter(|l| !l.trim().is_empty()) {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            if v["visibility"] != "public" {
                continue;
            }
            let label = v["label"].as_str().unwrap_or("").to_lowercase();
            match v["type"].as_str().unwrap_or("") {
                "Domain" => {
                    if !label.is_empty() {
                        self.domains.insert(label);
                    }
                }
                "Language" => {
                    if !label.is_empty() {
                        self.languages.insert(label);
                    }
                }
                "Seniority" => {
                    if self.seniority.is_none() && !label.is_empty() {
                        self.seniority = Some(label);
                    }
                    if self.years.is_none() {
                        self.years = v["years"].as_f64().or_else(|| v["years"].as_i64().map(|n| n as f64));
                    }
                }
                "Location" if self.location.is_none() && !label.is_empty() => {
                    self.location = Some(v["label"].as_str().unwrap_or("").to_string());
                }
                _ => {}
            }
        }
    }
}

/// A computed text fit, or an explicit unknown with a reason (never a guess).
#[derive(Debug, Clone, PartialEq)]
pub struct TextFit {
    /// 0-100, rounded from the capped breakdown. None = unknown.
    pub score: Option<f64>,
    pub role_fit: Option<f64>,
    pub kind: String,
    pub family: Option<String>,
    pub basis: String,
    pub skills: Value,
    pub unknown_reason: Option<String>,
    pub components: Value,
}

/// Score one posting from its title/description plus optional public profile JSONL and claims markdown.
pub fn compute(
    title: &str,
    description: Option<&str>,
    profile_jsonl: Option<&str>,
    claims: Option<&str>,
    weights: &Value,
) -> Result<TextFit, String> {
    compute_with(title, description, profile_jsonl, claims, weights, &FitContext::default())
}

/// Same as `compute`, with posting location/firm and profile facts for seniority, domain and penalties.
pub fn compute_with(
    title: &str,
    description: Option<&str>,
    profile_jsonl: Option<&str>,
    claims: Option<&str>,
    weights: &Value,
    ctx: &FitContext,
) -> Result<TextFit, String> {
    let (skills, ids) = lexicon(profile_jsonl, claims, weights)?;
    if ids.is_empty() && !skills.iter().any(|(_, _, mine)| *mine) {
        return Ok(unknown_fit("no profile or claims to score against"));
    }
    let families = families_from_weights(weights)?;
    let family = match_family(title, &families);
    let fam_sk = family_skills(weights, family.as_deref());
    let (sk_desc, basis_desc) = text_fit_description_skills(title, description, &skills);
    let desc_split = skill_lists(&sk_desc);
    let used_description =
        !desc_split.0.is_empty() || !desc_split.1.is_empty() || !desc_split.2.is_empty() || !desc_split.3.is_empty();

    let (v, basis_rf, sk_rf) = role_fit_from_parts(title, description, family.as_deref(), &skills, &ids, &fam_sk);
    let (role_fit, mut basis, sk) = if used_description {
        let n = desc_split.0.len() + desc_split.1.len();
        let rf = if n == 0 { 0.0 } else { desc_split.0.len() as f64 / n as f64 };
        (rf, basis_desc, sk_desc)
    } else {
        match v {
            Some(v) => (v, basis_rf, sk_rf),
            None => {
                let mut facts_probe = ctx.facts.clone();
                if let Some(profile) = profile_jsonl {
                    facts_probe.merge_public_nodes(profile);
                }
                if !has_requirement_signal(title, description.unwrap_or(""), ctx, &facts_probe) {
                    let mut fit = unknown_fit("posting text names no scoreable skills and no title family");
                    fit.family = family;
                    fit.basis = basis_rf;
                    fit.skills = sk_rf;
                    return Ok(fit);
                }
                (0.0, basis_rf, sk_desc)
            }
        }
    };

    let mut facts = ctx.facts.clone();
    if let Some(profile) = profile_jsonl {
        facts.merge_public_nodes(profile);
    }
    infer_domains_from_skills(&mut facts, &ids);

    let skills_max = f64_key(weights, &["component_max", "skills"], 50.0);
    let sen_max = f64_key(weights, &["component_max", "seniority"], 25.0);
    let dom_max = f64_key(weights, &["component_max", "domain"], 25.0);
    let family_scale = weights["title_family_skill_scale"].as_f64().unwrap_or(TITLE_FAMILY_SKILL_SCALE);

    let title_only = !used_description;
    let (skills_pts, skills_note) = if used_description {
        weighted_skills(&desc_split.0, &desc_split.1, &desc_split.2, &desc_split.3, skills_max, weights)
    } else if family.is_some() && !fam_sk.is_empty() {
        ((skills_max * role_fit * family_scale).round(), format!("title family share {role_fit} scaled {family_scale}"))
    } else {
        (0.0, "posting names no scoreable skills".into())
    };

    let (sen_pts, sen_note, sen_known, sen_delta) = seniority_points(title, description.unwrap_or(""), &facts, sen_max);
    let (dom_pts, dom_note, dom_known) =
        domain_points(title, description.unwrap_or(""), ctx, &facts, family.as_deref(), dom_max);

    let mut penalties: Vec<(String, f64)> = vec![];
    if used_description {
        skill_penalties(&desc_split.1, weights, &mut penalties);
    }
    requirement_penalties(title, description.unwrap_or(""), ctx, &facts, sen_delta, weights, &mut penalties);
    let penalty_total: f64 = penalties.iter().map(|(_, n)| *n).sum();

    let raw = skills_pts + sen_pts.unwrap_or(0.0) + dom_pts.unwrap_or(0.0) - penalty_total;
    let mut score = raw.clamp(0.0, 100.0).round();
    let title_only_cap = weights["title_only_total_cap"].as_f64().unwrap_or(TITLE_ONLY_TOTAL_CAP);
    let title_only_capped = title_only && score > title_only_cap;
    if title_only_capped {
        score = title_only_cap;
    }

    basis.push_str(&format!(
        "; breakdown skills {skills_pts}/{skills_max}, seniority {}, domain {}, penalties -{penalty_total}",
        sen_pts.map(|n| n.to_string()).unwrap_or_else(|| "omitted".into()),
        dom_pts.map(|n| n.to_string()).unwrap_or_else(|| "omitted".into()),
    ));
    if title_only {
        basis.push_str(&format!(
            "; low-confidence: title only (no scoreable skills in the description), cap {title_only_cap}"
        ));
    }

    let components = json!({
        "skills": {"score": skills_pts, "max": skills_max, "note": skills_note, "known": true},
        "seniority": component_json(sen_pts, sen_max, &sen_note, sen_known),
        "domain": component_json(dom_pts, dom_max, &dom_note, dom_known),
        "penalties": penalties.iter().map(|(why, n)| json!({"reason": why, "amount": n})).collect::<Vec<_>>(),
        "penalty_total": penalty_total,
        "confidence": if title_only { "low" } else { "normal" },
        "confidence_reason": if title_only {
            json!("title only; family skills inferred, no scoreable skills in the description")
        } else {
            Value::Null
        },
        "title_only_cap": if title_only { json!(title_only_cap) } else { Value::Null },
        "title_only_capped": title_only_capped,
    });

    Ok(TextFit {
        score: Some(score),
        role_fit: Some(role_fit),
        kind: KIND.into(),
        family,
        basis,
        skills: sk,
        unknown_reason: None,
        components,
    })
}

fn unknown_fit(why: &str) -> TextFit {
    TextFit {
        score: None,
        role_fit: None,
        kind: KIND.into(),
        family: None,
        basis: String::new(),
        skills: json!({"required": {"has": [], "lacks": []}, "nice": {"has": [], "lacks": []}}),
        unknown_reason: Some(why.into()),
        components: Value::Null,
    }
}

fn f64_key(weights: &Value, path: &[&str], default: f64) -> f64 {
    let mut v = weights;
    for k in path {
        v = &v[k];
    }
    v.as_f64().unwrap_or(default)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SectionKind {
    Required,
    Nice,
    Skip,
    Intro,
}

static REQ_HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)(?:^|[.\n])\s*(?:#{0,3}\s*)?(about you|requirements?|qualifications?|what you bring|skills you(?:'ll| will) (?:need(?: to bring)?|bring)|what we(?:'re| are) (?:looking for|need)|must[- ]haves?|minimum qualifications|what you(?:'ll| will) need|your (?:qualifications|profile|experience)|the ideal candidate|what we expect|who you are)\b",
    )
    .expect("req heading")
});
/// `you have` / `you are` only at a heading or line start, not after a mid-paragraph period.
static REQ_HEAD_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^(?:#{0,3}\s*)?you (?:have|are|will bring)\b").expect("req line heading"));
static NICE_HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)(?:^|[.\n])\s*(?:#{0,3}\s*)?(nice[- ]to[- ]haves?|bonus points|preferred (?:qualifications|skills)|optional(?: skills)?|what would be a plus)\b",
    )
    .expect("nice heading")
});
static SKIP_HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)(?:^|[.\n])\s*(?:#{0,3}\s*)?(about us|about the company|about the team|who we are|what we do|our (?:stack|tech(?:nology)?(?: stack)?|platform|infrastructure)|benefits|what we offer|perks|compensation|we offer)\b",
    )
    .expect("skip heading")
});
static ABOUT_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(?:^|[.\n])\s*(?:#{0,3}\s*)?about ([a-z0-9][a-z0-9&-]*)\b").expect("about name")
});
static INFRA_SENTENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|[.\n])\s*(?:hosted on|we run on|our platform runs on|runs on|our (?:stack|infrastructure) (?:includes|is|runs))\b[^.]*\.?",
    )
    .expect("infra sentence")
});

fn normalize_quotes(s: &str) -> String {
    s.replace(['\u{2018}', '\u{2019}', '\u{02BC}'], "'").replace(['\u{201C}', '\u{201D}'], "\"")
}

fn text_fit_description_skills(title: &str, description: Option<&str>, skills: &[Skill]) -> (Value, String) {
    let empty = json!({"required": {"has": [], "lacks": []}, "nice": {"has": [], "lacks": []}});
    let Some(desc) = description.map(str::trim).filter(|d| !d.is_empty()) else {
        return (empty, String::new());
    };
    let desc = normalize_quotes(desc);
    let (req_text, nice_text) = split_description_sections(&desc);
    let req_hay = format!(" {title} {req_text} ").to_lowercase();
    let nice_hay = format!(" {nice_text} ").to_lowercase();
    let split = |part: &str, other: Option<&str>| {
        let (mut has, mut lacks) = (vec![], vec![]);
        for (id, aliases, mine) in skills {
            let hit = |t: &str| aliases.iter().any(|a| has_word(t, a));
            if hit(part) && !other.is_some_and(hit) {
                if *mine {
                    has.push(id.clone());
                } else {
                    lacks.push(id.clone());
                }
            }
        }
        (has, lacks)
    };
    let (rh, rl) = split(&req_hay, None);
    let (nh, nl) = split(&nice_hay, Some(&req_hay));
    let basis = format!(
        "description: required has {rh:?}, lacks {rl:?}; nice has {nh:?}, lacks {nl:?} (section-aware text_fit)"
    );
    let sk = json!({"required": {"has": rh, "lacks": rl}, "nice": {"has": nh, "lacks": nl}});
    (sk, basis)
}

fn split_description_sections(desc: &str) -> (String, String) {
    let marks = section_marks(desc);
    let any_required = marks.iter().any(|(_, k)| *k == SectionKind::Required);
    let mut req = String::new();
    let mut nice = String::new();
    for i in 0..marks.len() {
        let start = marks[i].0;
        let end = if i + 1 < marks.len() { marks[i + 1].0 } else { desc.len() };
        let text = desc[start..end].trim();
        if text.is_empty() {
            continue;
        }
        match marks[i].1 {
            SectionKind::Required => {
                req.push_str(&strip_infra_sentences(text));
                req.push(' ');
            }
            SectionKind::Nice => {
                nice.push_str(text);
                nice.push(' ');
            }
            SectionKind::Skip => {}
            SectionKind::Intro => {
                if !any_required {
                    req.push_str(&strip_infra_sentences(text));
                    req.push(' ');
                }
            }
        }
    }
    (req, nice)
}

fn section_marks(desc: &str) -> Vec<(usize, SectionKind)> {
    let mut hits: Vec<(usize, usize, SectionKind)> = vec![];
    for (re, kind) in [
        (&*REQ_HEAD, SectionKind::Required),
        (&*REQ_HEAD_LINE, SectionKind::Required),
        (&*NICE_HEAD, SectionKind::Nice),
        (&*SKIP_HEAD, SectionKind::Skip),
    ] {
        for m in re.find_iter(desc) {
            hits.push((m.start(), m.end(), kind));
        }
    }
    const ABOUT_STOP: &[&str] =
        &["the", "this", "our", "your", "you", "a", "an", "role", "job", "position", "opportunity"];
    for cap in ABOUT_NAME.captures_iter(desc) {
        let word = cap.get(1).map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        if ABOUT_STOP.contains(&word.as_str()) {
            continue;
        }
        let m = cap.get(0).unwrap();
        hits.push((m.start(), m.end(), SectionKind::Skip));
    }
    hits.sort_by_key(|h| (h.0, std::cmp::Reverse(h.1)));
    let mut out = vec![(0, SectionKind::Intro)];
    let mut last = usize::MAX;
    for (start, _end, kind) in hits {
        if last != usize::MAX && start < last.saturating_add(3) {
            continue;
        }
        if start == 0 {
            out[0] = (0, kind);
        } else {
            out.push((start, kind));
        }
        last = start;
    }
    out
}

fn strip_infra_sentences(text: &str) -> String {
    INFRA_SENTENCE.replace_all(text, " ").into_owned()
}

fn skill_lists(sk: &Value) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let arr = |side: &str, key: &str| {
        sk[side][key].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
    };
    (arr("required", "has"), arr("required", "lacks"), arr("nice", "has"), arr("nice", "lacks"))
}

fn weighted_skills(
    req_has: &[String],
    req_lacks: &[String],
    nice_has: &[String],
    nice_lacks: &[String],
    max: f64,
    weights: &Value,
) -> (f64, String) {
    let w_req_c = f64_key(weights, &["skill_weights", "required_core"], 3.0);
    let w_nice_p = f64_key(weights, &["skill_weights", "nice_peripheral"], 0.5);
    let mut has_w = 0.0;
    let mut all_w = 0.0;
    let mut add = |ids: &[String], w: f64, possessed: bool| {
        for _id in ids {
            all_w += w;
            if possessed {
                has_w += w;
            }
        }
    };
    // Required skills in the JD are core. Lacked required skills are penalized separately
    // and excluded from this ratio so they are not counted twice.
    add(req_has, w_req_c, true);
    add(nice_has, w_nice_p, true);
    add(nice_lacks, w_nice_p, false);
    let ratio = if all_w > 0.0 { has_w / all_w } else { 0.0 };
    let pts = (max * ratio).round();
    let note = format!(
        "required has {}, lacks {}; nice has {}, lacks {} (required-section core weighted)",
        req_has.join(", "),
        req_lacks.join(", "),
        nice_has.join(", "),
        nice_lacks.join(", ")
    );
    (pts, note)
}

fn skill_penalties(req_lacks: &[String], weights: &Value, out: &mut Vec<(String, f64)>) {
    let core_p = f64_key(weights, &["penalties", "required_core"], 8.0);
    for id in req_lacks {
        out.push((format!("lacked required core {id}"), core_p));
    }
}

fn seniority_level(label: &str) -> Option<f64> {
    match label {
        "intern" => Some(0.0),
        "junior" => Some(1.0),
        "mid" => Some(2.0),
        "unspecified" => Some(2.5),
        "senior" => Some(3.0),
        "staff" => Some(4.0),
        "principal" => Some(5.0),
        "director" => Some(6.0),
        _ => None,
    }
}

fn years_to_seniority(years: f64) -> &'static str {
    if years < 2.0 {
        "junior"
    } else if years < 5.0 {
        "mid"
    } else if years < 10.0 {
        "senior"
    } else if years < 15.0 {
        "staff"
    } else {
        "principal"
    }
}

static RE_STAFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bstaff\b|\bL6\b").expect("staff"));
static RE_PRINCIPAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(principal|distinguished)\b|\bL7\b").expect("principal"));
static RE_DIRECTOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(director|vice president|vp|head of engineering|cto)\b").expect("director"));
static RE_SENIOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(senior|mid[- ]senior)\b|\bsr\.?(\s|$)|\bL5\b|\bIII\b|\bIV\b").expect("senior")
});
static RE_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\btech(?:nical)? lead\b|\blead (?:software |product |frontend |front-end |backend |full[- ]stack )?(?:engineer|developer|programmer)\b|\bengineering lead\b")
        .expect("lead")
});
static RE_INTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(intern|internship|apprentice)\b").expect("intern"));
static RE_JUNIOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bjunior\b|\bjr\.?(\s|$)|\b(entry[- ]level|early career|graduate)\b|\bL[123]\b").expect("junior")
});
static RE_MID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(mid[- ]level|midlevel|mid)\b|\bL4\b|\bII\b").expect("mid"));
static RE_ENG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(engineer|developer|programmer)\b").expect("eng"));
static RE_SENIORITY_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    const TOK: &str = r"(?:intern|junior|jr\.?|mid(?:[- ]level)?|senior|sr\.?|staff|principal|director)";
    Regex::new(&format!(r"(?i)\b({tok}(?:\s*/\s*{tok})+)\b", tok = TOK)).expect("seniority range")
});

fn normalize_seniority_token(raw: &str) -> Option<&'static str> {
    let s = raw.trim().trim_end_matches('.').to_lowercase().replace('-', " ");
    match s.as_str() {
        "intern" => Some("intern"),
        "junior" | "jr" => Some("junior"),
        "mid" | "mid level" => Some("mid"),
        "senior" | "sr" => Some("senior"),
        "staff" => Some("staff"),
        "principal" => Some("principal"),
        "director" => Some("director"),
        _ => None,
    }
}

/// Closest band to the profile; ties pick the more junior title.
fn closest_seniority_band(cands: &[&'static str], profile_label: &str) -> &'static str {
    let p = seniority_level(profile_label).unwrap_or(2.5);
    let mut best = cands[0];
    let mut best_delta = f64::MAX;
    for &c in cands {
        let lvl = seniority_level(c).unwrap_or(2.5);
        let delta = (lvl - p).abs();
        let best_lvl = seniority_level(best).unwrap_or(2.5);
        if delta < best_delta - 1e-9 || ((delta - best_delta).abs() < 1e-9 && lvl < best_lvl) {
            best = c;
            best_delta = delta;
        }
    }
    best
}

fn resolve_range_span(span: &str, profile_label: &str) -> Option<&'static str> {
    let mut bands: Vec<&'static str> = span.split('/').filter_map(normalize_seniority_token).collect();
    bands.dedup();
    (bands.len() >= 2).then(|| closest_seniority_band(&bands, profile_label))
}

/// Strip slash ranges and collect each range's profile-closest pick.
fn range_picks_and_remainder(title: &str, profile_label: &str) -> (String, Vec<&'static str>) {
    let mut picks = Vec::new();
    let mut stripped = String::new();
    let mut last = 0;
    for cap in RE_SENIORITY_RANGE.captures_iter(title) {
        let m = cap.get(0).expect("full match");
        stripped.push_str(&title[last..m.start()]);
        if let Some(span) = cap.get(1).and_then(|g| resolve_range_span(g.as_str(), profile_label)) {
            picks.push(span);
            stripped.push(' ');
        } else {
            stripped.push_str(&title[m.start()..m.end()]);
        }
        last = m.end();
    }
    stripped.push_str(&title[last..]);
    (stripped, picks)
}

fn highest_specified_seniority(labels: &[&'static str]) -> Option<&'static str> {
    labels.iter().copied().max_by(|a, b| {
        let al = seniority_level(a).unwrap_or(-1.0);
        let bl = seniority_level(b).unwrap_or(-1.0);
        al.partial_cmp(&bl).unwrap_or(std::cmp::Ordering::Equal)
    })
}

fn title_seniority_single(t: &str) -> Option<&'static str> {
    // Higher titles first so "Senior … Internal Tools" is not an intern.
    if RE_STAFF.is_match(t) {
        Some("staff")
    } else if RE_PRINCIPAL.is_match(t) {
        Some("principal")
    } else if RE_DIRECTOR.is_match(t) {
        Some("director")
    } else if RE_SENIOR.is_match(t) || RE_LEAD.is_match(t) {
        Some("senior")
    } else if RE_INTERN.is_match(t) {
        Some("intern")
    } else if RE_JUNIOR.is_match(t) {
        Some("junior")
    } else if RE_MID.is_match(t) {
        Some("mid")
    } else if RE_ENG.is_match(t) {
        Some("unspecified")
    } else {
        None
    }
}

/// Slash ranges ("Senior / Staff", "Staff/Principal") pick the band closest to the profile
/// (ties pick the more junior band). A higher standalone title elsewhere in the string wins
/// over that range pick, so "Principal Engineer (Senior/Staff level)" is principal.
fn title_seniority(title: &str, profile_label: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    let (remainder, mut labels) = range_picks_and_remainder(&t, profile_label);
    if let Some(standalone) = title_seniority_single(&remainder) {
        if standalone != "unspecified" || labels.is_empty() {
            labels.push(standalone);
        }
    }
    highest_specified_seniority(&labels)
}

fn min_years_required(text: &str) -> Option<f64> {
    static YEARS_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:at least|minimum(?: of)?)\s+(\d+)\s*\+?\s*years|(\d+)\s*\+\s*years|(\d+)\s+years\s+of\s+(?:experience|professional|relevant)")
            .expect("years regex")
    });
    let mut best: Option<f64> = None;
    for cap in YEARS_RE.captures_iter(text) {
        let n = cap.get(1).or(cap.get(2)).or(cap.get(3)).and_then(|m| m.as_str().parse::<f64>().ok());
        if let Some(n) = n {
            // bare "N years of experience" can appear in many places; keep the maximum stated floor
            best = Some(best.map_or(n, |b| b.max(n)));
        }
    }
    best
}

fn seniority_points(
    title: &str,
    description: &str,
    facts: &ProfileFacts,
    max: f64,
) -> (Option<f64>, String, bool, Option<f64>) {
    let profile_label = facts.seniority.clone().or_else(|| facts.years.map(years_to_seniority).map(str::to_string));
    let Some(profile_label) = profile_label else {
        return (None, "omitted: no profile seniority or years".into(), false, None);
    };
    let Some(p_lvl) = seniority_level(&profile_label) else {
        return (None, format!("omitted: unknown profile seniority {profile_label}"), false, None);
    };
    let Some(t_label) = title_seniority(title, &profile_label) else {
        return (None, "omitted: title has no engineering seniority signal".into(), false, None);
    };
    let t_lvl = seniority_level(t_label).unwrap_or(2.5);
    let delta = (p_lvl - t_lvl).abs();
    let pts = (max * (1.0 - (delta / SENIORITY_GAP).min(1.0))).round();
    let years = facts.years.map(|y| format!(", {y} years")).unwrap_or_default();
    let req_years = min_years_required(&format!("{title}\n{description}"));
    let note = format!("title {t_label} vs profile {profile_label}{years}; required years {req_years:?}");
    (Some(pts), note, true, Some(delta))
}

fn domain_rules() -> Vec<(&'static str, Vec<&'static str>, f64)> {
    vec![
        ("product", vec!["product engineer", "product engineering"], 2.0),
        ("fullstack", vec!["full-stack", "fullstack", "full stack"], 2.0),
        ("frontend", vec!["front-end", "frontend", "front end"], 2.0),
        ("agentic", vec!["forward deployed", "ai engineer", "agentic"], 2.0),
        ("devtools", vec!["developer tools", "devtools", " developer platform"], 2.0),
        (
            "health",
            vec![
                "healthcare",
                "health care",
                "digital health",
                "health-tech",
                "healthtech",
                "clinical",
                "medical device",
                "patient data",
            ],
            1.0,
        ),
        ("fintech", vec!["fintech", "payments", "banking"], 1.0),
        ("embedded", vec!["embedded", "firmware", "microcontroller", "rtos"], 3.0),
        ("data-science", vec!["data scientist", "data science", "machine learning engineer", "ml engineer"], 3.0),
    ]
}

/// Agentic domain phrases from the hiring-study fold. Whole words only, so "storage" is not RAG.
/// RAG and MCP match in any case; "Temporal" only capitalised, since lowercase "temporal" is ordinary prose.
fn agentic_phrase_hit(title: &str, description: &str) -> bool {
    #![deny(dead_code, unused)]
    static PHRASES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:agent execution infrastructure|durable execution|idempotent retr(?:y|ies)|production llm agents|rag|mcp|vercel ai sdk)\b",
        )
        .expect("static regex")
    });
    static TEMPORAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bTemporal\b").expect("static regex"));
    let text = format!("{title} {description}");
    PHRASES.is_match(&text) || TEMPORAL.is_match(&text)
}

fn posting_domains(title: &str, description: &str, ctx: &FitContext, family: Option<&str>) -> Vec<(String, f64)> {
    let hay = format!("{} {} {}", title, description, ctx.firm.as_deref().unwrap_or("")).to_lowercase();
    let mut out = vec![];
    for (name, pats, w) in domain_rules() {
        if pats.iter().any(|p| hay.contains(p)) {
            out.push((name.to_string(), w));
        }
    }
    if let Some(firm) = ctx.firm.as_deref() {
        let f = firm.to_lowercase();
        if has_word(&f, "health") && !out.iter().any(|(n, _)| n == "health") {
            out.push(("health".into(), 1.0));
        }
        if (has_word(&f, "bank") || has_word(&f, "pay")) && !out.iter().any(|(n, _)| n == "fintech") {
            out.push(("fintech".into(), 1.0));
        }
    }
    if agentic_phrase_hit(title, description) && !out.iter().any(|(n, _)| n == "agentic") {
        out.push(("agentic".into(), 2.0));
    }
    if out.is_empty() {
        if let Some(fam) = family {
            out.push((fam.to_string(), 2.0));
        }
    }
    out
}

fn infer_domains_from_skills(facts: &mut ProfileFacts, ids: &BTreeSet<String>) {
    if !facts.domains.is_empty() {
        return;
    }
    if ids.contains("skill:typescript") && ids.contains("skill:react") {
        facts.domains.insert("product".into());
        facts.domains.insert("frontend".into());
        facts.domains.insert("fullstack".into());
    }
    if ids.contains("niche:agentic-hitl") || ids.contains("skill:mcp") {
        facts.domains.insert("agentic".into());
    }
}

fn domain_points(
    title: &str,
    description: &str,
    ctx: &FitContext,
    facts: &ProfileFacts,
    family: Option<&str>,
    max: f64,
) -> (Option<f64>, String, bool) {
    let jd = posting_domains(title, description, ctx, family);
    if jd.is_empty() {
        return (None, "omitted: posting names no scoreable domain".into(), false);
    }
    if facts.domains.is_empty() {
        return (None, "omitted: no profile domains".into(), false);
    }
    let mut matched_w = 0.0;
    let mut total_w = 0.0;
    let mut matched = vec![];
    for (name, w) in &jd {
        total_w += *w;
        if facts.domains.contains(name) {
            matched_w += *w;
            matched.push(name.clone());
        }
    }
    let pts = if total_w > 0.0 { (max * matched_w / total_w).round() } else { 0.0 };
    let posting: Vec<&str> = jd.iter().map(|(n, _)| n.as_str()).collect();
    let note = format!("posting {}; matched {}", posting.join(", "), matched.join(", "));
    (Some(pts), note, true)
}

fn requirement_penalties(
    title: &str,
    description: &str,
    ctx: &FitContext,
    facts: &ProfileFacts,
    sen_delta: Option<f64>,
    weights: &Value,
    out: &mut Vec<(String, f64)>,
) {
    let hay = format!("{title}\n{description}").to_lowercase();
    let lang_p = f64_key(weights, &["penalties", "language"], 12.0);
    if swedish_required(&hay) && !facts.languages.is_empty() && !facts.languages.contains("swedish") {
        out.push(("swedish required".into(), lang_p));
    }
    let loc_p = f64_key(weights, &["penalties", "location"], 10.0);
    if onsite_mismatch(description, ctx, facts) {
        out.push(("on-site location does not match profile".into(), loc_p));
    }
    let clr_p = f64_key(weights, &["penalties", "clearance"], 15.0);
    if clearance_required(&hay) && facts.clearance == Some(false) {
        out.push(("clearance required".into(), clr_p));
    }
    let deg_p = f64_key(weights, &["penalties", "degree"], 8.0);
    if phd_required(&hay)
        && !facts.degrees.is_empty()
        && !facts.degrees.iter().any(|d| d.contains("phd") || d.contains("doctor"))
    {
        out.push(("phd required".into(), deg_p));
    }
    let years_p = f64_key(weights, &["penalties", "years"], 10.0);
    if let (Some(need), Some(have)) = (min_years_required(&hay), facts.years) {
        if have + 0.001 < need {
            out.push((format!("requires {need} years, profile has {have}"), years_p));
        }
    }
    let gap_p = f64_key(weights, &["penalties", "seniority_gap"], 15.0);
    if sen_delta.is_some_and(|d| d >= 2.0) {
        out.push(("seniority mismatch of two or more levels".into(), gap_p));
    }
}

fn has_requirement_signal(title: &str, description: &str, ctx: &FitContext, facts: &ProfileFacts) -> bool {
    let hay = format!("{title}\n{description}").to_lowercase();
    if swedish_required(&hay) && !facts.languages.is_empty() && !facts.languages.contains("swedish") {
        return true;
    }
    if clearance_required(&hay) && facts.clearance == Some(false) {
        return true;
    }
    if phd_required(&hay)
        && !facts.degrees.is_empty()
        && !facts.degrees.iter().any(|d| d.contains("phd") || d.contains("doctor"))
    {
        return true;
    }
    if onsite_mismatch(description, ctx, facts) {
        return true;
    }
    if let (Some(need), Some(have)) = (min_years_required(&hay), facts.years) {
        if have + 0.001 < need {
            return true;
        }
    }
    false
}

/// Byte-radius window around a regex match, snapped to char boundaries so å/ä/ö cannot panic.
fn char_window(s: &str, match_start: usize, match_end: usize, radius: usize) -> &str {
    let start = s.floor_char_boundary(match_start.saturating_sub(radius));
    let end = s.ceil_char_boundary(match_end.saturating_add(radius).min(s.len()));
    &s[start..end]
}

/// Sentence (`.`, `!`, `?`, or newline) that contains `[match_start, match_end)`.
fn sentence_containing(hay: &str, match_start: usize, match_end: usize) -> &str {
    let mut start = 0;
    for (i, c) in hay[..match_start].char_indices() {
        if matches!(c, '.' | '!' | '?' | '\n') {
            start = i + c.len_utf8();
        }
    }
    let mut end = hay.len();
    for (i, c) in hay[match_end..].char_indices() {
        if matches!(c, '.' | '!' | '?' | '\n') {
            end = match_end + i + c.len_utf8();
            break;
        }
    }
    hay[start..end].trim()
}

fn swedish_required(hay: &str) -> bool {
    let hay = normalize_quotes(hay);
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)swedish|svenska").expect("swedish"));
    for m in WORD.find_iter(&hay) {
        // Slice on char boundaries first so a multibyte character at a former
        // byte-radius edge cannot panic, then judge negation on this sentence.
        let _ = char_window(&hay, m.start(), m.end(), 48);
        let win = sentence_containing(&hay, m.start(), m.end());
        if swedish_window_negated(win) || swedish_window_nice(win) {
            continue;
        }
        return true;
    }
    false
}

fn swedish_window_negated(win: &str) -> bool {
    win.contains("no swedish")
        || win.contains("no svenska")
        || win.contains("not required")
        || win.contains("isn't required")
        || win.contains("isn’t required")
        || win.contains("is not required")
        || win.contains("without swedish")
        || win.contains("do not need")
        || win.contains("don't need")
        || win.contains("don’t need")
        || win.contains("do not have to")
        || win.contains("don't have to")
        || win.contains("don’t have to")
        || win.contains("need not")
        || win.contains("inte ett krav")
        || win.contains("inte krav")
        || win.contains("inget krav")
        || win.contains("behöver inte")
}

fn swedish_window_nice(win: &str) -> bool {
    win.contains("merit")
        || win.contains("meriterande")
        || win.contains("plus")
        || win.contains("nice to have")
        || win.contains("nice-to-have")
        || win.contains("bonus")
        || win.contains("advantage")
}

fn clearance_required(hay: &str) -> bool {
    hay.contains("security clearance") || hay.contains("nato secret") || hay.contains("must hold clearance")
}

fn phd_required(hay: &str) -> bool {
    hay.contains("phd required") || hay.contains("ph.d. required") || hay.contains("doctorate required")
}

fn onsite_mismatch(description: &str, ctx: &FitContext, facts: &ProfileFacts) -> bool {
    if ctx.remote == Some(true) {
        return false;
    }
    let text = format!("{} {}", description, ctx.location.as_deref().unwrap_or("")).to_lowercase();
    let onsite = ctx.remote == Some(false)
        || text.contains("on-site")
        || text.contains("onsite")
        || text.contains("on site")
        || text.contains("in-office")
        || text.contains("in office");
    if !onsite {
        return false;
    }
    let loc = ctx.location.as_deref().unwrap_or("").to_lowercase();
    if loc.is_empty() && facts.location.is_none() && facts.country.is_none() && facts.onsite_ok.is_empty() {
        return false;
    }
    if loc.is_empty() {
        return false;
    }
    let mut ok = facts.onsite_ok.clone();
    if let Some(l) = &facts.location {
        ok.push(l.to_lowercase());
    }
    if let Some(c) = &facts.country {
        ok.push(c.to_lowercase());
        if c == "SE" {
            ok.push("sweden".into());
            ok.push("stockholm".into());
        }
    }
    if ok.is_empty() {
        return false;
    }
    !ok.iter().any(|token| !token.is_empty() && loc.contains(token.as_str()))
}

fn component_json(score: Option<f64>, max: f64, note: &str, known: bool) -> Value {
    json!({"score": score, "max": max, "note": note, "known": known})
}

fn fmt_num(v: &Value) -> String {
    match v.as_f64() {
        Some(n) if n.fract() == 0.0 => format!("{}", n as i64),
        Some(n) => n.to_string(),
        None => v.to_string(),
    }
}

/// Markdown lines for PACK.md under the Known total (no heading).
pub fn components_markdown(fit: &TextFit) -> String {
    if fit.score.is_none() || fit.components.is_null() {
        return String::new();
    }
    let c = &fit.components;
    let line = |key: &str, label: &str| -> String {
        let n = &c[key];
        if n["known"] == false || n["score"].is_null() {
            format!("- {label}: omitted ({})\n", n["note"].as_str().unwrap_or("unknown"))
        } else {
            format!(
                "- {label}: {}/{} — {}\n",
                fmt_num(&n["score"]),
                fmt_num(&n["max"]),
                n["note"].as_str().unwrap_or("")
            )
        }
    };
    let mut s = line("skills", "Skills");
    s.push_str(&line("seniority", "Seniority"));
    s.push_str(&line("domain", "Domain"));
    let pens = c["penalties"].as_array();
    if pens.map(|a| a.is_empty()).unwrap_or(true) {
        s.push_str("- Penalties: none\n");
    } else {
        let bits: Vec<String> = pens
            .unwrap()
            .iter()
            .map(|p| format!("{} ({})", p["reason"].as_str().unwrap_or("?"), fmt_num(&p["amount"])))
            .collect();
        s.push_str(&format!("- Penalties: -{} — {}\n", fmt_num(&c["penalty_total"]), bits.join("; ")));
    }
    if c["confidence"] == "low" {
        s.push_str(&format!("- Confidence: low — {}\n", c["confidence_reason"].as_str().unwrap_or("title only")));
    }
    if c["title_only_capped"] == true {
        s.push_str(&format!(
            "- Title-only cap: {} (no scoreable skills in the description)\n",
            fmt_num(&c["title_only_cap"])
        ));
    }
    if let Some(total) = fit.score {
        s.push_str(&format!("- Total: {total} (skills + seniority + domain − penalties, clamped 0–100)\n"));
    }
    s
}

pub fn scores_file_entry(posting_id: &str, fit: &TextFit) -> Value {
    scores_file_entry_with_digest(posting_id, fit, None)
}

pub fn scores_file_entry_with_digest(posting_id: &str, fit: &TextFit, digest: Option<&str>) -> Value {
    json!({
        "note": "Generated by prepare from posting text plus the public profile and claims.",
        "scores": {
            posting_id: {
                "score": fit.score,
                "kind": fit.kind,
                "basis": fit.basis,
                "components": fit.components,
                "inputs_digest": digest,
            }
        }
    })
}

/// Stable fingerprint of the inputs that produced a generated score (not a cryptographic hash).
pub fn inputs_digest(parts: &[&str]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for (i, part) in parts.iter().enumerate() {
        h = fnv1a64(h, &(i as u64).to_le_bytes());
        h = fnv1a64(h, part.as_bytes());
        h = fnv1a64(h, &[0xff]);
    }
    format!("{h:016x}")
}

fn fnv1a64(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod swedish_window_tests {
    use super::*;

    #[test]
    fn swedish_window_does_not_panic_on_multibyte_at_every_offset() {
        for ch in ['å', 'ä', 'ö', 'Å', 'Ä', 'Ö'] {
            for pad in 0..=80 {
                let fill = ch.to_string().repeat(pad);
                let cases = [
                    format!("{fill}fluent swedish is required"),
                    format!("fluent swedish is required{fill}"),
                    format!("{fill}krav på svenska"),
                    format!("svenska är ett krav{fill}"),
                    format!("{}swedish{}", ch, fill),
                    format!("{}svenska{}", fill, ch),
                ];
                for hay in cases {
                    let _ = swedish_required(&hay);
                    let lower = hay.to_lowercase();
                    if let Some(at) = lower.find("swedish").or_else(|| lower.find("svenska")) {
                        let len = if lower[at..].starts_with("swedish") { "swedish".len() } else { "svenska".len() };
                        let _ = char_window(&lower, at, at + len, 48);
                    }
                }
            }
        }
    }
}
