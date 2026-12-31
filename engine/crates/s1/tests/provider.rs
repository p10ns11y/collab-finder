//! Ported from prototype tests/test_s1.py (5 cases) plus mock-provider checks.
use kanithanj_s1::provider::{get, route, FieldType, Route, S1Error, S1Task};
use serde_json::json;

fn posting() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/n1/posting.txt")).unwrap()
}
fn task(name: &str) -> S1Task {
    S1Task::new(name, &["yes", "no"])
}

#[test]
fn local_decide_abstains_to_needs_user() {
    let d = get("local").unwrap().decide(&task("fit"), &json!({})).unwrap();
    assert!(d.label.is_none());
    assert_eq!(route(&d, 0.8), Route::NeedsUser);
}

#[test]
fn local_decide_exact_field() {
    let d = get("local").unwrap().decide(&task("eligibility"), &json!({"work_permit": "yes"})).unwrap();
    assert_eq!(route(&d, 0.8), Route::Accept);
    assert_eq!(d.model, "local:fallback@1");
}

#[test]
fn extract_spans_and_null_never_guessed() {
    let t = posting();
    let schema = [
        ("deadline", FieldType::Date),
        ("apply", FieldType::Url),
        ("salary", FieldType::Money),
        ("phone", FieldType::Phone),
    ];
    let out = get("local").unwrap().extract(&t, &schema).unwrap();
    let by = |n: &str| out.iter().find(|x| x.name == n).unwrap();
    assert_eq!(by("deadline").value, Some(json!("2026-11-15")));
    let (a, b) = by("deadline").span.unwrap();
    assert_eq!(&t[a..b], "2026-11-15");
    assert_eq!(by("phone").value, None);
    assert_eq!(by("phone").p_null, 1.0);
}

#[test]
fn unknown_provider_errors() {
    assert!(matches!(get("clairic"), Err(S1Error::NotRegistered(_))));
    assert!(matches!(get("jev"), Err(S1Error::PendingKey(_))));
}

#[test]
fn protocol_conformance() {
    for name in ["local", "mock-clef"] {
        let p = get(name).unwrap();
        assert!(p.model().contains('@'), "{name}");
    }
}

#[test]
fn mock_clef_returns_calibrated_distribution() {
    let p = get("mock-clef").unwrap();
    let t = S1Task::new("eligibility_free_text", &["yes", "no", "unknown"]);
    let d = p.decide(&t, &json!({"location": "Remote, EMEA timezones"})).unwrap();
    let sum: f64 = d.probs.values().sum();
    assert!((sum - 1.0).abs() < 1e-9);
    assert_eq!(d.label.as_deref(), Some("yes"));
    assert!(d.cost_micro_usd >= 0.0 && d.latency_ms >= 0.0);
    assert!(p.decide(&t, &json!({})).unwrap().label.as_deref() == Some("unknown"));
}

#[test]
fn decide_rejects_labels_outside_task() {
    let p = get("mock-clef").unwrap();
    let t = S1Task::new("eligibility_free_text", &["maybe"]);
    assert!(matches!(p.decide(&t, &json!({"location": "Remote"})), Err(S1Error::Invalid(_))));
}

#[test]
fn local_extract_reads_real_posting_shapes() {
    let t = "Location: Stockholm, Sweden\nApply by November 1, 2026.\nRange: $156,800 - $235,200 USD. Raised $781M.\nCall +46 70 000 00 00\n";
    let schema = [
        ("location", FieldType::Text),
        ("deadline", FieldType::Date),
        ("pay", FieldType::Money),
        ("phone", FieldType::Phone),
        ("remote", FieldType::BoolRemote),
    ];
    let out = get("local").unwrap().extract(t, &schema).unwrap();
    let v = |i: usize| out[i].value.clone();
    assert_eq!(v(0), Some(serde_json::json!("Stockholm, Sweden")));
    assert_eq!(v(1), Some(serde_json::json!("November 1, 2026")));
    assert_eq!(v(2), Some(serde_json::json!("$156,800 - $235,200 USD")));
    assert_eq!(v(3), Some(serde_json::json!("+46 70 000 00 00")));
    assert_eq!(v(4), None, "remote is a word match, never a key line");
    let (a, b) = out[2].span.unwrap();
    assert_eq!(&t[a..b], "$156,800 - $235,200 USD");
    for (s, want) in [
        ("raised $781M", None),
        ("$1.5 billion", None),
        ("€80k base", Some("€80k")),
        ("40 000 SEK", Some("40 000 SEK")),
        ("12 Mar 2027", None),
    ] {
        let o = get("local").unwrap().extract(s, &[("pay", FieldType::Money)]).unwrap();
        assert_eq!(o[0].value, want.map(|w| serde_json::json!(w)), "{s}");
    }
    let o = get("local").unwrap().extract("starts 12 Mar 2027", &[("d", FieldType::Date)]).unwrap();
    assert_eq!(o[0].value, Some(serde_json::json!("12 Mar 2027")));
}
