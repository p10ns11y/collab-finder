//! Measured metrics over his outcomes (scored by select-eval) and a select trace. Every metric carries n and
//! `insufficient_data` when n < MIN_N; a metric with no data has value null and says why.
use serde_json::{json, Value};

pub const MIN_N: usize = 10;

fn m(name: &str, value: Value, n: usize, basis: &str) -> Value {
    json!({"name": name, "value": value, "n": n, "insufficient_data": n < MIN_N, "basis": basis})
}

fn ratio(a: usize, b: usize) -> Value {
    if b == 0 {
        Value::Null
    } else {
        json!(a as f64 / b as f64)
    }
}

fn is_reply(o: &str) -> bool {
    matches!(o, "rejected" | "interview" | "offer")
}
fn is_positive(o: &str) -> bool {
    matches!(o, "interview" | "offer")
}
/// Reached interview or further: final outcome, or the labeled stage (a rejection after an interview still counts).
fn reached(r: &Value) -> bool {
    is_positive(r["outcome"].as_str().unwrap_or_default()) || is_positive(r["stage"].as_str().unwrap_or_default())
}

/// `eval` = output of `eval_outcomes`; `traces` = a select traces array (optional).
pub fn metrics(eval: &Value, traces: Option<&Value>) -> Value {
    let rows: Vec<&Value> = eval["rows"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let out = |r: &Value| r["outcome"].as_str().unwrap_or("unknown").to_string();
    let sent = rows.len();
    let replied = rows.iter().filter(|r| is_reply(&out(r))).count();
    let pos = rows.iter().filter(|r| reached(r)).count();
    let offers = rows.iter().filter(|r| out(r) == "offer").count();
    let mut v = vec![];

    // Calibration: predicted p = meets_criteria_pct / 100 vs positive reply, over decided rows.
    let decided: Vec<(f64, f64)> = rows
        .iter()
        .filter(|r| is_reply(&out(r)))
        .map(|r| (r["meets_criteria_pct"].as_f64().unwrap_or(0.0) / 100.0, f64::from(u8::from(reached(r)))))
        .collect();
    let nd = decided.len();
    let brier = (nd > 0).then(|| decided.iter().map(|(p, y)| (p - y).powi(2)).sum::<f64>() / nd as f64);
    let mut ece = 0.0;
    for b in 0..5 {
        let (lo, hi) = (b as f64 / 5.0, (b + 1) as f64 / 5.0);
        let bin: Vec<&(f64, f64)> =
            decided.iter().filter(|(p, _)| *p >= lo && (*p < hi || (b == 4 && *p <= hi))).collect();
        if !bin.is_empty() {
            let conf = bin.iter().map(|(p, _)| p).sum::<f64>() / bin.len() as f64;
            let acc = bin.iter().map(|(_, y)| y).sum::<f64>() / bin.len() as f64;
            ece += (bin.len() as f64 / nd as f64) * (conf - acc).abs();
        }
    }
    let flat = nd > 0 && decided.iter().all(|(p, _)| *p == decided[0].0);
    let cb = if flat {
        "meets-criteria % as p vs reached interview, decided rows; DEGENERATE: every row has the same p, so this says nothing yet"
    } else {
        "meets-criteria % as p vs reached interview, decided rows"
    };
    v.push(m("calibration_brier", json!(brier), nd, cb));
    v.push(m(
        "calibration_ece",
        if nd > 0 { json!(ece) } else { Value::Null },
        nd,
        "5 equal bins of meets-criteria %; check <= 0.15",
    ));

    v.push(m("attention_rate", ratio(replied, sent), sent, "any reply (rejected, interview, offer) / applications"));
    for (band, lo, hi) in [("high", 75.0, 101.0), ("mid", 40.0, 75.0), ("low", -1.0, 40.0)] {
        let b: Vec<&&Value> =
            rows.iter().filter(|r| r["meets_criteria_pct"].as_f64().is_some_and(|p| p >= lo && p < hi)).collect();
        let rep = b.iter().filter(|r| is_reply(&out(r))).count();
        v.push(m(
            &format!("attention_rate_{band}_band"),
            ratio(rep, b.len()),
            b.len(),
            &format!("meets-criteria % in [{lo}, {hi})"),
        ));
    }

    let interview = pos;
    v.push(m("funnel_applied", json!(sent), sent, "applications in the outcomes file"));
    v.push(m("funnel_reply", ratio(replied, sent), sent, "applied -> any reply"));
    v.push(m(
        "funnel_interview",
        ratio(interview, replied),
        replied,
        "reply -> reached interview (stage label or outcome)",
    ));
    v.push(m("funnel_offer", ratio(offers, interview), interview, "interview -> offer"));
    v.push(m("time_to_response_days", Value::Null, 0, "no data: outcomes v2 has no submit and reply dates yet"));
    v.push(m("source_yield", Value::Null, 0, "no data: outcomes do not record the board a posting came from"));
    v.push(m("precision_at_5_today", Value::Null, 0, "no data: approvals of today's top 5 are not logged yet"));
    v.push(m("freshness_loss", Value::Null, 0, "no data: closed-before-apply is not logged yet"));

    let us = &eval["origin_split"]["us_hq"];
    let non = &eval["origin_split"]["non_us"];
    let n_of = |x: &Value| x["n"].as_u64().unwrap_or(0) as usize;
    v.push(m("attention_rate_us_hq", us["attention_rate"].clone(), n_of(us), "origin split: US-HQ companies"));
    v.push(m("attention_rate_non_us", non["attention_rate"].clone(), n_of(non), "origin split: non-US companies"));

    if let Some(t) = traces.and_then(Value::as_array) {
        let fs: Vec<&Value> = t
            .iter()
            .filter(|x| x["gates_passed"] == true)
            .flat_map(|x| x["factors"].as_array().into_iter().flatten())
            .collect();
        let sourced = fs.iter().filter(|f| !f["value"].is_null() && f["estimate"] == false).count();
        v.push(m(
            "label_coverage",
            ratio(sourced, fs.len()),
            fs.len(),
            "check-passing factor cells with a non-estimate label",
        ));
    }
    json!({"min_n": MIN_N, "metrics": v})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(r: &'a Value, n: &str) -> &'a Value {
        r["metrics"].as_array().unwrap().iter().find(|x| x["name"] == n).unwrap()
    }

    #[test]
    fn metrics_carry_n_and_flag_small_samples() {
        let row = |o: &str, p: f64| json!({"outcome": o, "meets_criteria_pct": p});
        let mut rows = vec![row("interview", 100.0), row("offer", 80.0), row("rejected", 20.0), row("waiting", 50.0)];
        for _ in 0..8 {
            rows.push(row("rejected", 0.0));
        }
        let e = json!({"rows": rows, "origin_split": {"us_hq": {"n": 3, "attention_rate": 0.5}, "non_us": {"n": 12, "attention_rate": 0.25}}});
        let t = json!([{"gates_passed": true, "factors": [{"value": 1.0, "estimate": false}, {"value": 0.5, "estimate": true}, {"value": null, "estimate": false}]}, {"gates_passed": false, "factors": [{"value": 1.0, "estimate": false}]}]);
        let r = metrics(&e, Some(&t));
        assert_eq!(r["min_n"], 10);
        assert_eq!(get(&r, "attention_rate")["value"], json!(11.0 / 12.0));
        assert_eq!(get(&r, "attention_rate")["n"], 12);
        assert_eq!(get(&r, "attention_rate")["insufficient_data"], false);
        assert_eq!(get(&r, "funnel_interview")["value"], json!(2.0 / 11.0));
        assert_eq!(get(&r, "funnel_offer")["value"], json!(0.5));
        assert_eq!(get(&r, "funnel_offer")["insufficient_data"], true);
        assert_eq!(get(&r, "attention_rate_high_band")["n"], 2);
        assert_eq!(get(&r, "attention_rate_high_band")["value"], 1.0);
        assert_eq!(get(&r, "attention_rate_mid_band")["n"], 1);
        assert_eq!(get(&r, "attention_rate_mid_band")["value"], 0.0);
        assert_eq!(get(&r, "attention_rate_low_band")["n"], 9);
        assert_eq!(get(&r, "attention_rate_us_hq")["insufficient_data"], true);
        assert_eq!(get(&r, "attention_rate_non_us")["value"], 0.25);
        assert_eq!(get(&r, "attention_rate_non_us")["insufficient_data"], false);
        assert_eq!(get(&r, "label_coverage")["value"], json!(1.0 / 3.0));
        assert_eq!(get(&r, "label_coverage")["n"], 3);
        assert_eq!(get(&r, "time_to_response_days")["value"], Value::Null);
        // Brier over 11 decided: (0)^2 + (0.2)^2 + (0.2)^2 + 8*(0)^2 = 0.08 / 11.
        assert!((get(&r, "calibration_brier")["value"].as_f64().unwrap() - 0.08 / 11.0).abs() < 1e-12);
        // ECE bins: [0,.2): 8 rows p 0 y 0; [.2,.4): p .2 y 0; [.8,1]: p .8,1 y 1,1 -> (1*.2 + 2*.1)/11.
        assert!((get(&r, "calibration_ece")["value"].as_f64().unwrap() - 0.4 / 11.0).abs() < 1e-12);
        assert!(!get(&r, "calibration_brier")["basis"].as_str().unwrap().contains("DEGENERATE"));
        let flat = metrics(&json!({"rows": [row("rejected", 0.0), row("interview", 0.0)]}), None);
        assert!(get(&flat, "calibration_brier")["basis"].as_str().unwrap().contains("DEGENERATE"));
        assert_eq!(get(&flat, "calibration_brier")["value"], 0.5);
        assert!(flat["metrics"].as_array().unwrap().iter().all(|x| x["name"] != "label_coverage"));
        let empty = metrics(&json!({}), None);
        assert_eq!(get(&empty, "calibration_ece")["value"], Value::Null);
        assert_eq!(get(&empty, "attention_rate")["value"], Value::Null);
    }

    #[test]
    fn rejection_after_interview_still_counts_as_reached() {
        let e = json!({"rows": [{"outcome": "rejected", "stage": "interview", "meets_criteria_pct": 0.0}, {"outcome": "rejected", "stage": null, "meets_criteria_pct": 0.0}]});
        let r = metrics(&e, None);
        assert_eq!(get(&r, "funnel_interview")["value"], 0.5);
        assert_eq!(get(&r, "funnel_offer")["n"], 1);
        assert_eq!(get(&r, "calibration_brier")["value"], 0.5);
    }

    #[test]
    fn band_and_bin_edges() {
        let row = |o: &str, p: f64| json!({"outcome": o, "meets_criteria_pct": p});
        let e = json!({"rows": [row("interview", 100.0), row("rejected", 75.0), row("rejected", 40.0), row("rejected", 20.0)]});
        let t = json!([{"gates_passed": true, "factors": [{"value": 1.0, "estimate": false}, {"value": 1.0, "estimate": false}, {"value": null, "estimate": false}, {"value": 0.2, "estimate": true}]}]);
        let r = metrics(&e, Some(&t));
        assert_eq!(get(&r, "attention_rate_high_band")["n"], 2, "75 is high");
        assert_eq!(get(&r, "attention_rate_mid_band")["n"], 1, "40 is mid");
        assert_eq!(get(&r, "attention_rate_low_band")["n"], 1);
        assert_eq!(get(&r, "label_coverage")["value"], 0.5);
        // bins: [.2,.4) p .2 y 0; [.4,.6) p .4 y 0; [.6,.8) p .75 y 0; [.8,1] p 1 y 1 -> (.2 + .4 + .75 + 0) / 4.
        assert!((get(&r, "calibration_ece")["value"].as_f64().unwrap() - 1.35 / 4.0).abs() < 1e-12);
        assert!((get(&r, "calibration_brier")["value"].as_f64().unwrap() - (0.04 + 0.16 + 0.5625) / 4.0).abs() < 1e-12);
    }
}
