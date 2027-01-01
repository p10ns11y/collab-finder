use serde_json::Value;

fn load(name: &str) -> Value {
    let path = format!("{}/../../locale/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).expect("locale file readable")).expect("locale file is JSON")
}

fn hints(file: &Value) -> &[Value] {
    file.get("hints").and_then(Value::as_array).expect("hints")
}

fn assert_hint_shape(hint: &Value) {
    assert!(hint.get("text").and_then(Value::as_str).is_some_and(|text| !text.is_empty()));
    assert!(hint.get("as_of").and_then(Value::as_str).is_some_and(|as_of| !as_of.is_empty()));
    let evidence = hint.get("evidence").and_then(Value::as_str).expect("evidence");
    assert!(evidence == "measured" || evidence == "hypothesis");
    let source = hint.get("source").and_then(Value::as_array).expect("source");
    assert!(!source.is_empty());
    for item in source {
        assert!(item.get("id").and_then(Value::as_str).is_some_and(|id| id.starts_with('S')));
        assert!(item.get("url").and_then(Value::as_str).is_some_and(|url| url.starts_with("https://")));
    }
}

#[test]
fn sweden_and_us_locale_files_carry_sourced_hints() {
    let se = load("se.json");
    let us = load("us.json");
    assert_eq!(se.get("locale").and_then(Value::as_str), Some("SE"));
    assert_eq!(us.get("locale").and_then(Value::as_str), Some("US"));
    assert!(se.get("as_of").and_then(Value::as_str).is_some());
    assert!(us.get("as_of").and_then(Value::as_str).is_some());
    for hint in hints(&se).iter().chain(hints(&us)) {
        assert_hint_shape(hint);
    }
}

#[test]
fn hypothesis_hints_stay_in_the_files() {
    let se = load("se.json");
    let us = load("us.json");
    let meetup = hints(&se)
        .iter()
        .find(|hint| hint.get("text").and_then(Value::as_str) == Some("Go to a meetup in your field this month."));
    let posted = hints(&us).iter().find(|hint| {
        hint.get("text").and_then(Value::as_str) == Some("Post what you built and link it in your application.")
    });
    assert_eq!(meetup.and_then(|hint| hint.get("evidence")).and_then(Value::as_str), Some("hypothesis"));
    assert_eq!(posted.and_then(|hint| hint.get("evidence")).and_then(Value::as_str), Some("hypothesis"));
}

#[test]
fn measured_hints_match_the_build_copy() {
    let se = load("se.json");
    let us = load("us.json");
    let measured = |file: &Value, kind: &str| {
        hints(file)
            .iter()
            .find(|hint| {
                hint.get("kind").and_then(Value::as_str) == Some(kind)
                    && hint.get("evidence").and_then(Value::as_str) == Some("measured")
            })
            .and_then(|hint| hint.get("text").and_then(Value::as_str))
            .map(str::to_owned)
    };
    assert_eq!(measured(&se, "job").as_deref(), Some("Contact the team directly if no ad fits."));
    assert_eq!(measured(&us, "job").as_deref(), Some("Apply on the company's own careers page."));
    assert_eq!(measured(&se, "study path"), None);
    assert_eq!(measured(&us, "study path"), None);
    assert_eq!(measured(&us, "skill"), None);
    assert_eq!(measured(&us, "project"), None);
}

fn study_date(id: &str) -> Option<&'static str> {
    match id {
        "S1" => Some("2024-05-01"),
        "S2" => Some("2026-03-03"),
        "S6" => Some("2025-01-22"),
        "S8" => Some("2026-03-01"),
        "S9" => Some("2025-06-01"),
        "S13" => Some("2026-10-14"),
        "S7" | "S10" | "S34" => None,
        _ => None,
    }
}

#[test]
fn hint_sources_match_sources_json_and_study_dates() {
    let catalog = load("sources.json");
    let rows = catalog.get("sources").and_then(Value::as_array).expect("sources");
    assert_eq!(rows.len(), 9);
    let mut by_id = std::collections::BTreeMap::new();
    for row in rows {
        let id = row.get("id").and_then(Value::as_str).expect("id");
        let url = row.get("url").and_then(Value::as_str).expect("url");
        assert!(by_id.insert(id, url).is_none());
        match study_date(id) {
            Some(date) => assert_eq!(row.get("as_of").and_then(Value::as_str), Some(date)),
            None => assert!(row.get("as_of").is_none()),
        }
    }
    assert_eq!(by_id.keys().copied().collect::<Vec<_>>(), ["S1", "S10", "S13", "S2", "S34", "S6", "S7", "S8", "S9"]);
    let se = load("se.json");
    let us = load("us.json");
    for hint in hints(&se).iter().chain(hints(&us)) {
        let mut dated = Vec::new();
        for item in hint.get("source").and_then(Value::as_array).expect("source") {
            let id = item.get("id").and_then(Value::as_str).expect("id");
            let url = item.get("url").and_then(Value::as_str).expect("url");
            assert_eq!(by_id.get(id).copied(), Some(url));
            if let Some(date) = study_date(id) {
                dated.push(date);
            }
        }
        let as_of = hint.get("as_of").and_then(Value::as_str).expect("as_of");
        if let Some(latest) = dated.into_iter().max() {
            assert_eq!(as_of, latest);
        }
    }
}
