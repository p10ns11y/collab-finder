//! Hiring-study fold: role-fit title keywords, hidden skill pairing, and FDE freshness.
#![deny(dead_code, unused)]
use kanithanj_core::select::score::{has_skill_pairing, Config, Scorer};
use kanithanj_core::sweep::Posting;
use serde_json::Value;
use std::path::PathBuf;

const NOW: &str = "2026-12-31T00:00:00+00:00";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection")
}
fn read(n: &str) -> String {
    std::fs::read_to_string(dir().join(n)).unwrap()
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
fn pairing_scorer() -> Scorer {
    let profile = format!(
        "{}\n{}\n{}",
        read("profile.public.jsonl").trim_end(),
        r#"{"kind":"node","id":"skill:sql","type":"Skill","label":"SQL","visibility":"public","confidence":0.9,"tier":"core","aliases":["sql","postgres"]}"#,
        r#"{"kind":"node","id":"skill:llm","type":"Skill","label":"LLM","visibility":"public","confidence":0.9,"tier":"core","aliases":["llm","llms"]}"#,
    );
    let cfg = Config::load(
        &serde_json::from_str(&read("weights.json")).unwrap(),
        &read("cities.csv"),
        &read("companies.csv"),
        &profile,
        &serde_json::from_str(&read("private.synthetic.json")).unwrap(),
    )
    .unwrap();
    Scorer::new(cfg)
}
fn post(id: &str, title: &str, days_old: Option<i64>, description: Option<&str>) -> Posting {
    let published_at = days_old.map(|d| {
        let at = chrono::DateTime::parse_from_rfc3339(NOW).unwrap() - chrono::Duration::days(d);
        at.to_rfc3339()
    });
    Posting {
        posting_id: id.into(),
        url: format!("https://example.test/{id}"),
        firm: "elevenlabs".into(),
        title: title.into(),
        source: "ashby".into(),
        fetched_at: NOW.into(),
        content_hash: String::new(),
        open: true,
        published_at,
        location: Some("Stockholm".into()),
        country: None,
        remote: Some(true),
        work_permit: None,
        description: description.map(str::to_string),
        published_at_source: None,
        remote_from_se: None,
        evidence_path: None,
        evidence_sha256: None,
        extract_hint: None,
        evergreen: false,
    }
}

#[test]
fn role_fit_title_keywords_match_agentic_consumer_experience() {
    let s = scorer();
    let hit =
        s.score(&post("hit", "Senior Product Engineer, Agentic Consumer Experience", Some(1), None), NOW).unwrap();
    let miss = s.score(&post("miss", "Account Executive", Some(1), None), NOW).unwrap();
    let family = |t: &Value| {
        t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "title_family").unwrap()["pass"] == true
    };
    assert!(family(&hit), "{hit}");
    assert!(!family(&miss), "{miss}");
    for title in ["AI Implementation Specialist", "AI Solutions Engineer", "Engineer, Agentic Consumer"] {
        let t = s.score(&post("kw", title, Some(1), None), NOW).unwrap();
        assert!(family(&t), "{title}: {t}");
    }
}

#[test]
fn shared_skill_pairing_ranks_higher_and_stays_out_of_the_trace() {
    let s = pairing_scorer();
    let shared = post("shared", "Software Engineer, Python LLM SQL TypeScript", Some(1), None);
    let plain = post("plain", "Software Engineer, Python SQL TypeScript", Some(1), None);
    assert!(has_skill_pairing("Python LLM SQL TypeScript"));
    assert!(!has_skill_pairing("Python SQL TypeScript"));
    assert!(!has_skill_pairing("Python LLM SQL TS"));
    let ranked = s.rank(&[plain.clone(), shared.clone()], NOW).unwrap();
    let ids: Vec<&str> = ranked.iter().map(|t| t["posting_id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["shared", "plain"], "{ranked:?}");
    let a = s.score(&shared, NOW).unwrap();
    let b = s.score(&plain, NOW).unwrap();
    assert_eq!(a["combined_score"], b["combined_score"]);
    let blob = format!("{a}{b}");
    assert!(!blob.to_lowercase().contains("pairing"), "{blob}");
    for t in [&a, &b] {
        for f in t["factors"].as_array().unwrap() {
            let name = f["name"].as_str().unwrap_or("");
            let basis = f["basis"].as_str().unwrap_or("");
            assert!(!name.to_lowercase().contains("pair"), "{f}");
            assert!(!basis.to_lowercase().contains("pair"), "{f}");
        }
    }
}

#[test]
fn stale_and_unknown_fde_rows_rank_after_fresh_rows_and_stay() {
    let s = scorer();
    let posts = vec![
        post("fresh-a", "Software Engineer", Some(2), None),
        post("fde-3", "Forward Deployed Engineer", Some(3), None),
        post("fresh-b", "Full-Stack Engineer", Some(1), None),
        post("fde-10", "Forward Deployed Engineer", Some(10), None),
        post("fde-40", "Forward Deployed Engineer", Some(40), None),
        post("old-swe", "Software Engineer", Some(40), None),
        post("fde-unk", "Forward Deployed Engineer", None, None),
        post("unk-swe", "Software Engineer", None, None),
    ];
    let ranked = s.rank(&posts, NOW).unwrap();
    let ids: Vec<&str> = ranked.iter().map(|t| t["posting_id"].as_str().unwrap()).collect();
    let passed = |id: &str| ranked.iter().find(|t| t["posting_id"] == id).unwrap()["gates_passed"] == true;
    for id in ["fresh-a", "fresh-b", "fde-3", "fde-10"] {
        assert!(passed(id), "{id} {ranked:?}");
    }
    for id in ["fde-40", "old-swe", "fde-unk", "unk-swe"] {
        assert!(!passed(id), "{id} {ranked:?}");
    }
    let pos = |id: &str| ids.iter().position(|x| *x == id).unwrap();
    assert!(pos("fde-3") < pos("fde-10"), "{ids:?}");
    assert!(pos("fresh-a") < pos("fde-10"), "{ids:?}");
    assert!(pos("fresh-b") < pos("fde-10"), "{ids:?}");
    assert!(pos("fde-10") < pos("fde-40"), "{ids:?}");
    assert!(pos("fde-10") < pos("old-swe"), "{ids:?}");
}
