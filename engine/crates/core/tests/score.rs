//! c21 score: hard gates, weighted factors, meets-criteria %, per-factor trace; eval against outcomes.
use kanithanj_core::select::score::{
    eval_outcomes, migrate_outcome, ordering_violations, Config, Scorer, OUTCOME_SCHEMA,
};
use kanithanj_core::sweep::Posting;
use serde_json::{json, Value};
use std::path::PathBuf;

const NOW: &str = "2026-10-20T00:00:00+00:00";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection")
}
fn read(n: &str) -> String {
    std::fs::read_to_string(dir().join(n)).unwrap()
}
fn origin_scorer() -> Scorer {
    scorer().into_cfg_with_origins()
}
trait WithOrigins {
    fn into_cfg_with_origins(self) -> Scorer;
}
impl WithOrigins for Scorer {
    fn into_cfg_with_origins(self) -> Scorer {
        let cfg = Config::load(
            &serde_json::from_str(&read("weights.json")).unwrap(),
            &read("cities.csv"),
            &read("companies.csv"),
            &read("profile.public.jsonl"),
            &serde_json::from_str(&read("private.synthetic.json")).unwrap(),
        )
        .unwrap()
        .with_origins(
            "co,hq_country,us_founded,hq_source,hq_confidence\nusco,us,yes,test,0.9\nseco,SE,no,test,0.9\nusfounded,IE,yes,test,0.8\nshaky,SE,no,test,0.2\nhalf,SE,no,test,0.5\n",
        )
        .unwrap();
        Scorer::new(cfg)
    }
}
fn scorer() -> Scorer {
    let cfg = Config::load(
        &serde_json::from_str(&read("weights.json")).unwrap(),
        &read("cities.csv"),
        &read("companies.csv"),
        &read("profile.public.jsonl"),
        &serde_json::from_str(&read("private.synthetic.json")).unwrap(),
    )
    .unwrap();
    Scorer::new(cfg)
}
fn post(firm: &str, title: &str, loc: &str, remote: Option<bool>, days_old: i64) -> Posting {
    let at = chrono::DateTime::parse_from_rfc3339(NOW).unwrap() - chrono::Duration::days(days_old);
    Posting {
        posting_id: format!("{firm}-x"),
        url: format!("https://example.test/{firm}"),
        firm: firm.into(),
        title: title.into(),
        source: "ashby".into(),
        fetched_at: NOW.into(),
        content_hash: String::new(),
        open: true,
        published_at: Some(at.to_rfc3339()),
        location: Some(loc.into()),
        country: None,
        remote,
        work_permit: None,
        description: None,
        published_at_source: None,
        remote_from_se: None,
        evidence_path: None,
        evidence_sha256: None,
        extract_hint: None,
        evergreen: false,
    }
}
fn factor<'a>(t: &'a Value, name: &str) -> &'a Value {
    t["factors"].as_array().unwrap().iter().find(|f| f["name"] == name).unwrap()
}

#[test]
fn remote_eu_fullstack_at_si_native_firm_passes_gates_with_full_trace() {
    let t = scorer()
        .score(&post("elevenlabs", "Full-Stack Engineer (Backend Leaning)", "Remote", Some(true), 7), NOW)
        .unwrap();
    assert_eq!(t["gates_passed"], true, "{t}");
    assert_eq!(t["region"], "SE");
    assert_eq!(t["city"], "Stockholm");
    for f in ["role_fit", "city", "flow", "si_wave", "spacex_path", "freshness"] {
        let x = factor(&t, f);
        for k in ["value", "weight", "threshold", "met", "basis", "estimate"] {
            assert!(x.get(k).is_some(), "{f}.{k} in {x}");
        }
    }
    assert_eq!(factor(&t, "role_fit")["value"], 1.0);
    assert_eq!(factor(&t, "flow")["value"], 0.8);
    assert_eq!(factor(&t, "flow")["estimate"], true);
    assert_eq!(factor(&t, "si_wave")["value"], 1.0);
    assert_eq!(factor(&t, "city")["value"], 0.622);
    assert_eq!(factor(&t, "city")["met"], true);
    assert_eq!(factor(&t, "freshness")["value"], 1.0, "7 days old: full freshness on the 7-to-28-day decay");
    // spacex_path med = 0.5 meets 0.5; all six met
    assert_eq!(t["meets_criteria_pct"], 100.0);
}

