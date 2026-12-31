//! c33 general expert layer: separate preference / general / combined scores, coverage, unknowns, veto, no double count.
use kanithanj_core::select::general::{
    age_confidence, combine, freshness, score_general, Age, GENERAL, PREFERENCE_FLOW_SIGNALS, SPEED_SIGNAL,
};
use kanithanj_core::select::score::{Config, Scorer};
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
fn scorer_with(companies: &str, general: Option<Value>) -> Scorer {
    let cfg = Config::load(
        &serde_json::from_str(&read("weights.json")).unwrap(),
        &read("cities.csv"),
        companies,
        &read("profile.public.jsonl"),
        &serde_json::from_str(&read("private.synthetic.json")).unwrap(),
    )
    .unwrap();
    Scorer::new(match general {
        Some(g) => cfg.with_general(&g),
        None => cfg,
    })
}
fn scorer(general: bool) -> Scorer {
    let g = general.then(|| serde_json::from_str(&read("general.synthetic.json")).unwrap());
    scorer_with(&read("companies.csv"), g)
}
fn post(firm: &str) -> Posting {
    let at = chrono::DateTime::parse_from_rfc3339(NOW).unwrap() - chrono::Duration::days(5);
    Posting {
        posting_id: format!("{firm}-x"),
        url: format!("https://example.test/{firm}"),
        firm: firm.into(),
        title: "Full-Stack Engineer".into(),
        source: "ashby".into(),
        fetched_at: NOW.into(),
        content_hash: String::new(),
        open: true,
        published_at: Some(at.to_rfc3339()),
        location: Some("Remote".into()),
        country: None,
        remote: Some(true),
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
fn cfg() -> Value {
    let w: Value = serde_json::from_str(&read("weights.json")).unwrap();
    w["general"].clone()
}

#[test]
fn default_weights_match_spec_and_sum_to_one() {
    let c = cfg();
    let want = [
        ("skill_match", 0.20),
        ("hire_likelihood", 0.15),
        ("niche_fit", 0.15),
        ("comp_stability", 0.15),
        ("location_visa", 0.10),
        ("growth", 0.10),
        ("process_cost", 0.10),
        ("culture", 0.05),
    ];
    for ((n, w), (gn, gw, _)) in want.iter().zip(GENERAL.iter()) {
        assert_eq!(n, gn);
        assert_eq!(w, gw);
        assert_eq!(c["weights"][n].as_f64(), Some(*w));
    }
    let s: f64 = GENERAL.iter().map(|g| g.1).sum();
    assert!((s - 1.0).abs() < 1e-12);
    assert_eq!(c["blend"], json!({"preference": 0.5, "general": 0.5}));
}

#[test]
fn every_surface_field_has_three_separate_scores_with_coverage_and_factors_used() {
    let t = scorer(true).score(&post("elevenlabs"), NOW).unwrap();
    for k in ["preference", "general", "combined"] {
        assert!(t[k]["score"].is_number(), "{k}: {t}");
        let c = t[k]["coverage"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&c));
        assert!(!t[k]["factors_used"].as_array().unwrap().is_empty());
    }
    assert_eq!(t["preference_score"], t["preference"]["score"]);
    assert_eq!(t["general_score"], t["general"]["score"]);
    assert_eq!(t["combined_score"], t["combined"]["score"]);
    // general: skill 0.8 (w .20), hire (fresh from posting age) 1.0 (w .15), process rounds only 0.6 (w .10), culture 0.7 (w .05)
    let g = t["general"]["score"].as_f64().unwrap();
    let want = (0.2 * 0.8 + 0.15 * 1.0 + 0.1 * 0.6 + 0.05 * 0.7) / 0.5;
    assert!((g - want).abs() < 1e-12, "{g} vs {want}");
    assert!((t["general"]["coverage"].as_f64().unwrap() - 0.5).abs() < 1e-12);
    let p = t["preference"]["score"].as_f64().unwrap();
    assert!((t["combined"]["score"].as_f64().unwrap() - (0.5 * p + 0.5 * g)).abs() < 1e-12);
    let used = t["combined"]["factors_used"].as_array().unwrap();
    assert!(used.contains(&json!("general.skill_match")) && used.contains(&json!("preference.flow")));
}

#[test]
fn unknown_layer_is_unknown_not_guessed_and_combined_falls_back_with_low_coverage() {
    let t = scorer(false).score(&post("elevenlabs"), NOW).unwrap();
    assert_eq!(t["general"]["score"], Value::Null);
    assert_eq!(t["general"]["coverage"], 0.0);
    assert_eq!(t["general"]["unknown_factors"].as_array().unwrap().len(), 8);
    assert_eq!(t["combined"]["score"], t["preference"]["score"]);
    let pc = t["preference"]["coverage"].as_f64().unwrap();
    assert!((t["combined"]["coverage"].as_f64().unwrap() - pc / 2.0).abs() < 1e-12);
}

#[test]
fn hard_red_flag_vetoes_general_and_combined() {
    let t = scorer(true).score(&post("cursor"), NOW).unwrap();
    assert_eq!(t["general"]["vetoed"], true);
    assert_eq!(t["general_score"], 0.0);
    assert_eq!(t["combined_score"], 0.0);
    assert!(t["preference_score"].as_f64().unwrap() > 0.0);
}

#[test]
fn blend_is_configurable() {
    let mut c = cfg();
    c["blend"] = json!({"preference": 0.0, "general": 1.0});
    let g = json!({"score": 0.4, "vetoed": false});
    assert_eq!(combine(&c, Some(0.9), &g), Some(0.4));
    assert_eq!(combine(&c, None, &json!({"score": null})), None);
}

#[test]
fn process_cost_and_preference_flow_never_read_the_same_signal() {
    // 1. Names: no general sub-input is the preference flow column, and speed is deferred when flow is known.
    for (_, _, subs) in GENERAL {
        for s in subs {
            for f in PREFERENCE_FLOW_SIGNALS {
                assert!(!f.ends_with(&format!(":{s}")), "{s} shared with {f}");
            }
        }
    }
    let facts =
        json!({"process_cost": {"rounds": {"value": 0.5, "basis": "t"}, SPEED_SIGNAL: {"value": 1.0, "basis": "t"}}});
    let with_flow = score_general(&cfg(), Some(&facts), None, true);
    let pc = with_flow["factors"].as_array().unwrap().iter().find(|f| f["name"] == "process_cost").unwrap();
    assert_eq!(pc["value"], 0.5, "time_to_offer must not count when flow is known: {pc}");
    assert_eq!(pc["inputs"][2]["status"], "deferred_to_preference_flow");
    let no_flow = score_general(&cfg(), Some(&facts), None, false);
    let pc2 = no_flow["factors"].as_array().unwrap().iter().find(|f| f["name"] == "process_cost").unwrap();
    assert_eq!(pc2["value"], 0.75);
    // 2. Behaviour: changing the flow column moves preference only; changing process facts moves general only.
    let base = read("companies.csv");
    let fast = base.replace("elevenlabs,yes,4,", "elevenlabs,yes,5,");
    assert_ne!(base, fast);
    let g: Value = serde_json::from_str(&read("general.synthetic.json")).unwrap();
    let a = scorer_with(&base, Some(g.clone())).score(&post("elevenlabs"), NOW).unwrap();
    let b = scorer_with(&fast, Some(g.clone())).score(&post("elevenlabs"), NOW).unwrap();
    assert_ne!(a["preference_score"], b["preference_score"]);
    assert_eq!(a["general"], b["general"]);
    let mut g2 = g.clone();
    g2["postings"]["elevenlabs"]["process_cost"]["rounds"]["value"] = json!(0.1);
    let c = scorer_with(&base, Some(g2)).score(&post("elevenlabs"), NOW).unwrap();
    assert_eq!(a["preference"], c["preference"]);
    assert_ne!(a["general_score"], c["general_score"]);
}

fn hire(g: &Value) -> &Value {
    g["factors"].as_array().unwrap().iter().find(|f| f["name"] == "hire_likelihood").unwrap()
}

#[test]
fn freshness_decays_linearly_from_7_to_28_days() {
    assert_eq!(freshness(0), 1.0);
    assert_eq!(freshness(7), 1.0);
    assert!((freshness(14) - 2.0 / 3.0).abs() < 1e-12);
    assert!((freshness(21) - 1.0 / 3.0).abs() < 1e-12);
    assert_eq!(freshness(28), 0.0);
    assert_eq!(freshness(90), 0.0);
}

#[test]
fn freshness_alone_flags_hire_likelihood_as_thin() {
    let facts = json!({"location_visa": {"stockholm_or_eu_remote": {"value": 1.0, "basis": "t"}}});
    let g = score_general(&cfg(), Some(&facts), Some(Age { days: 10, source: "read" }), false);
    assert_eq!(hire(&g)["thin_coverage"], true, "{g}");
    let facts2 = json!({"hire_likelihood": {"seniority_fit": {"value": 1.0, "basis": "t"}}});
    let g2 = score_general(&cfg(), Some(&facts2), Some(Age { days: 10, source: "read" }), false);
    assert_eq!(hire(&g2)["thin_coverage"], false);
}

#[test]
fn derived_age_has_lower_confidence_weight_and_coverage() {
    let facts = json!({"skill_match": {"must_have_overlap": {"value": 0.5, "basis": "t"}}});
    let read = score_general(&cfg(), Some(&facts), Some(Age { days: 7, source: "read" }), false);
    let der = score_general(&cfg(), Some(&facts), Some(Age { days: 7, source: "derived" }), false);
    assert_eq!(age_confidence(&cfg(), "derived"), 0.5);
    assert_eq!(hire(&read)["confidence"], 1.0);
    assert_eq!(hire(&der)["confidence"], 0.5);
    assert_eq!(hire(&der)["inputs"][1]["source"], "age_derived");
    assert!(der["coverage"].as_f64().unwrap() < read["coverage"].as_f64().unwrap());
    // skill 0.5 (w .20) + hire 1.0 (w .15 * conf): derived pulls less toward 1.0
    let want = (0.2 * 0.5 + 0.075 * 1.0) / 0.275;
    assert!((der["score"].as_f64().unwrap() - want).abs() < 1e-12);
    let mut p = post("elevenlabs");
    p.published_at_source = Some("derived".into());
    let t = scorer(true).score(&p, NOW).unwrap();
    assert_eq!(t["fields"]["published_at"]["confidence"], "derived");
}

#[test]
fn member_of_technical_staff_passes_title_rule() {
    let mut p = post("modal");
    p.title = "Member of Technical Staff - SDK".into();
    let t = scorer(false).score(&p, NOW).unwrap();
    let g = t["gates"].as_array().unwrap().iter().find(|g| g["name"] == "title_family").unwrap();
    assert_eq!(g["pass"], true, "{g}");
}

fn london(remote: Option<bool>, title: &str) -> Posting {
    let mut p = post("cursor");
    p.title = title.into();
    p.location = Some("London".into());
    p.remote = remote;
    p
}
fn gate<'a>(t: &'a Value, n: &str) -> &'a Value {
    t["gates"].as_array().unwrap().iter().find(|g| g["name"] == n).unwrap()
}
fn locv(t: &Value) -> &Value {
    t["general"]["factors"].as_array().unwrap().iter().find(|f| f["name"] == "location_visa").unwrap()
}

