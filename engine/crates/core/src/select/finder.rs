//! Opportunity Finder: fixture profile in, ranked shortlist with score, why and main gaps out.
//! Never submits. A live-board run is optional and must be labelled by the caller.
use super::ranking_quality::{self, FixtureSet, ScoredRow};
use super::text_fit::{self, FitContext, ProfileFacts, TextFit};
use crate::sweep::Posting;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const REPORT_SCHEMA: &str = "kanithanj.finder.report/1";
pub const SOURCE_FIXTURE: &str = "fixture";
pub const SOURCE_LIVE: &str = "live-board";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinderRow {
    pub id: String,
    pub title: String,
    pub firm: String,
    pub url: String,
    pub score: Option<f64>,
    pub why: String,
    pub gaps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinderReport {
    pub schema: String,
    /// "fixture" (bundled, offline) or "live-board" (labelled; never fetched by this command).
    pub source: String,
    pub profile: String,
    pub n: usize,
    pub rows: Vec<FinderRow>,
}

impl FinderReport {
    pub fn render(&self) -> String {
        let mut s = String::new();
        s.push_str("Opportunity Finder — fixture profile only, offline, never submits.\n");
        s.push_str(&format!("source: {}  profile: {}  n={}\n", self.source, self.profile, self.n));
        if self.source == SOURCE_LIVE {
            s.push_str("labelled live-board run: scores come from a local postings file, not a bundled fixture.\n");
        }
        for (i, row) in self.rows.iter().enumerate() {
            let score = row.score.map(|n| format!("{n:.0}")).unwrap_or_else(|| "unknown".into());
            s.push_str(&format!("\n{}. {} — {}   {score}\n", i + 1, row.title, row.firm));
            s.push_str(&format!("   why: {}\n", row.why));
            if row.gaps.is_empty() {
                s.push_str("   gaps: none\n");
            } else {
                s.push_str(&format!("   gaps: {}\n", row.gaps.join("; ")));
            }
        }
        s
    }
}

/// Main gaps: required skills the profile lacks, plus scored penalties.
pub fn gaps(fit: &TextFit) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(lacks) = fit.skills["required"]["lacks"].as_array() {
        for id in lacks.iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()) {
            out.push(format!("required skill missing: {id}"));
        }
    }
    if let Some(pens) = fit.components["penalties"].as_array() {
        for p in pens {
            if let Some(reason) = p["reason"].as_str() {
                if reason.is_empty() {
                    continue;
                }
                let already = out.iter().any(|g| {
                    g == reason || g.strip_prefix("required skill missing: ").is_some_and(|id| reason.contains(id))
                });
                if !already {
                    out.push(reason.to_string());
                }
            }
        }
    }
    out
}

pub fn from_fixture_set(set: &FixtureSet, source: &str) -> FinderReport {
    let report = ranking_quality::evaluate(set);
    let mut rows = Vec::new();
    for scored in &report.rows {
        let posting = set.postings.get(&scored.id).expect("evaluated from the same set");
        let row = score_posting(set, posting, Some(scored));
        rows.push(row);
    }
    rows.sort_by(|a, b| match (a.score, b.score) {
        (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.id.cmp(&b.id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.id.cmp(&b.id),
    });
    FinderReport {
        schema: REPORT_SCHEMA.into(),
        source: source.into(),
        profile: "eval/ranking-quality fixture profile (invented persona, not a real CV)".into(),
        n: rows.len(),
        rows,
    }
}

fn score_posting(set: &FixtureSet, p: &Posting, scored: Option<&ScoredRow>) -> FinderRow {
    let ctx = FitContext {
        location: p.location.clone(),
        remote: p.remote,
        firm: Some(p.firm.clone()),
        facts: set.facts.clone(),
    };
    let fit = text_fit::compute_with(
        &p.title,
        p.description.as_deref(),
        Some(&set.profile_jsonl),
        Some(&set.claims),
        &set.weights,
        &ctx,
    );
    let (score, why, gap_list, band) = match (scored, fit) {
        (Some(row), Ok(fit)) => (row.score, row.why.clone(), gaps(&fit), Some(row.band.clone())),
        (Some(row), Err(_)) => (row.score, row.why.clone(), Vec::new(), Some(row.band.clone())),
        (None, Ok(fit)) => (fit.score, ranking_quality::why_line(&fit), gaps(&fit), None),
        (None, Err(e)) => (None, format!("score unknown — compute failed: {e}"), Vec::new(), None),
    };
    FinderRow {
        id: p.posting_id.clone(),
        title: p.title.clone(),
        firm: p.firm.clone(),
        url: p.url.clone(),
        score,
        why,
        gaps: gap_list,
        band,
    }
}

pub fn run_dir(dir: &Path, live: bool) -> Result<FinderReport, String> {
    if live {
        return Err(
            "Live-board run is optional and must be labelled. Pass a local --postings file with --live; this command never fetches a board and never submits."
                .into(),
        );
    }
    let set = ranking_quality::load_set(dir)?;
    Ok(from_fixture_set(&set, SOURCE_FIXTURE))
}

pub fn run_postings(
    dir: &Path,
    postings: &[Posting],
    facts: ProfileFacts,
    source: &str,
) -> Result<FinderReport, String> {
    let mut set = ranking_quality::load_set(dir)?;
    set.facts = facts;
    set.postings = postings.iter().map(|p| (p.posting_id.clone(), p.clone())).collect();
    // Labels may not cover live postings; score without band when missing.
    let mut rows = Vec::new();
    for p in postings {
        rows.push(score_posting(&set, p, None));
    }
    rows.sort_by(|a, b| match (a.score, b.score) {
        (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.id.cmp(&b.id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.id.cmp(&b.id),
    });
    Ok(FinderReport {
        schema: REPORT_SCHEMA.into(),
        source: source.into(),
        profile: "local profile plus labelled live-board postings (not fetched here)".into(),
        n: rows.len(),
        rows,
    })
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn gaps_list_required_lacks_and_penalties() {
        let fit = TextFit {
            score: Some(66.0),
            role_fit: Some(1.0),
            kind: "text_fit".into(),
            family: None,
            basis: String::new(),
            skills: serde_json::json!({"required":{"has":["skill:react"],"lacks":["vocab:node"]},"nice":{"has":[],"lacks":[]}}),
            unknown_reason: None,
            components: serde_json::json!({"penalties":[{"reason":"on-site location does not match profile","amount":10}]}),
        };
        let g = gaps(&fit);
        assert_eq!(g, vec!["required skill missing: vocab:node", "on-site location does not match profile"]);
    }
}
