//! Hiring-study fold: CET windows read as remote-OK from Stockholm in remote_from_se.
#![deny(dead_code, unused)]
use kanithanj_core::select::score::{Config, Scorer};
use kanithanj_core::sweep::Posting;
use serde_json::Value;
use std::path::PathBuf;

const NOW: &str = "2026-10-20T00:00:00+00:00";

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
/// A remote role listed in London, so work rights are "sponsor" and remote_from_se decides.
fn london_remote(location: &str, description: Option<&str>) -> Posting {
    Posting {
        posting_id: "cursor-x".into(),
        url: "https://example.test/cursor".into(),
        firm: "cursor".into(),
        title: "Backend Engineer".into(),
        source: "ashby".into(),
        fetched_at: NOW.into(),
        content_hash: String::new(),
        open: true,
        published_at: Some("2026-10-18T00:00:00+00:00".into()),
        location: Some(location.into()),
        country: None,
        remote: Some(true),
        work_permit: None,
        description: description.map(String::from),
        published_at_source: None,
        remote_from_se: None,
        evidence_path: None,
        evidence_sha256: None,
        extract_hint: None,
        evergreen: false,
    }
}
fn status(location: &str, description: Option<&str>) -> String {
    let t: Value = scorer().score(&london_remote(location, description), NOW).unwrap();
    t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "work_rights").unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn cet_in_location_counts_bare_and_within_three_hours() {
    for loc in [
        "London or Remote, CET",
        "London or Remote, CET ±1h",
        "London or Remote, CET ±2h",
        "London or Remote, CET ±3h",
        "London or Remote, CET +/- 2h",
        "London or Remote, CET±3 hours",
        "London or Remote, CET +-2 h",
        "London or Remote, cet +/-3hrs",
    ] {
        assert_eq!(status(loc, None), "remote_from_se_eligible", "{loc}");
    }
}

#[test]
fn wider_windows_and_other_timezones_in_location_stay_pending() {
    for loc in [
        "London or Remote, CET ±5h",
        "London or Remote, CET +/- 4 hours",
        "London or Remote, PST",
        "London or Remote, EST ±2h",
    ] {
        assert_eq!(status(loc, None), "pending_remote_eligibility", "{loc}");
    }
}

#[test]
fn description_counts_only_explicit_cet_phrases_when_location_is_silent() {
    for desc in [
        "Remote within CET ±2h of our office.",
        "We hire in CET±3 hours.",
        "Candidates in CET +/- 1h welcome.",
        "You should share CET hours with the team.",
        "Good CET overlap is required.",
    ] {
        assert_eq!(status("London", Some(desc)), "remote_from_se_eligible", "{desc}");
    }
}

#[test]
fn description_cet_without_an_explicit_phrase_stays_pending() {
    for desc in [
        "Our team meets at 10:00 CET.",
        "Remote, CET ±5h.",
        "Office hours are Central European Time.",
        "We work PST hours.",
    ] {
        assert_eq!(status("London", Some(desc)), "pending_remote_eligibility", "{desc}");
    }
}

#[test]
fn location_is_checked_before_description() {
    // A wider window in the location wins over a fitting phrase in the description.
    assert_eq!(status("London or Remote, CET ±5h", Some("Good CET overlap.")), "pending_remote_eligibility");
    // A fitting location still counts when the description says nothing.
    assert_eq!(status("London or Remote, CET ±2h", Some("Join us.")), "remote_from_se_eligible");
}

#[test]
fn stated_remote_from_se_still_wins() {
    let mut p = london_remote("London or Remote, CET ±5h", None);
    p.remote_from_se = Some(true);
    let t = scorer().score(&p, NOW).unwrap();
    let g = t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "work_rights").unwrap().clone();
    assert_eq!(g["status"], "remote_from_se_eligible", "{g}");
}
