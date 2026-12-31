//! Why lane (det): evidence-backed reasons for a picked posting, built only from facts the tool already holds
//! (the posting row, the hard-rule profile, the det rank row and/or select trace). Never invents a claim:
//! a missing fact is reported with `known: false` and value "Unknown".
//!
//! Rules lane (det:why@2): `decide` / `explain` give rules-only reasons, each with a stable rule_id. They
//! work for any posting in the queue, with or without a stored select trace. Pure: no network, no model,
//! no clock read (the caller passes `now`).
use crate::rules::{apply_hard_rules, firm_key, DropReason, HistoryRow, Profile};
use crate::sweep::{title_family, Posting};
use crate::time::parse_ts;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn reason(claim: &str, basis: &str, value: Value, known: bool) -> Value {
    json!({"claim": claim, "basis": basis, "value": if known { value } else { json!("Unknown") }, "known": known})
}

/// `rank` = the det:rank@1 row for this posting (from ranked.json), `trace` = its det:select@1 trace, if any.
pub fn why_reasons(
    p: &Posting,
    prof: &Profile,
    clock: &str,
    rank: Option<(usize, usize, &Value)>,
    trace: Option<&Value>,
    generated: Option<&Value>,
) -> Result<Vec<Value>, String> {
    let now = parse_ts(clock)?;
    let src = format!("posting {} ({})", p.source, p.url);
    let mut out = vec![];
    match p.published_at.as_deref() {
        Some(d) => {
            let age = (now - parse_ts(d)?).num_days();
            let how = p.published_at_source.as_deref().unwrap_or("read");
            out.push(reason(
                &format!("fresh: published {age}d ago, within the {}d limit", prof.max_age_days),
                &format!("{src}: published_at ({how})"),
                json!(age),
                true,
            ));
        }
        None => out.push(reason("published date", &format!("{src}: published_at"), Value::Null, false)),
    }
    out.push(reason("open at last read", &format!("{src}: open"), json!(p.open), true));
    let wp = p.work_permit.as_deref().unwrap_or("unknown");
    out.push(reason("work permit for the location", &format!("{src}: work_permit"), json!(wp), wp != "unknown"));
    match p.location.as_deref() {
        Some(l) => out.push(reason("location", &format!("{src}: location"), json!(l), true)),
        None => out.push(reason("location", &format!("{src}: location"), Value::Null, false)),
    }
    match p.remote {
        Some(r) => out.push(reason("remote", &format!("{src}: remote"), json!(r), true)),
        None => out.push(reason("remote", &format!("{src}: remote"), Value::Null, false)),
    }
    out.push(reason(
        "passed hard rules (eligible, open, fresh, no recent same-firm reject, no active apply)",
        "det:rules@1",
        json!(true),
        true,
    ));
    if let Some((i, n, r)) = rank {
        let kind = r["score_kind"].as_str().unwrap_or("unknown");
        out.push(reason(&format!("ranked {} of {n}", i + 1), "det:rank@1 ranked.json", json!(i + 1), true));
        if let Some(s) = r["score"].as_f64() {
            out.push(reason(&format!("fit score ({kind})"), "scores file via det:rank@1", json!(s), true));
        } else {
            push_generated_fit(&mut out, generated);
        }
    }
    if let Some(t) = trace {
        let s = t["score"].as_f64();
        out.push(reason("select score", "det:select@1 traces.json", json!(s), s.is_some()));
        for f in t["factors"].as_array().into_iter().flatten() {
            let name = f["name"].as_str().unwrap_or("?");
            let v = &f["value"];
            let label = if f["estimate"] == true { "estimate" } else { "sourced" };
            out.push(reason(&format!("factor {name} ({label})"), "det:select@1 traces.json", v.clone(), !v.is_null()));
        }
    }
    if rank.is_none() && trace.is_none() {
        if generated.and_then(|g| g["score"].as_f64()).is_some() {
            push_generated_fit(&mut out, generated);
        } else {
            out.push(reason("fit score", "no scores file or select trace for this run", Value::Null, false));
        }
    }
    Ok(out)
}

