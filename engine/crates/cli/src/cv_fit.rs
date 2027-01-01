//! Fit loop step: pick and drop the lowest-scored bullet when the CV runs past 2 pages.
//! Score per spec: +2 per bullet tag in the job focus tags, + priority (default 1).
//! Never leaves a role with fewer than one bullet.

use serde_json::Value;

/// Score of one bullet for the given focus tags.
pub fn score(bullet: &Value, focus: &[&str]) -> i64 {
    let tags = bullet["tags"]
        .as_array()
        .map(|t| t.iter().filter_map(Value::as_str).filter(|t| focus.contains(t)).count())
        .unwrap_or(0);
    2 * tags as i64 + bullet["priority"].as_i64().unwrap_or(1)
}

/// Drop the lowest-scored bullet across all roles (ties: the later one).
/// Returns the dropped bullet id, or None when every role is down to one bullet.
pub fn drop_lowest(data: &mut Value, focus: &[&str]) -> Option<String> {
    let roles = data["experience"].as_array_mut()?;
    let mut low: Option<(i64, usize, usize)> = None;
    for (ri, role) in roles.iter().enumerate() {
        let bullets = match role["bullets"].as_array() {
            Some(b) if b.len() > 1 => b,
            _ => continue,
        };
        for (bi, b) in bullets.iter().enumerate() {
            let s = score(b, focus);
            if low.is_none_or(|(ls, _, _)| s <= ls) {
                low = Some((s, ri, bi));
            }
        }
    }
    let (_, ri, bi) = low?;
    let removed = roles[ri]["bullets"].as_array_mut()?.remove(bi);
    removed["id"].as_str().map(str::to_owned)
}

/// Most bullets the fit loop may drop in one build.
pub const MAX_PASSES: usize = 8;

/// True when the verify report's only failure is G5 page count (too many pages).
/// A thin page 2 is not. G4 beside G5 is not either: the fit loop only deletes experience
/// bullets, and G4 measures the summary and publication paragraphs. Shortening a role
/// shifts the page break but does not edit the split paragraph, so the loop stops and
/// reports the orphan instead of trimming toward a guess.
pub fn page_count_is_sole_failure(report: &Value) -> bool {
    let Some(checks) = report["checks"].as_array() else { return false };
    let fails: Vec<&Value> = checks.iter().filter(|c| c["status"] == "FAIL").collect();
    matches!(fails.as_slice(), [c] if c["gate"] == "G5" && c["detail"].as_str().is_some_and(|d| d.starts_with("page count")))
}