#[test]
fn stated_remote_from_se_role_listed_in_london_is_eligible_with_soft_penalty() {
    let mut p = london(Some(true), "Forward Deployed Engineer - EMEA");
    p.remote_from_se = Some(true);
    let t = scorer(true).score(&p, NOW).unwrap();
    let g = gate(&t, "work_rights");
    assert_eq!(g["pass"], true, "{g}");
    assert_eq!(g["status"], "remote_from_se_eligible");
    assert!(g["detail"].as_str().unwrap().contains("soft penalty"));
    let f = locv(&t);
    // visa 0 (w1) + remote 1 (w2) + tz London -1h -> 1 - 1/8 (w1) = 2.875 / 4; weight 0.10 x boost 2.
    assert!((f["value"].as_f64().unwrap() - 2.875 / 4.0).abs() < 1e-12, "{f}");
    assert_eq!(f["weight"], 0.2);
    assert_eq!(t["fields"]["remote_from_se"]["confidence"], "remote_from_se_eligible");
    assert_eq!(t["work_rights"], "pass");
}

#[test]
fn unknown_remote_keeps_hard_check_marked_pending_and_never_guesses() {
    let t = scorer(true).score(&london(None, "Forward Deployed Engineer"), NOW).unwrap();
    let g = gate(&t, "work_rights");
    assert_eq!(g["pass"], false);
    assert_eq!(g["status"], "pending_remote_eligibility");
    assert!(g["detail"].as_str().unwrap().contains("pending remote eligibility"));
    let f = locv(&t);
    let r = f["inputs"].as_array().unwrap().iter().find(|i| i["name"] == "remote_from_se").unwrap();
    assert_eq!(r["status"], "unknown");
    assert_eq!(r["value"], Value::Null);
    // "London, remote allowed" with EMEA only in the job title: pending, never inferred from the title.
    let t2 = scorer(true).score(&london(Some(true), "Forward Deployed Engineer - EMEA"), NOW).unwrap();
    assert_eq!(gate(&t2, "work_rights")["status"], "pending_remote_eligibility");
    assert_eq!(gate(&t2, "work_rights")["pass"], false);
    // A remote scope in the location field does count.
    let mut p4 = london(Some(true), "Forward Deployed Engineer");
    p4.location = Some("London or Remote - EMEA".into());
    assert_eq!(gate(&scorer(true).score(&p4, NOW).unwrap(), "work_rights")["status"], "remote_from_se_eligible");
    // on-site London: visa required, hard check fails
    let t3 = scorer(true).score(&london(Some(false), "Forward Deployed Engineer - EMEA"), NOW).unwrap();
    assert_eq!(gate(&t3, "work_rights")["status"], "visa_required");
    // Row mark for views: pass | fail | pending, from the same hard check.
    assert_eq!(t["work_rights"], "pending");
    assert_eq!(t2["work_rights"], "pending");
    assert_eq!(t3["work_rights"], "fail");
    assert_eq!(gate(&t3, "work_rights")["pass"], false);
}

