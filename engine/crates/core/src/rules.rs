//! Hard-rules lane (det): five exact, explainable rules, then daily cap and same-firm guard. Pure.
use crate::sweep::{title_family, Posting};
use crate::time::parse_ts;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropReason {
    Ineligible,
    Closed,
    Stale,
    SameFirmReject,
    Duplicate,
    DailyCap,
    /// Already applied for this company and role. Detail is the dedupe reason.
    Dedupe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drop {
    pub posting_id: String,
    pub reason: DropReason,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub posting_id: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    pub survivors: Vec<Posting>,
    pub drops: Vec<Drop>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub max_age_days: i64,
    pub daily_cap: usize,
    pub max_active_per_firm: usize,
    pub reject_window_days: i64,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { max_age_days: 21, daily_cap: 3, max_active_per_firm: 1, reject_window_days: 90 }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct HistoryRow {
    pub firm: String,
    pub title: String,
    /// applied | in_flight | rejected
    pub outcome: String,
    pub at: String,
}

impl HistoryRow {
    fn active(&self) -> bool {
        matches!(self.outcome.as_str(), "applied" | "in_flight")
    }
}

/// Legal suffixes stripped from the end of a firm name. Whole tokens only, never the last token.
const FIRM_SUFFIXES: &[&str] = &[
    "ab",
    "aktiebolag",
    "inc",
    "incorporated",
    "ltd",
    "limited",
    "llc",
    "llp",
    "gmbh",
    "corp",
    "corporation",
    "co",
    "plc",
    "oy",
    "as",
    "asa",
    "sa",
    "ag",
    "bv",
    "aps",
    "publ",
];

/// Join "A/S" / "S.A." style splits so suffix matching sees `as` and `sa`.
fn collapse_single_letter_runs(toks: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    let mut run = String::new();
    for t in toks {
        if t.chars().count() == 1 && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            run.push_str(&t);
        } else {
            if !run.is_empty() {
                out.push(std::mem::take(&mut run));
            }
            out.push(t);
        }
    }
    if !run.is_empty() {
        out.push(run);
    }
    out
}

/// Firm identity across sources: "Acme Labs" (ledger) == "acme-labs" (job index slug).
/// Case, whitespace, punctuation, and trailing legal suffixes (AB, Inc, Ltd, …) are ignored.
/// Single-letter runs such as A/S or S.A. are joined before suffix stripping.
pub fn firm_key(f: &str) -> String {
    let toks: Vec<String> = f
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().flat_map(char::to_lowercase).collect())
        .collect();
    let mut toks = collapse_single_letter_runs(toks);
    while toks.len() > 1 && toks.last().is_some_and(|t| FIRM_SUFFIXES.contains(&t.as_str())) {
        toks.pop();
    }
    toks.concat()
}

/// Most recent rejection at this firm that still falls inside `window_days`.
pub fn latest_firm_reject<'a>(
    hist: &'a [HistoryRow],
    firm: &str,
    now: DateTime<Utc>,
    window_days: i64,
) -> Result<Option<&'a HistoryRow>, String> {
    let key = firm_key(firm);
    let mut latest: Option<(&'a HistoryRow, DateTime<Utc>)> = None;
    for h in hist.iter().filter(|h| h.outcome == "rejected" && firm_key(&h.firm) == key) {
        let at = parse_ts(&h.at)?;
        if latest.as_ref().is_none_or(|(_, t)| at > *t) {
            latest = Some((h, at));
        }
    }
    Ok(latest.filter(|(_, t)| (now - *t).num_days() <= window_days).map(|(h, _)| h))
}

pub fn apply_hard_rules(
    posts: &[Posting],
    prof: &Profile,
    hist: &[HistoryRow],
    clock: &str,
) -> Result<Outcome, String> {
    let now = parse_ts(clock)?;
    let mut out = Outcome::default();
    let mut active: BTreeMap<String, usize> = BTreeMap::new();
    for h in hist.iter().filter(|h| h.active()) {
        *active.entry(firm_key(&h.firm)).or_default() += 1;
    }
    let mut ok: Vec<(i64, &Posting)> = vec![];
    for p in posts {
        let firm = firm_key(&p.firm);
        let fam = title_family(&p.title);
        let same_family = |h: &&HistoryRow| firm_key(&h.firm) == firm && title_family(&h.title) == fam;
        let pubd = p.published_at.as_deref().map(parse_ts).transpose()?;
        let rejected = latest_firm_reject(hist, &p.firm, now, prof.reject_window_days)?;
        let drop = if p.work_permit.as_deref() == Some("no") {
            Some((DropReason::Ineligible, format!("work_permit=no for {}", p.country.as_deref().unwrap_or("?"))))
        } else if !p.open {
            Some((DropReason::Closed, "open=false at last sweep".into()))
        } else if pubd.is_none_or(|t| (now - t).num_days() > prof.max_age_days) {
            Some((DropReason::Stale, format!("published_at older than {}d", prof.max_age_days)))
        } else if let Some(h) = rejected {
            let day = h.at.get(..10).unwrap_or(&h.at);
            Some((
                DropReason::SameFirmReject,
                format!("rejected {} on {day} within {}d", h.title, prof.reject_window_days),
            ))
        } else if hist.iter().filter(same_family).any(HistoryRow::active) {
            Some((DropReason::Duplicate, "already applied/in flight for firm+title family".into()))
        } else {
            None
        };
        match (drop, pubd) {
            (Some((reason, detail)), _) => out.drops.push(Drop { posting_id: p.posting_id.clone(), reason, detail }),
            (None, Some(t)) => ok.push((t.timestamp(), p)),
            (None, None) => unreachable!("stale rule drops postings without published_at"),
        }
    }
    ok.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.posting_id.cmp(&b.1.posting_id)));
    for (_, p) in ok {
        let firm = firm_key(&p.firm);
        let n = active.entry(firm).or_default();
        let id = p.posting_id.clone();
        if *n >= prof.max_active_per_firm {
            let detail = "same-firm guard: active apply exists".into();
            out.drops.push(Drop { posting_id: id, reason: DropReason::Duplicate, detail });
        } else if out.survivors.len() >= prof.daily_cap {
            out.drops.push(Drop {
                posting_id: id,
                reason: DropReason::DailyCap,
                detail: format!("cap={}", prof.daily_cap),
            });
        } else {
            *n += 1;
            out.survivors.push(p.clone());
        }
    }
    out.notes = out
        .survivors
        .iter()
        .filter(|p| p.work_permit.as_deref() == Some("unknown"))
        .map(|p| Note { posting_id: p.posting_id.clone(), note: "eligibility unknown".into() })
        .collect();
    Ok(out)
}
