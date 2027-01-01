//! Matching (session 4): each posting requirement against the verified profile, with an explanation per item.
//! Evidence weights: proven 1.0, implied 0.6, declared 0.4. `check` claims are shown but score 0.
//! A missing required skill lowers the score but never excludes the posting.
//! Each named skill is in one of three states: `confirmed` (a verified claim covers it and it scores),
//! `unconfirmed` (found in a source but not yet confirmed by you: "needs your yes", scores 0), or
//! `not_found` (no claim at all). Only `not_found` is ever called missing.
use crate::posting::{Class, Parsed};
use serde::Serialize;

/// Canonical skills with aliases (lowercase, matched on word boundaries). Short ambiguous names need context.
pub const VOCAB: &[(&str, &[&str])] = &[
    ("TypeScript", &["typescript", "ts"]),
    ("JavaScript", &["javascript", "js", "ecmascript"]),
    ("React", &["react", "react.js", "reactjs"]),
    ("Next.js", &["next.js", "nextjs"]),
    ("Node.js", &["node.js", "nodejs", "node"]),
    ("Vue", &["vue", "vue.js"]),
    ("Svelte", &["svelte", "sveltekit"]),
    ("Rust", &["rust"]),
    ("Go", &["golang", "go,", "go/", "(go)", "in go", "go and", "go or"]),
    ("Python", &["python"]),
    ("Java", &["java"]),
    ("Kotlin", &["kotlin"]),
    ("Swift", &["swift ", "swiftui"]),
    ("C++", &["c++"]),
    ("C#", &["c#", ".net"]),
    ("Ruby", &["ruby", "rails"]),
    ("Elixir", &["elixir"]),
    ("Scala", &["scala"]),
    ("GraphQL", &["graphql"]),
    ("PostgreSQL", &["postgres", "postgresql"]),
    ("SQL", &["sql"]),
    ("Kubernetes", &["kubernetes", "k8s"]),
    ("Docker", &["docker", "containers"]),
    ("AWS", &["aws", "amazon web services"]),
    ("GCP", &["gcp", "google cloud"]),
    ("Terraform", &["terraform"]),
    ("Kafka", &["kafka"]),
    ("Redis", &["redis"]),
    ("XState", &["xstate", "state machines", "statecharts"]),
    ("Accessibility", &["accessibility", "a11y", "wcag"]),
    ("Design systems", &["design system", "design systems"]),
    ("CSS", &["css", "tailwind"]),
    ("LLM", &["llm", "llms", "large language model"]),
    ("Agents", &["agentic", "agents", "ai agents", "agent"]),
    ("MCP", &["mcp", "model context protocol"]),
    ("Testing", &["testing", "test automation", "unit tests"]),
    ("CI/CD", &["ci/cd", "continuous integration", "continuous delivery"]),
    ("Distributed systems", &["distributed systems"]),
    ("Machine learning", &["machine learning", "ml"]),
    ("WebGL", &["webgl", "three.js", "webgpu"]),
];

/// (from, to, weight): knowing `from` implies `to` at a lower weight.
pub const IMPLIES: &[(&str, &str)] = &[
    ("Next.js", "React"),
    ("React", "JavaScript"),
    ("TypeScript", "JavaScript"),
    ("PostgreSQL", "SQL"),
    ("Kubernetes", "Docker"),
    ("Svelte", "JavaScript"),
    ("Vue", "JavaScript"),
];

pub fn tier_weight(t: &str) -> f64 {
    match t {
        "proven" => 1.0,
        "implied" => 0.6,
        "declared" => 0.4,
        _ => 0.0,
    }
}

