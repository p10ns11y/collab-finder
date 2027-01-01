//! Det shortlist ranker: known scores first (high to low), then unknown scores by freshness, then id.
//! Scores are labelled by kind (e.g. "rubric_estimate"); a null score is never guessed.
use crate::sweep::Posting;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ranked {
    pub posting_id: String,
    pub firm: String,
    pub title: String,
    pub url: String,
    pub score: Option<f64>,
    pub score_kind: String,
}

/// `scores` = {"scores": {posting_id: {"score": n|null, "kind": str}}}. Postings missing from it rank as unknown.
pub fn rank_shortlist(posts: &[Posting], scores: &Value, n: usize) -> Result<Vec<Ranked>, String> {
    let table = scores["scores"].as_object().ok_or("scores: scores{} missing")?;
    let mut rows: Vec<(Ranked, &str)> = posts
        .iter()
        .map(|p| {
            let s = table.get(&p.posting_id);
            let score = s.and_then(|s| s["score"].as_f64());
            let kind = s.and_then(|s| s["kind"].as_str()).unwrap_or("unknown").to_string();
            let r = Ranked {
                posting_id: p.posting_id.clone(),
                firm: p.firm.clone(),
                title: p.title.clone(),
                url: p.url.clone(),
                score,
                score_kind: if score.is_some() { kind } else { "unknown".into() },
            };
            (r, p.published_at.as_deref().unwrap_or(""))
        })
        .collect();
    rows.sort_by(|(a, pa), (b, pb)| {
        let by_score = match (a.score, b.score) {
            (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(Ordering::Equal),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => pb.cmp(pa),
        };
        by_score.then_with(|| a.posting_id.cmp(&b.posting_id))
    });
    Ok(rows.into_iter().take(n).map(|(r, _)| r).collect())
}

/// How many distinct ids of `got` appear in `want`.
pub fn overlap(got: &[String], want: &[String]) -> usize {
    let mut seen: Vec<&String> = got.iter().filter(|g| want.contains(g)).collect();
    seen.sort();
    seen.dedup();
    seen.len()
}
