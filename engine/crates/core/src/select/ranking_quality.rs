//! Frozen ranking-quality check: held-out bands vs text_fit, pairwise accuracy, hash gate.
//! Labels are committed before scores are computed; this module only reads them.
use super::text_fit::{self, components_markdown, default_weights, FitContext, ProfileFacts, TextFit};
use crate::sweep::Posting;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const LABELS_SCHEMA: &str = "kanithanj.ranking_quality.labels/1";
pub const REPORT_SCHEMA: &str = "kanithanj.ranking_quality.report/1";

/// Higher number is a better expected fit. Unknown bands return None.
pub fn band_rank(band: &str) -> Option<u8> {
    match band {
        "strong" => Some(3),
        "mid" => Some(2),
        "weak" => Some(1),
        "off-role" => Some(0),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelRow {
    pub id: String,
    pub band: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_expected: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelsFile {
    pub schema: String,
    pub roles: Vec<LabelRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredRow {
    pub id: String,
    pub band: String,
    pub title: String,
    pub firm: String,
    pub score: Option<f64>,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inversion {
    pub higher_band_id: String,
    pub higher_band: String,
    pub higher_score: Option<f64>,
    pub lower_band_id: String,
    pub lower_band: String,
    pub lower_score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub schema: String,
    pub labels_sha256: String,
    pub labels_sha256_ok: bool,
    pub n_roles: usize,
    pub n_pairs: usize,
    pub correct_pairs: usize,
    pub pairwise_accuracy: f64,
    pub inversions: Vec<Inversion>,
    pub missing_score_or_why: Vec<String>,
    pub rows: Vec<ScoredRow>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.labels_sha256_ok && self.inversions.is_empty() && self.missing_score_or_why.is_empty()
    }

    pub fn render(&self) -> String {
        let mut s = String::new();
        let acc = if self.n_pairs == 0 { "n/a".into() } else { format!("{:.3}", self.pairwise_accuracy) };
        s.push_str(&format!(
            "ranking-quality: pairwise accuracy {}/{} ({acc}), n={} pairs, {} roles\n",
            self.correct_pairs, self.n_pairs, self.n_pairs, self.n_roles
        ));
        let hash_note = if self.labels_sha256_ok { "ok" } else { "MISMATCH" };
        s.push_str(&format!("labels sha256: {} ({hash_note})\n", self.labels_sha256));
        if !self.missing_score_or_why.is_empty() {
            s.push_str("missing score or why:\n");
            for id in &self.missing_score_or_why {
                s.push_str(&format!("  {id}\n"));
            }
        }
        if !self.inversions.is_empty() {
            s.push_str("inversions:\n");
            for inv in &self.inversions {
                s.push_str(&format!(
                    "  {} ({}) {:?} should beat {} ({}) {:?}\n",
                    inv.higher_band_id,
                    inv.higher_band,
                    inv.higher_score,
                    inv.lower_band_id,
                    inv.lower_band,
                    inv.lower_score
                ));
            }
        }
        s.push_str("rows (high score first):\n");
        for row in &self.rows {
            let score = row.score.map(|n| format!("{n:>5.0}")).unwrap_or_else(|| "    ?".into());
            s.push_str(&format!("  {score}  {:8}  {} — {}\n", row.band, row.id, row.title));
            s.push_str(&format!("           {}\n", row.why));
        }
        s
    }
}

/// Compact one-line why: numeric score plus the component breakdown, or the unknown reason.
pub fn why_line(fit: &TextFit) -> String {
    match fit.score {
        Some(score) => {
            let md = components_markdown(fit);
            let bits: Vec<&str> = md
                .lines()
                .filter(|l| l.starts_with("- "))
                .filter(|l| !l.starts_with("- Total:"))
                .map(|l| l.trim_start_matches("- ").trim())
                .collect();
            if bits.is_empty() {
                format!("score {score} (text_fit) — {}", fit.basis)
            } else {
                format!("score {score} (text_fit) — {}", bits.join("; "))
            }
        }
        None => format!("score unknown — {}", fit.unknown_reason.as_deref().unwrap_or("no reason")),
    }
}

/// Canonical bytes hashed into `labels.sha256`: compact JSON `{"roles":[{"id","band"},...]}` sorted by id, plus newline.
pub fn canonical_labels_bytes(roles: &[LabelRow]) -> String {
    let mut rows: Vec<&LabelRow> = roles.iter().collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut s = String::from("{\"roles\":[");
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"id\":\"");
        s.push_str(&escape_json(&r.id));
        s.push_str("\",\"band\":\"");
        s.push_str(&escape_json(&r.band));
        s.push_str("\"}");
    }
    s.push_str("]}\n");
    s
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn labels_sha256(roles: &[LabelRow]) -> String {
    hex_sha256(canonical_labels_bytes(roles).as_bytes())
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub struct FixtureSet {
    pub dir: PathBuf,
    pub labels: LabelsFile,
    pub expected_sha256: String,
    pub profile_jsonl: String,
    pub claims: String,
    pub facts: ProfileFacts,
    pub postings: BTreeMap<String, Posting>,
    pub weights: Value,
}

pub fn load_set(dir: &Path) -> Result<FixtureSet, String> {
    let labels_path = dir.join("labels.json");
    let labels: LabelsFile = read_json(&labels_path)?;
    if labels.schema != LABELS_SCHEMA {
        return Err(format!("{}: expected schema {LABELS_SCHEMA}, got {}", labels_path.display(), labels.schema));
    }
    if labels.roles.is_empty() {
        return Err(format!("{}: no roles", labels_path.display()));
    }
    let mut seen = BTreeMap::new();
    for row in &labels.roles {
        if band_rank(&row.band).is_none() {
            return Err(format!("{}: unknown band {:?}", row.id, row.band));
        }
        if seen.insert(&row.id, ()).is_some() {
            return Err(format!("{}: duplicate id {}", labels_path.display(), row.id));
        }
    }
    let expected_sha256 = read_trimmed(&dir.join("labels.sha256"))?;
    let profile_jsonl = read_to_string(&dir.join("profile.public.jsonl"))?;
    let claims = read_to_string(&dir.join("cv-claims.md"))?;
    let facts = ProfileFacts::from_value(&read_json::<Value>(&dir.join("profile.facts.json"))?);
    let roles_dir = dir.join("roles");
    let mut postings = BTreeMap::new();
    for row in &labels.roles {
        let p: Posting = read_json(&roles_dir.join(format!("{}.json", row.id)))?;
        if p.posting_id != row.id {
            return Err(format!("roles/{}.json posting_id {} does not match label id", row.id, p.posting_id));
        }
        postings.insert(row.id.clone(), p);
    }
    Ok(FixtureSet {
        dir: dir.to_path_buf(),
        labels,
        expected_sha256,
        profile_jsonl,
        claims,
        facts,
        postings,
        weights: default_weights(),
    })
}

pub fn pairwise(rows: &[ScoredRow]) -> (usize, usize, Vec<Inversion>) {
    let mut inversions = Vec::new();
    let mut n_pairs = 0usize;
    let mut correct_pairs = 0usize;
    for (i, a) in rows.iter().enumerate() {
        for b in rows.iter().skip(i + 1) {
            let Some(ra) = band_rank(&a.band) else { continue };
            let Some(rb) = band_rank(&b.band) else { continue };
            if ra == rb {
                continue;
            }
            n_pairs += 1;
            let (higher, lower) = if ra > rb { (a, b) } else { (b, a) };
            let ordered = matches!((higher.score, lower.score), (Some(hs), Some(ls)) if hs > ls);
            if ordered {
                correct_pairs += 1;
            } else {
                inversions.push(Inversion {
                    higher_band_id: higher.id.clone(),
                    higher_band: higher.band.clone(),
                    higher_score: higher.score,
                    lower_band_id: lower.id.clone(),
                    lower_band: lower.band.clone(),
                    lower_score: lower.score,
                });
            }
        }
    }
    (n_pairs, correct_pairs, inversions)
}

pub fn evaluate(set: &FixtureSet) -> Report {
    let computed = labels_sha256(&set.labels.roles);
    let labels_sha256_ok = computed == set.expected_sha256;
    let mut rows = Vec::new();
    let mut missing_score_or_why = Vec::new();
    for label in &set.labels.roles {
        let p = set.postings.get(&label.id).expect("load_set checked");
        let ctx = FitContext {
            location: p.location.clone(),
            remote: p.remote,
            firm: Some(p.firm.clone()),
            facts: set.facts.clone(),
        };
        let fit = match text_fit::compute_with(
            &p.title,
            p.description.as_deref(),
            Some(&set.profile_jsonl),
            Some(&set.claims),
            &set.weights,
            &ctx,
        ) {
            Ok(f) => f,
            Err(e) => unknown_err(&e),
        };
        let why = why_line(&fit);
        if fit.score.is_none() || why.trim().is_empty() {
            missing_score_or_why.push(label.id.clone());
        }
        rows.push(ScoredRow {
            id: label.id.clone(),
            band: label.band.clone(),
            title: p.title.clone(),
            firm: p.firm.clone(),
            score: fit.score,
            why,
        });
    }
    let (n_pairs, correct_pairs, inversions) = pairwise(&rows);
    rows.sort_by(|a, b| match (a.score, b.score) {
        (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.id.cmp(&b.id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.id.cmp(&b.id),
    });
    let pairwise_accuracy = if n_pairs == 0 { 0.0 } else { correct_pairs as f64 / n_pairs as f64 };
    Report {
        schema: REPORT_SCHEMA.into(),
        labels_sha256: computed,
        labels_sha256_ok,
        n_roles: set.labels.roles.len(),
        n_pairs,
        correct_pairs,
        pairwise_accuracy,
        inversions,
        missing_score_or_why,
        rows,
    }
}

pub fn run_dir(dir: &Path) -> Result<Report, String> {
    let set = load_set(dir)?;
    Ok(evaluate(&set))
}

fn unknown_err(e: &str) -> TextFit {
    TextFit {
        score: None,
        role_fit: None,
        kind: text_fit::KIND.into(),
        family: None,
        basis: String::new(),
        skills: serde_json::json!({"required":{"has":[],"lacks":[]},"nice":{"has":[],"lacks":[]}}),
        unknown_reason: Some(format!("compute failed: {e}")),
        components: Value::Null,
    }
}

fn read_to_string(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_trimmed(path: &Path) -> Result<String, String> {
    Ok(read_to_string(path)?.trim().to_string())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn canonical_hash_is_stable_and_order_independent() {
        let a = vec![
            LabelRow { id: "b".into(), band: "weak".into(), why_expected: None },
            LabelRow { id: "a".into(), band: "strong".into(), why_expected: Some("x".into()) },
        ];
        let b = vec![
            LabelRow { id: "a".into(), band: "strong".into(), why_expected: None },
            LabelRow { id: "b".into(), band: "weak".into(), why_expected: None },
        ];
        assert_eq!(canonical_labels_bytes(&a), canonical_labels_bytes(&b));
        assert_eq!(
            canonical_labels_bytes(&a),
            "{\"roles\":[{\"id\":\"a\",\"band\":\"strong\"},{\"id\":\"b\",\"band\":\"weak\"}]}\n"
        );
        assert_eq!(labels_sha256(&a), labels_sha256(&b));
        assert_eq!(labels_sha256(&a).len(), 64);
    }

    #[test]
    fn why_line_keeps_a_numeric_score() {
        let fit = TextFit {
            score: Some(12.0),
            role_fit: Some(0.0),
            kind: "text_fit".into(),
            family: None,
            basis: "test basis".into(),
            skills: Value::Null,
            unknown_reason: None,
            components: serde_json::json!({
                "skills": {"score": 0, "max": 50, "note": "none", "known": true},
                "seniority": {"score": 0, "max": 25, "note": "n/a", "known": true},
                "domain": {"score": 12, "max": 25, "note": "devtools", "known": true},
                "penalties": [],
                "penalty_total": 0,
                "confidence": "normal",
                "confidence_reason": null,
                "title_only_cap": null,
                "title_only_capped": false
            }),
        };
        let line = why_line(&fit);
        assert!(line.starts_with("score 12 (text_fit)"), "{line}");
        assert!(line.contains("devtools"), "{line}");
        assert!(!line.is_empty());
    }

    fn row(id: &str, band: &str, score: Option<f64>) -> ScoredRow {
        ScoredRow {
            id: id.into(),
            band: band.into(),
            title: id.into(),
            firm: "Acme".into(),
            score,
            why: score.map(|n| format!("score {n} (text_fit)")).unwrap_or_else(|| "score unknown — x".into()),
        }
    }

    #[test]
    fn pairwise_fails_on_inversion_and_on_a_missing_score() {
        let (n, ok, inv) = pairwise(&[row("s", "strong", Some(80.0)), row("w", "weak", Some(10.0))]);
        assert_eq!((n, ok, inv.len()), (1, 1, 0));
        let (n, ok, inv) = pairwise(&[row("s", "strong", Some(10.0)), row("w", "weak", Some(80.0))]);
        assert_eq!((n, ok), (1, 0));
        assert_eq!(inv[0].higher_band_id, "s");
        assert_eq!(inv[0].lower_band_id, "w");
        let (n, ok, inv) = pairwise(&[row("s", "strong", None), row("w", "weak", Some(1.0))]);
        assert_eq!((n, ok, inv.len()), (1, 0, 1));
        let (n, ok, inv) = pairwise(&[row("a", "strong", Some(90.0)), row("b", "strong", Some(70.0))]);
        assert_eq!((n, ok, inv.len()), (0, 0, 0), "same-band pairs are not counted");
    }
}