/// Skills named in a text, by canonical name, in vocabulary order.
pub fn skills_in(text: &str) -> Vec<&'static str> {
    let l = format!(" {} ", text.to_lowercase());
    VOCAB
        .iter()
        .filter(|(_, al)| {
            al.iter().any(|a| {
                l.match_indices(a).any(|(i, _)| {
                    let before = l[..i].chars().next_back().unwrap_or(' ');
                    let rest = &l[i + a.len()..];
                    let after = rest.chars().next().unwrap_or(' ');
                    let edge = |c: char| !c.is_alphanumeric() && c != '+' && c != '#' && c != '.';
                    // A full stop ends a word ("Vue or React."), but "react.js" / "node.js" stay one name.
                    let stop = after == '.' && !rest.chars().nth(1).is_some_and(char::is_alphanumeric);
                    (edge(before) || !a.chars().next().is_some_and(char::is_alphanumeric))
                        && (edge(after) || stop || !a.chars().last().is_some_and(char::is_alphanumeric))
                })
            })
        })
        .map(|(n, _)| *n)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fact {
    pub skill: String,
    pub tier: String,
    pub claim: String,
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Profile {
    pub facts: Vec<Fact>,
    pub months: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cover {
    pub skill: String,
    /// The claim that covers it, if any.
    pub claim: Option<String>,
    pub tier: String,
    pub points: f64,
    /// Present but not verified yet: shown, scores 0.
    pub unverified: Option<String>,
    /// confirmed | unconfirmed | not_found
    pub state: &'static str,
    /// Not found, but named as an alternative to a skill that was found ("Vue or React"): not missing.
    pub alternative: bool,
}

/// A skill found in a source but not confirmed yet, with the claim that one `y` would verify.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unconfirmed {
    pub skill: String,
    pub claim: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReqMatch {
    pub text: String,
    pub class: Class,
    pub covers: Vec<Cover>,
    pub years: Option<u32>,
    pub years_ok: Option<bool>,
    /// covered / partial / needs_yes (nothing scores yet, but every named skill was found unconfirmed) /
    /// missing (something named was not found at all, nothing scores) / unscored (no known skill or years in it)
    pub status: &'static str,
    pub points: f64,
    /// What this item names that was not found in any source (skills, or "N+ years" when short).
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Match {
    pub items: Vec<ReqMatch>,
    pub required_coverage: Option<f64>,
    pub nice_coverage: Option<f64>,
    /// 0..1: required coverage first (0.8), nice-to-have second (0.2).
    pub skill_match: f64,
    /// Required skills (and years) not found in any source. Found-but-unconfirmed skills are never listed here.
    pub missing: Vec<String>,
    /// Skills found in a source but waiting for your yes (required first, then nice-to-have), deduped by skill.
    pub unconfirmed: Vec<Unconfirmed>,
}

impl Cover {
    fn finish(mut self) -> Self {
        self.state = if self.points > 0.0 {
            "confirmed"
        } else if self.unverified.is_some() {
            "unconfirmed"
        } else {
            "not_found"
        };
        self
    }
}

fn best(p: &Profile, skill: &str) -> Cover {
    let mut c = Cover {
        skill: skill.into(),
        claim: None,
        tier: "missing".into(),
        points: 0.0,
        unverified: None,
        state: "",
        alternative: false,
    };
    // A direct unconfirmed claim is the one to show; an implied one (TypeScript found -> JavaScript) only if none.
    let mut implied_unverified: Option<String> = None;
    for f in &p.facts {
        let (tier, direct) = if f.skill.eq_ignore_ascii_case(skill) {
            (f.tier.clone(), true)
        } else if IMPLIES.iter().any(|(a, b)| a.eq_ignore_ascii_case(&f.skill) && *b == skill) {
            ("implied".to_string(), false)
        } else {
            continue;
        };
        if f.status != "verified" {
            if f.status == "check" {
                if direct && c.unverified.is_none() {
                    c.unverified = Some(f.claim.clone());
                } else if !direct && implied_unverified.is_none() {
                    implied_unverified = Some(f.claim.clone());
                }
            }
            continue;
        }
        let w = tier_weight(&tier);
        if w > c.points {
            c = Cover {
                skill: skill.into(),
                claim: Some(f.claim.clone()),
                tier,
                points: w,
                unverified: c.unverified,
                state: "",
                alternative: false,
            };
        }
    }
    if c.unverified.is_none() {
        c.unverified = implied_unverified;
    }
    c.finish()
}

/// Group an item's skills into slots: each skill is its own slot, except skills named as alternatives in one
/// clause ("either Vue or React", "Go or Kotlin"), which share a slot met by the best of them.
/// "TypeScript, Node.js, and either Vue or React" -> [TypeScript], [Node.js], [Vue, React].
pub fn slots(text: &str, skills: &[&'static str]) -> Vec<Vec<usize>> {
    let l = text.to_lowercase();
    let clauses: Vec<&str> = l.split([',', ';']).flat_map(|c| c.split(" and ")).collect();
    let mut out: Vec<Vec<usize>> = vec![];
    let mut clause_slot: Vec<(usize, usize)> = vec![]; // (clause, slot) for "or" clauses
    for (i, sk) in skills.iter().enumerate() {
        let clause = clauses.iter().position(|c| skills_in(c).contains(sk));
        let alt = clause.filter(|&c| clauses[c].contains(" or ") && skills_in(clauses[c]).len() > 1);
        match alt.and_then(|c| clause_slot.iter().find(|(x, _)| *x == c).map(|(_, s)| *s)) {
            Some(slot) => out[slot].push(i),
            None => {
                if let Some(c) = alt {
                    clause_slot.push((c, out.len()));
                }
                out.push(vec![i]);
            }
        }
    }
    out
}

pub fn match_posting(parsed: &Parsed, p: &Profile) -> Match {
    let mut items = vec![];
    for r in &parsed.requirements {
        let names = skills_in(&r.text);
        let mut covers: Vec<Cover> = names.iter().map(|s| best(p, s)).collect();
        let years_ok = r.years.map(|y| p.months >= y * 12);
        let mut parts: Vec<f64> = vec![];
        let mut missing: Vec<String> = vec![];
        let mut not_found = false;
        for slot in slots(&r.text, &names) {
            let cs: Vec<&Cover> = slot.iter().map(|&i| &covers[i]).collect();
            parts.push(cs.iter().map(|c| c.points).fold(0.0, f64::max));
            // A slot is missing only when nothing in it was found at all (confirmed or waiting for your yes).
            if cs.iter().all(|c| c.state == "not_found") {
                not_found = true;
                missing.extend(cs.iter().map(|c| c.skill.clone()));
            } else {
                for &i in &slot {
                    covers[i].alternative = slot.len() > 1 && covers[i].state == "not_found";
                }
            }
        }
        if let Some(ok) = years_ok {
            parts.push(if ok { 1.0 } else { 0.0 });
            if !ok {
                not_found = true;
                missing.push(format!("{}+ years", r.years.unwrap_or(0)));
            }
        }
        let points = if parts.is_empty() { 0.0 } else { parts.iter().sum::<f64>() / parts.len() as f64 };
        let status = if parts.is_empty() {
            "unscored"
        } else if points >= 0.999 {
            "covered"
        } else if points > 0.0 {
            "partial"
        } else if !not_found {
            "needs_yes"
        } else {
            "missing"
        };
        items.push(ReqMatch {
            text: r.text.clone(),
            class: r.class,
            covers,
            years: r.years,
            years_ok,
            status,
            points,
            missing,
        });
    }
    let cov = |pred: &dyn Fn(Class) -> bool| {
        let s: Vec<f64> = items.iter().filter(|i| pred(i.class) && i.status != "unscored").map(|i| i.points).collect();
        (!s.is_empty()).then(|| s.iter().sum::<f64>() / s.len() as f64)
    };
    let required_coverage = cov(&|c| c != Class::Nice);
    let nice_coverage = cov(&|c| c == Class::Nice);
    let skill_match = match (required_coverage, nice_coverage) {
        (Some(r), Some(n)) => 0.8 * r + 0.2 * n,
        (Some(r), None) => r,
        (None, Some(n)) => 0.5 * n,
        (None, None) => 0.0,
    };
    let mut missing: Vec<String> = vec![];
    for m in items.iter().filter(|i| i.class != Class::Nice).flat_map(|i| &i.missing) {
        if !missing.contains(m) {
            missing.push(m.clone());
        }
    }
    let mut unconfirmed: Vec<Unconfirmed> = vec![];
    let order = items.iter().filter(|i| i.class != Class::Nice).chain(items.iter().filter(|i| i.class == Class::Nice));
    for i in order {
        for c in i.covers.iter().filter(|c| c.state == "unconfirmed") {
            if !unconfirmed.iter().any(|u| u.skill == c.skill) {
                if let Some(claim) = &c.unverified {
                    unconfirmed.push(Unconfirmed { skill: c.skill.clone(), claim: claim.clone() });
                }
            }
        }
    }
    Match {
        items,
        required_coverage,
        nice_coverage,
        skill_match: (skill_match * 1000.0).round() / 1000.0,
        missing,
        unconfirmed,
    }
}