/// Build, and while the only failure is page count, drop the lowest bullet and build again,
/// at most `max` times. `attempt` returns Err((message, verify report if one was written)).
/// Returns the dropped bullet ids in order.
pub fn fit_loop<F>(data: &mut Value, focus: &[&str], max: usize, mut attempt: F) -> Result<Vec<String>, String>
where
    F: FnMut(&Value) -> Result<(), (String, Option<Value>)>,
{
    let mut dropped = Vec::new();
    loop {
        let (msg, report) = match attempt(data) {
            Ok(()) => return Ok(dropped),
            Err(e) => e,
        };
        if !report.as_ref().is_some_and(page_count_is_sole_failure) {
            return Err(msg);
        }
        if dropped.len() >= max {
            return Err(format!("{msg}\nfit: still too long after {max} passes (dropped {})", dropped.join(", ")));
        }
        match drop_lowest(data, focus) {
            Some(id) => dropped.push(id),
            None => return Err(format!("{msg}\nfit: every role is down to one bullet")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cv() -> Value {
        json!({"experience": [
            {"id": "r1", "bullets": [
                {"id": "a", "text": "x", "tags": ["rust"], "priority": 3},
                {"id": "b", "text": "x", "priority": 1}
            ]},
            {"id": "r2", "bullets": [
                {"id": "c", "text": "x", "tags": ["web"], "priority": 1},
                {"id": "d", "text": "x", "priority": 2}
            ]},
            {"id": "r3", "bullets": [{"id": "e", "text": "x"}]}
        ]})
    }

    #[test]
    fn score_adds_two_per_focus_tag_plus_priority() {
        let b = json!({"id": "a", "text": "x", "tags": ["rust", "web", "go"], "priority": 3});
        assert_eq!(score(&b, &["rust", "web"]), 7);
    }

    #[test]
    fn score_defaults_priority_to_one() {
        assert_eq!(score(&json!({"id": "a", "text": "x"}), &[]), 1);
    }

    #[test]
    fn drops_lowest_scored_bullet() {
        let mut d = cv();
        assert_eq!(drop_lowest(&mut d, &["web"]).as_deref(), Some("b"));
        assert_eq!(d["experience"][0]["bullets"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn ties_drop_the_later_bullet() {
        let mut d = cv();
        // no focus: b=1, c=1 tie; c is later
        assert_eq!(drop_lowest(&mut d, &[]).as_deref(), Some("c"));
    }

    #[test]
    fn never_drops_a_roles_last_bullet() {
        let mut d = cv();
        let mut dropped = vec![];
        while let Some(id) = drop_lowest(&mut d, &[]) {
            dropped.push(id);
        }
        assert_eq!(dropped.len(), 2);
        for r in d["experience"].as_array().unwrap() {
            assert_eq!(r["bullets"].as_array().unwrap().len(), 1);
        }
    }

    fn report(fails: &[(&str, &str)]) -> Value {
        let mut checks: Vec<Value> =
            fails.iter().map(|(g, d)| json!({"gate": g, "status": "FAIL", "detail": d})).collect();
        checks.push(json!({"gate": "G1", "status": "PASS", "detail": "ok"}));
        json!({ "checks": checks })
    }

    #[test]
    fn sole_failure_only_when_g5_page_count_is_the_only_fail() {
        assert!(page_count_is_sole_failure(&report(&[("G5", "page count 3 not in 1..2")])));
        assert!(!page_count_is_sole_failure(&report(&[])));
        assert!(!page_count_is_sole_failure(&report(&[("G5", "page 2 fill 12% < 30%")])));
        assert!(!page_count_is_sole_failure(&report(&[("G5", "page count 3 not in 1..2"), ("G6", "x")])));
        assert!(!page_count_is_sole_failure(&report(&[
            ("G4", "p: 1 line(s) before page break (<2)"),
            ("G5", "page count 3 not in 1..2"),
        ])));
        assert!(!page_count_is_sole_failure(&json!({})));
    }

    fn overlong() -> Option<Value> {
        Some(report(&[("G5", "page count 3 not in 1..2")]))
    }

    #[test]
    fn fit_loop_passes_first_try_without_dropping() {
        let mut d = cv();
        let dropped = fit_loop(&mut d, &[], MAX_PASSES, |_| Ok(())).unwrap();
        assert!(dropped.is_empty());
        assert_eq!(d, cv());
    }

    #[test]
    fn fit_loop_drops_until_build_passes() {
        let mut d = cv();
        let mut calls = 0;
        let dropped = fit_loop(&mut d, &[], MAX_PASSES, |_| {
            calls += 1;
            if calls < 3 {
                Err(("verify failed".into(), overlong()))
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(dropped, vec!["c".to_string(), "b".to_string()]);
        assert_eq!(calls, 3);
    }

    #[test]
    fn fit_loop_stops_on_other_failures_without_dropping() {
        let mut d = cv();
        let e = fit_loop(&mut d, &[], MAX_PASSES, |_| Err(("verify failed: G6".into(), Some(report(&[("G6", "x")])))))
            .unwrap_err();
        assert!(e.contains("G6"), "{e}");
        assert_eq!(d, cv());
        let e = fit_loop(&mut d, &[], MAX_PASSES, |_| Err(("typst compile failed".into(), None))).unwrap_err();
        assert!(e.contains("typst"), "{e}");
        assert_eq!(d, cv());
    }

    fn many(roles: usize, per: usize) -> Value {
        let r: Vec<Value> = (0..roles)
            .map(|i| json!({"id": format!("r{i}"), "bullets": (0..per).map(|j| json!({"id": format!("r{i}.{j}"), "text": "x"})).collect::<Vec<_>>()}))
            .collect();
        json!({ "experience": r })
    }

    #[test]
    fn fit_loop_stops_at_max_passes() {
        let mut d = many(5, 4); // 15 droppable bullets
        let mut calls = 0;
        let e = fit_loop(&mut d, &[], MAX_PASSES, |_| {
            calls += 1;
            Err(("verify failed: G5".into(), overlong()))
        })
        .unwrap_err();
        assert_eq!(MAX_PASSES, 8);
        assert_eq!(calls, 9, "first build plus 8 passes");
        let left: usize =
            d["experience"].as_array().unwrap().iter().map(|r| r["bullets"].as_array().unwrap().len()).sum();
        assert_eq!(left, 20 - 8);
        assert!(e.contains("8 passes"), "{e}");
    }

    #[test]
    fn fit_loop_never_drops_a_last_bullet() {
        let mut d = many(3, 2); // only 3 droppable
        let e = fit_loop(&mut d, &[], MAX_PASSES, |_| Err(("verify failed: G5".into(), overlong()))).unwrap_err();
        for r in d["experience"].as_array().unwrap() {
            assert_eq!(r["bullets"].as_array().unwrap().len(), 1);
        }
        assert!(e.contains("one bullet"), "{e}");
    }
}