fn push_generated_fit(out: &mut Vec<Value>, generated: Option<&Value>) {
    let Some(g) = generated else {
        out.push(reason("fit score", "no scores file or select trace for this run", Value::Null, false));
        return;
    };
    match g["score"].as_f64() {
        Some(s) => {
            let kind = g["kind"].as_str().unwrap_or("text_fit");
            out.push(reason(&format!("fit score ({kind})"), "store/<run>/scores.generated.json", json!(s), true));
            for key in ["skills", "seniority", "domain"] {
                let n = &g["components"][key];
                if n["score"].is_number() {
                    out.push(reason(
                        &format!("fit {key}"),
                        "store/<run>/scores.generated.json",
                        json!(n["score"]),
                        true,
                    ));
                } else if n["note"].is_string() {
                    out.push(reason(&format!("fit {key}"), n["note"].as_str().unwrap(), Value::Null, false));
                }
            }
            if let Some(pens) = g["components"]["penalties"].as_array() {
                if pens.is_empty() {
                    out.push(reason("fit penalties", "store/<run>/scores.generated.json", json!(0), true));
                } else {
                    out.push(reason(
                        "fit penalties",
                        "store/<run>/scores.generated.json",
                        g["components"]["penalty_total"].clone(),
                        true,
                    ));
                }
            }
        }
        None => out.push(reason("fit score", "store/<run>/scores.generated.json has no score", Value::Null, false)),
    }
}

// ---- det:why@2: rules-only reasons with stable rule_ids (KSP-51) ----

