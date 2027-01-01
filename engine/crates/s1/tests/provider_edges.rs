//! ADD_DELETE edges for card 04: exact numbers so the mock and baseline cannot drift silently.
use kanithanj_s1::provider::{
    get, route, tokens, Decision, FieldType, Route, S1Error, S1Task, JEV_MICRO_USD_PER_TOKEN,
};
use serde_json::json;
use std::collections::BTreeMap;

fn ynu() -> S1Task {
    S1Task::new("eligibility_free_text", &["yes", "no", "unknown"])
}

#[test]
fn mock_clef_exact_distribution_and_cost() {
    let p = get("mock-clef").unwrap();
    let d = p.decide(&ynu(), &json!({"location": "Remote (EU)"})).unwrap();
    // yes: 0.5 + 2*1, no: 0.5, unknown: 1.0 -> total 4.0
    assert_eq!(d.probs["yes"], 2.5 / 4.0);
    assert_eq!(d.probs["no"], 0.5 / 4.0);
    assert_eq!(d.probs["unknown"], 1.0 / 4.0);
    assert_eq!(d.confidence, 0.625);
    let tok = tokens("Remote (EU)") + 8.0;
    assert_eq!(tok, 11.0);
    assert_eq!(d.latency_ms, 81.0);
    assert_eq!(d.cost_micro_usd, tok * JEV_MICRO_USD_PER_TOKEN);
    let no = p.decide(&ynu(), &json!({"location": "Remote, US only"})).unwrap();
    assert_eq!(no.label.as_deref(), Some("no"));
    assert_eq!(no.probs["no"], 2.5 / 4.0);
}

#[test]
fn mock_clef_subset_labels_renormalise() {
    let d =
        get("mock-clef").unwrap().decide(&S1Task::new("t", &["yes", "no"]), &json!({"location": "Berlin"})).unwrap();
    assert_eq!(d.probs.len(), 2);
    assert_eq!(d.probs["yes"], 0.5);
}

#[test]
fn tokens_round_up_by_four_chars() {
    assert_eq!(tokens(""), 0.0);
    assert_eq!(tokens("abcd"), 1.0);
    assert_eq!(tokens("abcde"), 2.0);
}

#[test]
fn task_label_bounds() {
    let p = get("local").unwrap();
    let many: Vec<String> = (0..256).map(|i| format!("l{i}")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(matches!(p.decide(&S1Task::new("t", &refs), &json!({})), Err(S1Error::Invalid(_))));
    assert!(p.decide(&S1Task::new("t", &refs[..255]), &json!({})).is_ok());
    assert!(matches!(p.decide(&S1Task::new("t", &[]), &json!({})), Err(S1Error::Invalid(_))));
}

#[test]
fn local_decides_only_its_exact_task() {
    let p = get("local").unwrap();
    let d = p.decide(&S1Task::new("fit", &["yes", "no"]), &json!({"work_permit": "yes"})).unwrap();
    assert!(d.label.is_none());
    let d = p.decide(&S1Task::new("eligibility", &["yes", "no"]), &json!({"work_permit": "maybe"})).unwrap();
    assert!(d.label.is_none());
}

#[test]
fn mock_extract_reads_key_lines_with_spans() {
    let t = "Title: Platform Engineer\nCompany: Northwind Labs\nApply by 2026-11-15.\n";
    let out =
        get("mock-clef").unwrap().extract(t, &[("title", FieldType::Text), ("deadline", FieldType::Date)]).unwrap();
    assert_eq!(out[0].value, Some(json!("Platform Engineer")));
    let (a, b) = out[0].span.unwrap();
    assert_eq!(&t[a..b], "Platform Engineer");
    assert_eq!(out[1].value, Some(json!("2026-11-15")));
}

#[test]
fn route_needs_label_and_confidence() {
    let d = |label: Option<&str>, c: f64| Decision {
        label: label.map(String::from),
        probs: BTreeMap::new(),
        confidence: c,
        model: "m@1".into(),
        latency_ms: 0.0,
        cost_micro_usd: 0.0,
        reasons: vec![],
    };
    assert_eq!(route(&d(None, 0.99), 0.8), Route::NeedsUser);
    assert_eq!(route(&d(Some("yes"), 0.79), 0.8), Route::NeedsUser);
    assert_eq!(route(&d(Some("yes"), 0.8), 0.8), Route::Accept);
}

#[test]
fn errors_render() {
    assert_eq!(S1Error::PendingKey("jev".into()).to_string(), "S1 provider 'jev' is pending-key");
    assert!(FieldType::parse("nope").is_err());
}