#[test]
fn us_onsite_role_fails_work_rights_gate() {
    let t = scorer().score(&post("spacex", "Full Stack Software Engineer", "Hawthorne, CA", None, 3), NOW).unwrap();
    assert_eq!(t["gates_passed"], false);
    assert_eq!(t["region"], "US");
    let g: Vec<&str> = t["gates"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["pass"] == false)
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert_eq!(g, ["work_rights"]);
    assert_eq!(t["meets_criteria_pct"], 0.0);
}

#[test]
fn stale_unmatched_title_unknown_location_each_fail_their_gate() {
    let s = scorer();
    let fails = |p: Posting| -> Vec<String> {
        let t = s.score(&p, NOW).unwrap();
        t["gates"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["pass"] == false)
            .map(|g| g["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(fails(post("cursor", "Software Engineer", "Stockholm", None, 30)), ["fresh"]);
    assert_eq!(fails(post("cursor", "Account Executive", "Stockholm", None, 1)), ["title_family"]);
    assert!(fails(post("oura", "AI Engineer", "Stockholm", None, 1)).is_empty());
    assert!(fails(post("refurbed", "Senior AI/ML Engineer", "Stockholm", None, 1)).is_empty());
    assert_eq!(fails(post("cursor", "Software Engineer", "Atlantis", None, 1)), ["work_rights"]);
    let mut closed = post("cursor", "Software Engineer", "Stockholm", None, 1);
    closed.open = false;
    assert_eq!(fails(closed), ["open"]);
}

#[test]
fn history_gates_same_firm_reject_and_already_applied() {
    let s = scorer();
    let t = s.score(&post("Fabrikam", "Senior Product Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "history").unwrap()["pass"], false);
    let t = s.score(&post("contoso", "Frontend Engineer", "Berlin", None, 1), NOW).unwrap();
    assert!(t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "history").unwrap()["detail"]
        .as_str()
        .unwrap()
        .contains("waiting"));
}

#[test]
fn unknown_company_factors_are_null_not_met_and_excluded_from_weights() {
    let t = scorer().score(&post("truecaller", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&t, "flow")["value"], Value::Null);
    assert_eq!(factor(&t, "flow")["met"], false);
    // role_fit 1, city .622, freshness 1.0 (1 day), us_origin .3 (no origin row) known; si_wave, spacex_path, flow unknown.
    // No joint bonus (flow unknown): score = base * (1 - 0.1).
    let w = 0.16 + 0.06 + 0.05 + 0.18;
    let want = 0.9 * (0.16 * 1.0 + 0.06 * 0.622 + 0.05 * 1.0 + 0.18 * 0.3) / w;
    assert!((t["score"].as_f64().unwrap() - want).abs() < 1e-9, "{t}");
    assert!((t["known_weight"].as_f64().unwrap() - w).abs() < 1e-12);
    // 3 met of 6 counted: the low-confidence us_origin miss is not counted against the posting.
    assert_eq!(t["meets_criteria_pct"], 50.0);
    assert_eq!(factor(&t, "us_origin")["low_confidence_miss"], true);
}

#[test]
fn rank_orders_passing_postings_by_criteria_then_score() {
    let s = scorer();
    let ps = vec![
        post("truecaller", "Frontend Engineer", "Stockholm", None, 1),
        post("spacex", "Full Stack Software Engineer", "Hawthorne, CA", None, 3),
        post("elevenlabs", "Full-Stack Engineer", "Remote", Some(true), 2),
    ];
    let r = s.rank(&ps, NOW).unwrap();
    let ids: Vec<&str> = r.iter().map(|t| t["posting_id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["elevenlabs-x", "truecaller-x", "spacex-x"]);
}

#[test]
fn eval_reports_rejections_flagged_and_success_unmeasurable_without_positives() {
    let s = scorer();
    let outcomes = json!([
        {"company": "elevenlabs", "role": "Full-Stack Engineer", "location": "Anywhere", "remote": true, "outcome": "rejected"},
        {"company": "spacex", "role": "Software Engineer", "location": "Hawthorne, CA", "outcome": "rejected"},
        {"company": "acme", "role": "Software Engineer", "location": "Berlin", "outcome": "rejected"},
        {"company": "acme", "role": "Product Engineer", "location": "Stockholm", "outcome": "waiting"}
    ]);
    let pos = json!([
        {"company": "elevenlabs", "role": "Full-Stack Engineer", "location": "Remote", "remote": true, "outcome": "interview"},
        {"company": "acme", "role": "Software Engineer", "location": "Stockholm", "outcome": "offer"}
    ]);
    let p = eval_outcomes(&s, &pos, NOW).unwrap();
    assert_eq!((p["positives"].as_u64(), p["decided"].as_u64()), (Some(2), Some(2)));
    assert_eq!(p["positives_meeting_100pct"], 0.5);
    assert_eq!(p["precision_at_100pct"], 1.0);
    assert_eq!(p["success_rate_measurable"], true);
    let e = eval_outcomes(&s, &outcomes, NOW).unwrap();
    assert_eq!(e["n"], 4);
    assert_eq!(e["decided"], 3);
    assert_eq!(e["positives"], 0);
    assert_eq!(e["rejected_flagged_by_pipeline"], 2);
    assert!((e["rejected_flag_rate"].as_f64().unwrap() - 2.0 / 3.0).abs() < 1e-12);
    let rows = e["rows"].as_array().unwrap();
    assert_eq!(rows[0]["meets_criteria_pct"], 100.0);
    assert_eq!(rows[2]["gates_passed"], true, "Berlin is EU");
    assert_eq!(rows[3]["gates_passed"], true, "Stockholm");
    let fresh = rows[0]["factors"].as_array().unwrap().iter().find(|f| f["name"] == "freshness").unwrap();
    assert_eq!(fresh["basis"], "assumed fresh at application time");
    assert_eq!(e["success_rate_measurable"], false);
    assert_eq!(e["full_criteria_decided"], 1);
    assert_eq!(e["precision_at_100pct"], 0.0);
    assert_eq!(e["positives_meeting_100pct"], Value::Null);
    assert_eq!(e["rows"].as_array().unwrap().len(), 4);
}

#[test]
fn location_words_map_to_regions() {
    let s = scorer();
    let region = |loc: &str, remote: Option<bool>| {
        s.score(&post("acme", "Software Engineer", loc, remote, 1), NOW).unwrap()["region"].clone()
    };
    assert_eq!(region("Remote", None), "SE");
    assert_eq!(region("Anywhere", Some(true)), "SE");
    assert_eq!(region("Forward Deployed - USA", Some(true)), "US");
    assert_eq!(region("Remote, US", None), "US");
    assert_eq!(region("United Kingdom", Some(true)), "UK");
    assert_eq!(region("Manchester, England", None), "UK");
    assert_eq!(region("Leeds, United Kingdom", None), "UK");
    assert_eq!(region("Europe", None), "EU");
    assert_eq!(region("EMEA", None), "EU");
    assert_eq!(region("Denver, CO", None), "US");
    assert_eq!(region("Atlantis", None), Value::Null);
}

#[test]
fn rank_breaks_ties_by_score_then_id() {
    let s = scorer();
    // both 100%: cursor (flow .6, spacex .75) vs elevenlabs (flow .8, spacex .5): compare weighted scores
    let a = post("cursor", "Software Engineer", "Stockholm", None, 1);
    let b = post("elevenlabs", "Software Engineer", "Stockholm", None, 1);
    let (ta, tb) = (s.score(&a, NOW).unwrap(), s.score(&b, NOW).unwrap());
    let r = s.rank(&[a, b], NOW).unwrap();
    let want = if ta["score"].as_f64() > tb["score"].as_f64() { "cursor-x" } else { "elevenlabs-x" };
    assert_eq!(r[0]["posting_id"], want);
    assert_ne!(ta["score"], tb["score"]);
    let c = post("cohere", "Software Engineer", "Stockholm", None, 1);
    let mut c2 = c.clone();
    c2.posting_id = "aaa".into();
    let r = s.rank(&[c, c2], NOW).unwrap();
    assert_eq!(r[0]["posting_id"], "aaa");
}

fn with_desc(firm: &str, title: &str, desc: &str) -> Posting {
    let mut p = post(firm, title, "Stockholm", None, 1);
    p.description = Some(desc.into());
    p
}

#[test]
fn role_fit_reads_description_skills_he_has_over_all_mentioned() {
    let s = scorer();
    let t = s.score(&with_desc("acme", "Software Engineer", "<p>We use TypeScript, React and Rust.</p>"), NOW).unwrap();
    assert_eq!(factor(&t, "role_fit")["value"], 1.0);
    let t =
        s.score(&with_desc("acme", "Software Engineer", "Stack: TypeScript, Go, Kubernetes and React."), NOW).unwrap();
    let f = factor(&t, "role_fit");
    assert_eq!(f["value"], 0.5);
    let basis = f["basis"].as_str().unwrap();
    assert!(basis.contains("description"), "{basis}");
    assert!(basis.contains("vocab:go") && basis.contains("vocab:kubernetes"), "{basis}");
    assert!(basis.contains("skill:typescript"), "{basis}");
}

#[test]
fn role_fit_falls_back_to_title_when_description_names_no_skill() {
    let t = scorer()
        .score(&with_desc("acme", "Frontend Engineer", "Great benefits and a good team. Let's go!"), NOW)
        .unwrap();
    let f = factor(&t, "role_fit");
    assert_eq!(f["value"], 1.0);
    assert!(f["basis"].as_str().unwrap().starts_with("title family"), "{f}");
}

#[test]
fn skill_match_is_whole_word_and_handles_symbols() {
    let s = scorer();
    // "reactive" is not React, "good" is not Go; C++ is matched with its symbols.
    let t = s
        .score(&with_desc("acme", "Software Engineer", "Reactive systems in C++ and TypeScript, good vibes."), NOW)
        .unwrap();
    let f = factor(&t, "role_fit");
    assert_eq!(f["value"], 0.5, "{f}");
    let b = f["basis"].as_str().unwrap();
    assert!(b.contains("vocab:cpp") && !b.contains("skill:react") && !b.contains("vocab:go"), "{b}");
}

#[test]
fn no_description_keeps_title_rule() {
    let t = scorer().score(&post("acme", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert!(factor(&t, "role_fit")["basis"].as_str().unwrap().starts_with("title family"));
}

#[test]
fn unknown_country_is_not_home_and_fails_work_rights() {
    // Real posting shape (cursor, 20 Oct: "Japan", remote true) but with a place in no table. Japan itself is now
    // in the country table (see country_table_maps_named_countries_and_their_rights).
    let t =
        scorer().score(&post("cursor", "Forward Deployed Engineer - Narnia", "Narnia", Some(true), 1), NOW).unwrap();
    assert_eq!(t["region"], Value::Null);
    assert_eq!(t["city"], Value::Null);
    assert_eq!(t["location_status"], "unknown");
    let g = t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "work_rights").unwrap();
    assert_eq!(g["pass"], false);
    assert!(g["detail"].as_str().unwrap().contains("unknown"), "{g}");
    assert_eq!(t["meets_criteria_pct"], 0.0);
}

#[test]
fn remote_words_only_map_to_home_region() {
    let s = scorer();
    for loc in ["Remote", "Worldwide", "Global - Remote", ""] {
        let t = s.score(&post("acme", "Software Engineer", loc, Some(true), 1), NOW).unwrap();
        assert_eq!(t["region"], "SE", "{loc}");
        assert_eq!(t["location_status"], "remote", "{loc}");
    }
    let t = s.score(&post("acme", "Software Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(t["location_status"], "known");
    let t = s.score(&post("acme", "Software Engineer", "Narnia", Some(true), 1), NOW).unwrap();
    assert_eq!(t["location_status"], "unknown");
}

#[test]
fn country_table_maps_named_countries_and_their_rights() {
    let s = scorer();
    let t = s.score(&post("cursor", "Forward Deployed Engineer - Japan", "Japan", Some(true), 1), NOW).unwrap();
    assert_eq!((t["region"].as_str(), t["location_status"].as_str()), (Some("AS"), Some("known")));
    let g = t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "work_rights").unwrap().clone();
    assert_eq!(g["pass"], false);
    assert!(g["detail"].as_str().unwrap().contains("sponsor"), "{g}");
    let t = s.score(&post("acme", "Software Engineer", "Munich area, Germany", None, 1), NOW).unwrap();
    assert_eq!(t["region"], "EU");
    let t = s.score(&post("acme", "Software Engineer", "Berlin or anywhere in Germany", None, 1), NOW).unwrap();
    assert_eq!(t["city"], "Berlin", "city table wins over country");
    let t = s.score(&post("acme", "Software Engineer", "Atlantis", None, 1), NOW).unwrap();
    assert_eq!(t["location_status"], "unknown");
}

#[test]
fn every_field_carries_source_and_confidence() {
    let mut p = post("elevenlabs", "Full-Stack Engineer", "Germany", None, 3);
    p.description = Some("We use TypeScript.".into());
    let t = scorer().score(&p, NOW).unwrap();
    let f = &t["fields"];
    assert_eq!(f["location"]["confidence"], "stated");
    assert_eq!(f["location"]["source"], "posting");
    assert_eq!(f["region"]["confidence"], "inferred");
    assert_eq!(f["region"]["source"], "country table");
    assert_eq!(f["published_at"]["confidence"], "stated");
    assert_eq!(f["description"]["confidence"], "stated");
    assert_eq!(f["work_rights"]["source"], "private local file");
    let t = scorer().score(&post("acme", "Software Engineer", "Remote", Some(true), 1), NOW).unwrap();
    assert_eq!(t["fields"]["region"]["source"], "remote rule (home region)");
    assert_eq!(t["fields"]["description"]["confidence"], "missing");
}

#[test]
fn required_and_nice_to_have_skills_are_split() {
    let mut p = post("acme", "Software Engineer", "Stockholm", None, 1);
    p.description = Some("Requirements: TypeScript and Kubernetes. Nice to have: Kotlin, React.".into());
    let t = scorer().score(&p, NOW).unwrap();
    let f = factor(&t, "role_fit");
    assert_eq!(f["value"], 0.5, "required only: ts yes, k8s no");
    assert_eq!(f["skills"]["required"]["has"], json!(["skill:typescript"]));
    assert_eq!(f["skills"]["required"]["lacks"], json!(["vocab:kubernetes"]));
    assert_eq!(f["skills"]["nice"]["has"], json!(["skill:react"]));
    assert_eq!(f["skills"]["nice"]["lacks"], json!(["vocab:kotlin"]));
    // no nice-to-have marker: everything counts as required
    p.description = Some("Stack: TypeScript, Kotlin.".into());
    let t = scorer().score(&p, NOW).unwrap();
    assert_eq!(factor(&t, "role_fit")["skills"]["nice"]["has"], json!([]));
    assert_eq!(factor(&t, "role_fit")["value"], 0.5);
}

#[test]
fn company_factors_show_provenance_and_unknown_is_explicit() {
    let s = scorer();
    let t = s.score(&post("elevenlabs", "Full-Stack Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&t, "flow")["provenance"], "estimated");
    assert_eq!(factor(&t, "city")["provenance"], "sourced");
    assert_eq!(factor(&t, "freshness")["provenance"], "sourced");
    assert_eq!(t["criteria_complete"], true);
    let t = s.score(&post("truecaller", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&t, "flow")["provenance"], "unknown");
    assert_eq!(t["unknown_factors"], json!(["flow", "si_wave", "spacex_path"]));
    assert_eq!(t["criteria_complete"], false);
    assert_eq!(t["meets_known_criteria_pct"], 100.0);
    assert_eq!(t["meets_criteria_pct"], 50.0);
}

#[test]
fn outcome_v2_labels_every_fact_and_marks_unknowns() {
    let v1 = json!({"company": "Acme", "role": "Product Engineer", "outcome": "rejected", "at": "2026-09-01",
        "location": "Stockholm", "location_basis": "assumed: applied from Sweden"});
    let v2 = migrate_outcome(&v1);
    assert_eq!(v2["schema"], OUTCOME_SCHEMA);
    assert_eq!(
        v2["location"],
        json!({"value": "Stockholm", "source": "assumed: applied from Sweden", "confidence": 0.3, "estimate": true})
    );
    for k in ["remote", "stage", "posting_text"] {
        assert_eq!(v2[k]["value"], Value::Null, "{k}");
        assert_eq!(v2[k]["source"], "unknown", "{k}");
        assert_eq!(v2[k]["confidence"], 0.0, "{k}");
    }
    assert_eq!(v2["stage"]["note"], "rejected; furthest stage reached not recorded");
    assert_eq!(migrate_outcome(&v2), v2, "v2 passes through");
    let stated = migrate_outcome(
        &json!({"company": "A", "role": "r", "outcome": "waiting", "location": "Berlin", "remote": false, "posting_text": "TypeScript"}),
    );
    assert_eq!(stated["location"]["confidence"], 0.8);
    assert_eq!(stated["location"]["estimate"], false);
    assert_eq!(stated["remote"]["value"], false);
    assert_eq!(stated["stage"]["value"], "applied");
    assert_eq!(stated["posting_text"]["confidence"], 1.0);
    for (o, st) in [("interview", json!("interview")), ("offer", json!("offer")), ("other", Value::Null)] {
        assert_eq!(migrate_outcome(&json!({"outcome": o}))["stage"]["value"], st, "{o}");
    }
    assert_eq!(migrate_outcome(&json!({}))["outcome"], "unknown");
}

#[test]
fn eval_reads_v2_location_and_posting_text() {
    let s = scorer();
    let row = |loc: Value, text: Value| {
        json!([{"schema": OUTCOME_SCHEMA, "company": "acme", "role": "Product Engineer", "outcome": "rejected",
        "location": {"value": loc, "source": "x", "confidence": 1.0, "estimate": false},
        "remote": {"value": null, "source": "unknown", "confidence": 0.0, "estimate": false},
        "stage": {"value": null, "source": "unknown", "confidence": 0.0, "estimate": false},
        "posting_text": {"value": text, "source": "x", "confidence": 1.0, "estimate": false}}])
    };
    let known = eval_outcomes(&s, &row(json!("Stockholm"), json!("We need TypeScript and React.")), NOW).unwrap();
    let wr = |e: &Value| {
        e["rows"][0]["gates"].as_array().unwrap().iter().find(|g| g["name"] == "work_rights").unwrap()["pass"].clone()
    };
    assert_eq!(wr(&known), true);
    let rf = &known["rows"][0]["factors"][0];
    assert!(rf["basis"].as_str().unwrap().starts_with("description:"), "{rf}");
    let unk = eval_outcomes(&s, &row(Value::Null, Value::Null), NOW).unwrap();
    assert_eq!(wr(&unk), false);
}

#[test]
fn us_origin_pair_identical_but_hq_us_ranks_first() {
    let s = origin_scorer();
    let us = s.score(&post("usco", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    let se = s.score(&post("seco", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&us, "us_origin")["value"], 1.0);
    assert_eq!(factor(&us, "us_origin")["confidence"], 0.9);
    assert!(factor(&us, "us_origin")["basis"].as_str().unwrap().starts_with("HQ US: test"));
    assert_eq!(factor(&se, "us_origin")["value"], 0.0);
    assert_eq!(factor(&se, "us_origin")["met"], false);
    assert_eq!(factor(&se, "us_origin")["low_confidence_miss"], false);
    assert!(us["score"].as_f64().unwrap() > se["score"].as_f64().unwrap());
    let ranked = s
        .rank(
            &[
                post("seco", "Frontend Engineer", "Stockholm", None, 1),
                post("usco", "Frontend Engineer", "Stockholm", None, 1),
            ],
            NOW,
        )
        .unwrap();
    assert_eq!(ranked[0]["firm"], "usco");
    assert!(ordering_violations(&ranked).is_empty());
    let mut flipped = ranked.clone();
    flipped.swap(0, 1);
    assert_eq!(ordering_violations(&flipped), vec![("seco-x".to_string(), "usco-x".to_string())]);
    let uf = s.score(&post("usfounded", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&uf, "us_origin")["value"], 0.6);
    assert!(factor(&uf, "us_origin")["basis"].as_str().unwrap().starts_with("US-founded, HQ IE"));
}

#[test]
fn low_confidence_miss_cannot_flip_pass_to_fail() {
    let s = origin_scorer();
    let sure = s.score(&post("seco", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    let shaky = s.score(&post("shaky", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&shaky, "us_origin")["low_confidence_miss"], true);
    assert_eq!(factor(&shaky, "us_origin")["estimate"], true);
    // Same facts; the confident miss counts (3 of 7 met... over 7), the shaky one is left out (over 6).
    assert!(shaky["meets_criteria_pct"].as_f64().unwrap() > sure["meets_criteria_pct"].as_f64().unwrap());
    assert!((sure["meets_criteria_pct"].as_f64().unwrap() - 300.0 / 7.0).abs() < 1e-9, "{sure}");
    assert_eq!(shaky["meets_criteria_pct"], 50.0);
}

#[test]
fn joint_bonus_needs_both_flow_and_spacex_path() {
    let s = scorer();
    // xai: flow 3/5 = .6 (met .6), spacex direct 1.0 -> joint .6; cursor: flow .6, spacex high .75 -> .45.
    let x = s.score(&post("xai", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(x["joint_bonus"]["applied"], true);
    assert!((x["joint_bonus"]["value"].as_f64().unwrap() - 0.6).abs() < 1e-9);
    assert_eq!(x["joint_bonus"]["weight"], 0.1);
    // spacex: flow 1/5 misses -> no bonus even with a direct path.
    let sx = s.score(&post("spacex", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(sx["joint_bonus"]["applied"], false);
    assert_eq!(sx["joint_bonus"]["value"], 0.0);
    // mentimeter: flow .6 met, spacex low .25 misses -> no bonus.
    let m = s.score(&post("mentimeter", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(m["joint_bonus"]["applied"], false);
    let fv = |t: &Value, n: &str| factor(t, n)["value"].as_f64().unwrap_or(0.0);
    let w = |n: &str| factor(&x, n)["weight"].as_f64().unwrap();
    let names = ["role_fit", "city", "flow", "si_wave", "spacex_path", "freshness", "us_origin"];
    let den: f64 = names.iter().filter(|n| !factor(&x, n)["value"].is_null()).map(|n| w(n)).sum();
    let base: f64 = names.iter().map(|n| w(n) * fv(&x, n)).sum::<f64>() / den;
    assert!((x["score"].as_f64().unwrap() - (0.9 * base + 0.1 * 0.6)).abs() < 1e-9);
}

#[test]
fn weights_follow_his_revision() {
    let t = scorer().score(&post("xai", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    let w = |n: &str| factor(&t, n)["weight"].as_f64().unwrap();
    assert_eq!(
        [w("flow"), w("spacex_path"), w("us_origin"), w("role_fit"), w("si_wave"), w("city"), w("freshness")],
        [0.24, 0.22, 0.18, 0.16, 0.09, 0.06, 0.05]
    );
}

#[test]
fn eval_reports_origin_split_with_n() {
    let s = origin_scorer();
    let oc = json!([
        {"company": "usco", "role": "Frontend Engineer", "outcome": "interview", "location": "Stockholm"},
        {"company": "usco", "role": "Frontend Engineer", "outcome": "waiting", "location": "Stockholm"},
        {"company": "seco", "role": "Frontend Engineer", "outcome": "rejected", "location": "Stockholm"}
    ]);
    let e = eval_outcomes(&s, &oc, NOW).unwrap();
    let us = &e["origin_split"]["us_hq"];
    assert_eq!((us["n"].clone(), us["replied"].clone(), us["positive"].clone()), (json!(2), json!(1), json!(1)));
    assert_eq!(us["attention_rate"], 0.5);
    assert_eq!(us["insufficient_data"], true);
    let non = &e["origin_split"]["non_us"];
    assert_eq!(
        (non["n"].clone(), non["replied"].clone(), non["positive_rate"].clone()),
        (json!(1), json!(1), json!(0.0))
    );
}

#[test]
fn ordering_and_bonus_edges() {
    let s = origin_scorer();
    let us = s.score(&post("usco", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    let us2 = s.score(&post("usco", "Frontend Engineer", "Stockholm", None, 10), NOW).unwrap();
    // Two US-HQ postings in any order: never a violation.
    assert!(ordering_violations(&[us2.clone(), us.clone()]).is_empty());
    // Non-US above a US posting that is worse on freshness: not dominated, no violation.
    let se_fresh = s.score(&post("seco", "Frontend Engineer", "Stockholm", None, 0), NOW).unwrap();
    assert!(ordering_violations(&[se_fresh, us2]).is_empty());
    let half = s.score(&post("half", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert_eq!(factor(&half, "us_origin")["low_confidence_miss"], false, "0.5 is not below the bar");
    let c = scorer().score(&post("cursor", "Frontend Engineer", "Stockholm", None, 1), NOW).unwrap();
    assert!((c["joint_bonus"]["value"].as_f64().unwrap() - 0.45).abs() < 1e-9, "{c}");
}

#[test]
fn preference_freshness_uses_7_to_28_day_decay_and_derived_age_weighs_less() {
    let s = scorer();
    let at = |d| s.score(&post("elevenlabs", "Full-Stack Engineer", "Remote", Some(true), d), NOW).unwrap();
    assert_eq!(factor(&at(7), "freshness")["value"], 1.0);
    assert!((factor(&at(14), "freshness")["value"].as_f64().unwrap() - 2.0 / 3.0).abs() < 1e-12);
    let read = at(14);
    let mut p = post("elevenlabs", "Full-Stack Engineer", "Remote", Some(true), 14);
    p.published_at_source = Some("derived".into());
    let der = s.score(&p, NOW).unwrap();
    assert!(factor(&der, "freshness")["basis"].as_str().unwrap().contains("derived, confidence 0.5"));
    let (kr, kd) = (read["known_weight"].as_f64().unwrap(), der["known_weight"].as_f64().unwrap());
    assert!((kr - kd - 0.05 * 0.5).abs() < 1e-12, "derived freshness counts at half weight: {kr} vs {kd}");
    assert!(der["preference"]["coverage"].as_f64().unwrap() < read["preference"]["coverage"].as_f64().unwrap());
}