/// Every rule_id `decide`/`explain` can emit. Stable: renaming one is a contract change.
pub const RULE_IDS: &[&str] = &[
    "rules.work_permit",
    "rules.open",
    "rules.fresh",
    "rules.same_firm_reject",
    "rules.active_apply",
    "rules.same_firm_guard",
    "rules.daily_cap",
    "rank.position",
    "rank.score",
    "rank.cutoff",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Drop,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reason {
    pub rule_id: &'static str,
    pub verdict: Verdict,
    /// The hard-rule drop reason when verdict = drop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<DropReason>,
    pub detail: String,
}

fn r(rule_id: &'static str, verdict: Verdict, reason: Option<DropReason>, detail: String) -> Reason {
    Reason { rule_id, verdict, reason, detail }
}

/// Per-posting hard rules, every rule evaluated (not short-circuited), in apply_hard_rules order.
pub fn decide(p: &Posting, prof: &Profile, hist: &[HistoryRow], clock: &str) -> Result<Vec<Reason>, String> {
    use Verdict::*;
    let now = parse_ts(clock)?;
    let mut out = vec![];
    let ctry = p.country.as_deref().unwrap_or("?");
    out.push(match p.work_permit.as_deref() {
        Some("no") => r("rules.work_permit", Drop, Some(DropReason::Ineligible), format!("work_permit=no for {ctry}")),
        Some("yes") => r("rules.work_permit", Pass, None, format!("work_permit=yes for {ctry}")),
        _ => r("rules.work_permit", Unknown, None, format!("eligibility unknown for {ctry}")),
    });
    out.push(if p.open {
        r("rules.open", Pass, None, "open at last sweep".into())
    } else {
        r("rules.open", Drop, Some(DropReason::Closed), "open=false at last sweep".into())
    });
    let pubd = p.published_at.as_deref().map(parse_ts).transpose()?;
    out.push(match pubd {
        Some(t) if (now - t).num_days() <= prof.max_age_days => r(
            "rules.fresh",
            Pass,
            None,
            format!("published {}d ago (limit {}d)", (now - t).num_days(), prof.max_age_days),
        ),
        Some(t) => r(
            "rules.fresh",
            Drop,
            Some(DropReason::Stale),
            format!("published {}d ago, older than {}d", (now - t).num_days(), prof.max_age_days),
        ),
        None => r("rules.fresh", Drop, Some(DropReason::Stale), "no published_at".into()),
    });
    let firm = firm_key(&p.firm);
    let fam = title_family(&p.title);
    let same = |h: &&HistoryRow| firm_key(&h.firm) == firm && title_family(&h.title) == fam;
    let rej = crate::rules::latest_firm_reject(hist, &p.firm, now, prof.reject_window_days)?;
    out.push(match rej {
        Some(h) => r(
            "rules.same_firm_reject",
            Drop,
            Some(DropReason::SameFirmReject),
            format!(
                "{} {} rejected {} within {}d",
                h.firm,
                h.title,
                h.at.get(..10).unwrap_or(&h.at),
                prof.reject_window_days
            ),
        ),
        None => r("rules.same_firm_reject", Pass, None, "no recent reject for this firm".into()),
    });
    out.push(match hist.iter().filter(same).find(|h| matches!(h.outcome.as_str(), "applied" | "in_flight")) {
        Some(h) => r(
            "rules.active_apply",
            Drop,
            Some(DropReason::Duplicate),
            format!("already applied: {} {} ({})", h.firm, h.title, h.at.get(..10).unwrap_or(&h.at)),
        ),
        None => r("rules.active_apply", Pass, None, "no active apply for this firm + title family".into()),
    });
    let act: Vec<&HistoryRow> = hist
        .iter()
        .filter(|h| firm_key(&h.firm) == firm && matches!(h.outcome.as_str(), "applied" | "in_flight"))
        .collect();
    out.push(if act.len() >= prof.max_active_per_firm {
        let h = act[0];
        let d = format!(
            "same-firm guard: active apply {} ({}), max {}",
            h.title,
            h.at.get(..10).unwrap_or(&h.at),
            prof.max_active_per_firm
        );
        r("rules.same_firm_guard", Drop, Some(DropReason::Duplicate), d)
    } else {
        r(
            "rules.same_firm_guard",
            Pass,
            None,
            format!("{} active at this firm (max {})", act.len(), prof.max_active_per_firm),
        )
    });
    Ok(out)
}

/// Full why for `id` in the queue: per-posting rules, then the batch outcome (daily cap, in-batch same-firm
/// guard) from apply_hard_rules, then rank position/score when a scores table is given; `top` = shortlist size.
pub fn explain(
    posts: &[Posting],
    prof: &Profile,
    hist: &[HistoryRow],
    clock: &str,
    id: &str,
    scores: Option<&Value>,
    top: usize,
) -> Result<Vec<Reason>, String> {
    use Verdict::*;
    let p = posts.iter().find(|p| p.posting_id == id).ok_or_else(|| format!("{id} not in the queue"))?;
    let mut out = decide(p, prof, hist, clock)?;
    if out.iter().any(|x| x.verdict == Drop) {
        return Ok(out);
    }
    // Batch rules need the passing set. Rank first when scores exist, so the cap keeps the best, not the newest.
    let o = apply_hard_rules(posts, &Profile { daily_cap: usize::MAX, ..prof.clone() }, hist, clock)?;
    if let Some(d) = o.drops.iter().find(|d| d.posting_id == id) {
        out.push(r("rules.same_firm_guard", Drop, Some(d.reason), format!("in-batch: {}", d.detail)));
        return Ok(out);
    }
    let ranked: Vec<(String, Option<f64>, String)> = match scores {
        Some(s) => crate::rank::rank_shortlist(&o.survivors, s, usize::MAX)?
            .into_iter()
            .map(|x| (x.posting_id, x.score, x.score_kind))
            .collect(),
        None => o.survivors.iter().map(|p| (p.posting_id.clone(), None, "unknown".into())).collect(),
    };
    let i = ranked.iter().position(|x| x.0 == id).ok_or("ranked set lost a survivor")?;
    let n = ranked.len();
    if scores.is_some() {
        let (_, s, k) = &ranked[i];
        out.push(match s {
            Some(s) => r("rank.score", Pass, None, format!("score {s} ({k})")),
            None => r("rank.score", Unknown, None, "no score; ranked after known scores by freshness".into()),
        });
    }
    let basis =
        if scores.is_some() { "known score high to low, then unknown by freshness, then id" } else { "newest first" };
    let cut = prof.daily_cap.min(top);
    out.push(if i < cut {
        r("rank.position", Pass, None, format!("{} of {n} passing ({basis}); shown (top {cut})", i + 1))
    } else if i >= prof.daily_cap {
        let d = format!("{} of {n} passing ({basis}); below daily cap {}", i + 1, prof.daily_cap);
        r("rules.daily_cap", Drop, Some(DropReason::DailyCap), d)
    } else {
        r("rank.cutoff", Drop, None, format!("{} of {n} passing ({basis}); below --top {top}", i + 1))
    });
    Ok(out)
}

/// Real-data dir: `arg`, else $KANITHANJ_DATA_DIR, else None. A dir inside this repo is refused.
pub fn data_dir(arg: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let d = match arg {
        Some(a) => a.to_path_buf(),
        None => match std::env::var_os("KANITHANJ_DATA_DIR") {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => return Ok(None),
        },
    };
    let abs = std::fs::canonicalize(&d).unwrap_or(d.clone());
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = std::fs::canonicalize(&repo).unwrap_or(repo);
    if abs.starts_with(&repo) {
        return Err(format!("data dir {} is inside the repo; real data stays outside git", abs.display()));
    }
    Ok(Some(abs))
}