#[test]
fn remote_and_close_timezone_largely_offset_the_visa_penalty() {
    let c = cfg();
    let close = kanithanj_core::select::general::tz_closeness(&c, -1.0);
    let far = kanithanj_core::select::general::tz_closeness(&c, -9.0);
    assert!((close - 0.875).abs() < 1e-12);
    assert_eq!(far, 0.0);
    let mut n = london(Some(true), "Engineer");
    n.remote_from_se = Some(true);
    let near = scorer(true).score(&n, NOW).unwrap();
    let mut p = london(Some(true), "Engineer");
    p.remote_from_se = Some(true);
    p.location = Some("San Francisco".into());
    let sf = scorer(true).score(&p, NOW).unwrap();
    let (a, b) = (locv(&near)["value"].as_f64().unwrap(), locv(&sf)["value"].as_f64().unwrap());
    assert!(a > 0.7 && b < a, "{a} {b}");
}

#[test]
fn visa_remote_rule_counts_remote_and_timezone_once() {
    // facts give stockholm_or_eu_remote and timezone_family; for a visa role they are superseded, not added.
    let g = json!({"postings": {"cursor": {"location_visa": {
        "stockholm_or_eu_remote": {"value": 1.0, "basis": "t"},
        "timezone_family": {"value": 1.0, "basis": "t"}}}}});
    let mut lp = london(Some(true), "FDE");
    lp.remote_from_se = Some(true);
    let t = scorer_with(&read("companies.csv"), Some(g)).score(&lp, NOW).unwrap();
    let f = locv(&t);
    for n in ["stockholm_or_eu_remote", "timezone_family"] {
        let i = f["inputs"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap();
        assert_eq!(i["status"], "superseded_by_visa_remote", "{i}");
    }
    assert!((f["value"].as_f64().unwrap() - 2.875 / 4.0).abs() < 1e-12);
    // A Swedish role is untouched: facts count as before, no boost.
    let mut se = post("elevenlabs");
    se.location = Some("Stockholm".into());
    let t2 = scorer(true).score(&se, NOW).unwrap();
    assert_eq!(t2["general"]["visa_remote"]["needs_visa"], false);
    assert_eq!(locv(&t2)["weight"], 0.1);
}

#[test]
fn ranked_row_carries_thin_mark_from_general_layer() {
    for firm in ["elevenlabs", "modal", "cursor"] {
        let t = scorer(true).score(&post(firm), NOW).unwrap();
        let any = t["general"]["factors"].as_array().unwrap().iter().any(|f| f["thin_coverage"] == true);
        assert_eq!(t["thin"], any, "{firm}");
        assert!(t["thin"].is_boolean());
    }
}
