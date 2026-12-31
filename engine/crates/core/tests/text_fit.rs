//! text_fit: prepare's fallback score from posting text plus profile and claims.
use kanithanj_core::select::text_fit::{
    components_markdown, compute, compute_with, default_weights, scores_file_entry, FitContext, ProfileFacts,
};
use kanithanj_core::sweep::Posting;
use serde_json::Value;
use std::path::PathBuf;

fn fx(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text-fit").join(name)
}

fn read(name: &str) -> String {
    std::fs::read_to_string(fx(name)).unwrap()
}

fn posting(name: &str) -> Posting {
    serde_json::from_str(&read(name)).unwrap()
}

fn facts() -> ProfileFacts {
    ProfileFacts::from_value(&serde_json::from_str::<Value>(&read("profile.facts.json")).unwrap())
}

fn ctx(p: &Posting) -> FitContext {
    FitContext { location: p.location.clone(), remote: p.remote, firm: Some(p.firm.clone()), facts: facts() }
}

fn scored(name: &str) -> kanithanj_core::select::text_fit::TextFit {
    let p = posting(name);
    compute_with(
        &p.title,
        p.description.as_deref(),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
        &ctx(&p),
    )
    .unwrap()
}

#[test]
fn description_overlap_is_required_has_over_required_mentioned() {
    let p = posting("posting-described.json");
    let fit =
        compute(&p.title, p.description.as_deref(), Some(&read("profile.public.jsonl")), None, &default_weights())
            .unwrap();
    // TS + React possessed (required-section core); Kubernetes lacked (penalty only); Go is nice-to-have.
    // Skills 46/50 + inferred product domain 25 − required-core miss 8 = 63. Seniority omitted (no facts).
    assert_eq!(fit.score, Some(63.0), "{fit:?}");
    assert_eq!(fit.kind, "text_fit");
    assert_eq!(fit.unknown_reason, None);
    assert_eq!(fit.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]));
    assert_eq!(fit.skills["required"]["lacks"], serde_json::json!(["vocab:kubernetes"]));
    assert_eq!(fit.skills["nice"]["lacks"], serde_json::json!(["vocab:go"]));
    assert!(fit.basis.contains("description"), "{}", fit.basis);
    assert_eq!(fit.components["skills"]["score"], 46.0);
    assert_eq!(fit.components["penalty_total"], 8.0);
    assert_eq!(fit.components["skills"]["known"], true);
}

#[test]
fn claims_can_mark_a_vocab_skill_as_possessed() {
    let p = posting("posting-described.json");
    let fit = compute(
        &p.title,
        p.description.as_deref(),
        Some(&read("profile.public.jsonl")),
        Some(&read("cv-claims.md")),
        &default_weights(),
    )
    .unwrap();
    // Claims mention Kubernetes; remaining nice-to-have Go keeps skills off a bare 50. 47 + domain 25 = 72.
    assert_eq!(fit.score, Some(72.0), "{fit:?}");
    assert_eq!(fit.skills["required"]["lacks"], serde_json::json!([]));
    assert!(fit.skills["required"]["has"].as_array().unwrap().iter().any(|x| x == "vocab:kubernetes"));
}

#[test]
fn title_family_share_when_no_description() {
    let p = posting("posting-title-only.json");
    let fit =
        compute(&p.title, p.description.as_deref(), Some(&read("profile.public.jsonl")), None, &default_weights())
            .unwrap();
    // Product family skills typescript + react, both in the public graph, scaled 0.7 then capped.
    assert_eq!(fit.family.as_deref(), Some("product"));
    assert_eq!(fit.score, Some(50.0), "{fit:?}");
    assert!(fit.basis.starts_with("title family"), "{}", fit.basis);
    assert!(fit.basis.contains("low-confidence"), "{}", fit.basis);
    assert_eq!(fit.components["skills"]["score"], 35.0);
    assert_eq!(fit.components["confidence"], "low");
    assert_eq!(fit.components["title_only_capped"], true);
}

#[test]
fn unknown_without_profile_or_claims() {
    let p = posting("posting-described.json");
    let fit = compute(&p.title, p.description.as_deref(), None, None, &default_weights()).unwrap();
    assert_eq!(fit.score, None);
    assert_eq!(fit.unknown_reason.as_deref(), Some("no profile or claims to score against"));
}

#[test]
fn unknown_when_title_has_no_family_and_description_names_no_skill() {
    let fit = compute(
        "Wizard",
        Some("A kind team and great snacks."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
    )
    .unwrap();
    assert_eq!(fit.score, None, "{fit:?}");
    assert_eq!(fit.unknown_reason.as_deref(), Some("posting text names no scoreable skills and no title family"));
}

#[test]
fn generated_scores_file_matches_ranker_shape() {
    let p = posting("posting-title-only.json");
    let fit = compute(&p.title, None, Some(&read("profile.public.jsonl")), None, &default_weights()).unwrap();
    let doc = scores_file_entry("acme-title", &fit);
    assert_eq!(doc["scores"]["acme-title"]["score"], 50.0);
    assert_eq!(doc["scores"]["acme-title"]["kind"], "text_fit");
    assert!(doc["scores"]["acme-title"]["basis"].as_str().unwrap().starts_with("title family"));
    assert!(doc["scores"]["acme-title"]["components"]["skills"]["score"].is_number());
}

#[test]
fn refuses_a_non_public_profile_node() {
    let err = compute(
        "Product Engineer",
        None,
        Some(r#"{"id":"x","type":"Skill","visibility":"private","label":"X"}"#),
        None,
        &default_weights(),
    )
    .unwrap_err();
    assert!(err.contains("non-public"), "{err}");
}

#[test]
fn fixture_postings_deserialize() {
    let _: Value = serde_json::from_str(&read("posting-described.json")).unwrap();
    let _: Posting = posting("posting-described.json");
    let _: Posting = posting("posting-title-only.json");
    let _: Posting = posting("posting-strong.json");
    let _: Posting = posting("posting-missing-req.json");
    let _: Posting = posting("posting-seniority.json");
    let _: Posting = posting("posting-weak.json");
}

#[test]
fn breakdown_orders_strong_missing_requirement_seniority_and_weak() {
    let strong = scored("posting-strong.json");
    let missing = scored("posting-missing-req.json");
    let seniority = scored("posting-seniority.json");
    let weak = scored("posting-weak.json");

    let s = strong.score.expect("strong");
    let m = missing.score.expect("missing");
    let j = seniority.score.expect("seniority");
    let w = weak.score.expect("weak");
    assert!(s > m, "strong {s} should beat missing-requirement {m}; strong={strong:?} missing={missing:?}");
    assert!(
        m > j,
        "missing-requirement {m} should beat seniority mismatch {j}; missing={missing:?} seniority={seniority:?}"
    );
    assert!(j > w, "seniority mismatch {j} should beat weak {w}; seniority={seniority:?} weak={weak:?}");
    assert!((85.0..100.0).contains(&s), "strong fit should be clearly high but not a bare 100, got {s} {strong:?}");
    assert!(w <= 25.0, "weak fit should be clearly low, got {w} {weak:?}");

    let pens = |fit: &kanithanj_core::select::text_fit::TextFit| -> Vec<String> {
        fit.components["penalties"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["reason"].as_str().map(String::from))
            .collect()
    };
    assert!(pens(&missing).iter().any(|r| r == "swedish required"), "{missing:?}");
    assert!(pens(&seniority).iter().any(|r| r.contains("seniority mismatch")), "{seniority:?}");
    assert_eq!(weak.components["skills"]["score"], 0.0, "{weak:?}");
    assert_eq!(weak.components["domain"]["score"], 0.0, "{weak:?}");

    let md = components_markdown(&strong);
    assert!(md.contains("- Skills:"), "{md}");
    assert!(md.contains("- Seniority:"), "{md}");
    assert!(md.contains("- Domain:"), "{md}");
    assert!(md.contains("- Total:"), "{md}");
}

#[test]
fn compute_is_deterministic_across_repeated_calls() {
    let a = scored("posting-strong.json");
    let b = scored("posting-strong.json");
    assert_eq!(a, b);
}

#[test]
fn title_only_product_fullstack_frontend_are_low_confidence_and_capped() {
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    for title in ["Product Engineer", "Fullstack Engineer", "Frontend Engineer"] {
        let fit = compute(title, None, Some(&profile), None, &w).unwrap();
        let s = fit.score.unwrap_or_else(|| panic!("{title} unknown: {fit:?}"));
        assert!(s <= 50.0, "{title} title-only scored {s}, expected cap at 50: {fit:?}");
        assert_ne!(s, 100.0, "{title} must not saturate at 100");
        assert_eq!(fit.components["confidence"], "low", "{title}: {fit:?}");
        let reason = fit.components["confidence_reason"].as_str().unwrap_or("");
        assert!(reason.contains("title only"), "{title}: {reason}");
        assert!(fit.basis.contains("low-confidence"), "{title}: {}", fit.basis);
        let md = components_markdown(&fit);
        assert!(md.contains("Confidence: low"), "{title}: {md}");
        assert!(md.contains("Title-only cap:") || s < 50.0, "{title}: {md}");
    }
    // Matching seniority/domain facts must not lift a title-only posting over the cap.
    let p = posting("posting-title-only.json");
    let fit = compute_with(&p.title, None, Some(&profile), None, &w, &ctx(&p)).unwrap();
    assert!(fit.score.expect("title-only") <= 50.0, "{fit:?}");
    assert_eq!(fit.components["confidence"], "low");
}

#[test]
fn seniority_term_moves_score_for_the_same_skills() {
    let desc = Some("Requirements: TypeScript, React.");
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let base = FitContext { facts: facts(), remote: Some(true), ..FitContext::default() };
    let score_for = |title: &str| compute_with(title, desc, Some(&profile), None, &w, &base).unwrap();
    let senior = score_for("Senior Product Engineer");
    let unspecified = score_for("Product Engineer");
    let junior = score_for("Junior Product Engineer");
    let s = senior.score.expect("senior");
    let u = unspecified.score.expect("unspecified");
    let j = junior.score.expect("junior");
    assert!(s > u, "senior {s} should beat unspecified {u}; senior={senior:?} unspecified={unspecified:?}");
    assert!(u > j, "unspecified {u} should beat junior {j}; unspecified={unspecified:?} junior={junior:?}");
    assert_ne!(
        senior.components["seniority"]["score"], junior.components["seniority"]["score"],
        "seniority component must move: senior={senior:?} junior={junior:?}"
    );
}

#[test]
fn ts_react_and_k8s_uses_weighted_core_peripheral_not_unweighted_two_thirds() {
    let fit = compute(
        "Product Engineer",
        Some("Requirements: TypeScript, React and Kubernetes."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
    )
    .unwrap();
    // Possessed required skills score 50; the lacked required skill is a core penalty of 8, not
    // another cut in the ratio. Domain 25. Total 67 — same number as old unweighted 2/3 of 100,
    // but the components show skills 50 + domain 25 − required-core 8.
    assert_eq!(fit.score, Some(67.0), "{fit:?}");
    assert_eq!(fit.components["skills"]["score"], 50.0, "{fit:?}");
    assert_ne!(fit.components["skills"]["score"], 67.0);
    assert!(fit.components["skills"]["note"].as_str().unwrap_or("").contains("required-section core"), "{fit:?}");
    assert_eq!(fit.components["penalty_total"], 8.0, "{fit:?}");
    assert_eq!(fit.components["domain"]["score"], 25.0, "{fit:?}");
    let pens = fit.components["penalties"].as_array().cloned().unwrap_or_default();
    assert!(
        pens.iter().any(|p| p["reason"] == "lacked required core vocab:kubernetes" && p["amount"] == 8.0),
        "{fit:?}"
    );
    assert_eq!(fit.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]));
    assert_eq!(fit.skills["required"]["lacks"], serde_json::json!(["vocab:kubernetes"]));
}

#[test]
fn unrelated_stack_stays_low_but_explains_components() {
    let fit = compute(
        "Java Backend Engineer",
        Some("Requirements: Java, Scala and Kotlin."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
    )
    .unwrap();
    let s = fit.score.expect("unrelated stack should still produce an explained score");
    assert!(s <= 25.0, "unrelated stack should stay low, got {s} {fit:?}");
    assert_eq!(fit.components["skills"]["score"], 0.0, "{fit:?}");
    let md = components_markdown(&fit);
    assert!(md.contains("- Skills:"), "must explain components, not a bare {s}: {md}");
    assert!(md.contains("- Total:"), "{md}");
    assert!(md.contains("Penalties:") || md.contains("lacked"), "{md}");
    assert!(fit.components["penalties"].as_array().map(|a| !a.is_empty()).unwrap_or(false), "{fit:?}");
}

fn has_penalty(fit: &kanithanj_core::select::text_fit::TextFit, needle: &str) -> bool {
    fit.components["penalties"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|p| p["reason"].as_str().is_some_and(|r| r.contains(needle)))
}

fn score_desc(desc: &str) -> kanithanj_core::select::text_fit::TextFit {
    let ctx = FitContext { facts: facts(), remote: Some(true), ..FitContext::default() };
    compute_with(
        "Senior Product Engineer",
        Some(desc),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
        &ctx,
    )
    .unwrap()
}

#[test]
fn swedish_requirement_matches_fluency_phrasing_and_ignores_plus() {
    let required = score_desc("Requirements: TypeScript, React. Fluency in Swedish.");
    assert!(has_penalty(&required, "swedish required"), "{required:?}");
    let native = score_desc("Requirements: TypeScript, React. Native level in Swedish and fluent in English.");
    assert!(has_penalty(&native, "swedish required"), "{native:?}");
    let plus = score_desc("Requirements: TypeScript, React. Swedish language skills are a plus.");
    assert!(!has_penalty(&plus, "swedish required"), "{plus:?}");
    let not_needed = score_desc("Requirements: TypeScript, React. You are not required to speak Swedish.");
    assert!(!has_penalty(&not_needed, "swedish required"), "{not_needed:?}");
    let no_req = score_desc("Requirements: TypeScript, React. No Swedish required.");
    assert!(!has_penalty(&no_req, "swedish required"), "{no_req:?}");
    let meriting = score_desc("Requirements: TypeScript, React. Swedish language skills are meriting.");
    assert!(!has_penalty(&meriting, "swedish required"), "{meriting:?}");
    let merit = score_desc("Requirements: TypeScript, React. Swedish is a merit.");
    assert!(!has_penalty(&merit, "swedish required"), "{merit:?}");
    let nice = score_desc("Requirements: TypeScript, React. Nice to have: Swedish language.");
    assert!(!has_penalty(&nice, "swedish required"), "{nice:?}");
}

#[test]
fn swedish_optional_have_to_and_need_not_are_not_requirements() {
    let curly = '\u{2019}';
    let cases = [
        "Requirements: TypeScript, React. You don't have to know Swedish.".to_string(),
        "Requirements: TypeScript, React. You do not have to know Swedish.".to_string(),
        "Requirements: TypeScript, React. You need not know Swedish.".to_string(),
        "Requirements: TypeScript, React. Swedish isn't required.".to_string(),
        format!("Requirements: TypeScript, React. You don{curly}t have to know Swedish."),
        format!("Requirements: TypeScript, React. Swedish isn{curly}t required."),
    ];
    for desc in cases {
        let fit = score_desc(&desc);
        assert!(!has_penalty(&fit, "swedish required"), "optional Swedish must not penalize: {desc:?} {fit:?}");
    }
    let required = score_desc("Requirements: TypeScript, React. Fluency in Swedish.");
    assert!(has_penalty(&required, "swedish required"), "{required:?}");
}

#[test]
fn swedish_negation_is_tied_to_its_sentence() {
    let split = score_desc("Requirements: TypeScript, React. You do not have to relocate. Fluent Swedish is a must.");
    assert!(
        has_penalty(&split, "swedish required"),
        "negation in an earlier sentence must not cancel a later Swedish requirement: {split:?}"
    );
    let same = score_desc("Requirements: TypeScript, React. You don't have to know Swedish.");
    assert!(!has_penalty(&same, "swedish required"), "{same:?}");
}

#[test]
fn swedish_language_negation_and_meriterande_are_not_requirements() {
    for desc in [
        "Requirements: TypeScript, React. Svenska är inte ett krav.",
        "Requirements: TypeScript, React. Svenska är inget krav.",
        "Requirements: TypeScript, React. Svenska är meriterande.",
        "Requirements: TypeScript, React. Du behöver inte kunna svenska.",
    ] {
        let fit = score_desc(desc);
        assert!(!has_penalty(&fit, "swedish required"), "optional Swedish must not penalize: {desc:?} {fit:?}");
    }
    let required = score_desc("Requirements: TypeScript, React. Flytande svenska är ett krav.");
    assert!(has_penalty(&required, "swedish required"), "{required:?}");
}

#[test]
fn swedish_only_sales_role_is_explained_not_unknown() {
    let ctx = FitContext { facts: facts(), remote: Some(true), firm: Some("Acme".into()), ..FitContext::default() };
    let fit = compute_with(
        "Account Executive",
        Some("Native level in Swedish and fluent in English. Sell to private clinics."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
        &ctx,
    )
    .unwrap();
    assert!(fit.score.is_some(), "should explain a language miss rather than Unknown: {fit:?}");
    assert!(fit.score.unwrap() <= 25.0, "{fit:?}");
    assert!(has_penalty(&fit, "swedish required"), "{fit:?}");
    let md = components_markdown(&fit);
    assert!(md.contains("- Skills:"), "{md}");
    assert!(md.contains("- Total:"), "{md}");
}

#[test]
fn intern_is_a_word_and_senior_wins_over_internal_or_international() {
    let desc = Some("Requirements: TypeScript, React.");
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let base = FitContext { facts: facts(), remote: Some(true), ..FitContext::default() };
    let score_for = |title: &str| compute_with(title, desc, Some(&profile), None, &w, &base).unwrap();
    let internal = score_for("Senior Software Engineer, Internal Tools");
    let international = score_for("Senior Frontend Engineer, International Markets");
    let senior = score_for("Senior Software Engineer");
    let intern = score_for("Software Engineer Intern");
    let note = |fit: &kanithanj_core::select::text_fit::TextFit| {
        fit.components["seniority"]["note"].as_str().unwrap_or("").to_string()
    };
    assert!(note(&internal).contains("title senior"), "{internal:?}");
    assert!(!note(&internal).contains("title intern"), "{internal:?}");
    assert!(note(&international).contains("title senior"), "{international:?}");
    assert!(!note(&international).contains("title intern"), "{international:?}");
    assert!(note(&intern).contains("title intern"), "{intern:?}");
    let si = internal.score.expect("internal");
    let so = senior.score.expect("senior");
    let i = intern.score.expect("intern");
    assert_eq!(si, so, "Internal Tools must score as senior, not intern: internal={internal:?} senior={senior:?}");
    assert!(so > i, "senior {so} should beat intern {i}; senior={senior:?} intern={intern:?}");
}

#[test]
fn title_seniority_reads_lead_and_level_numerals() {
    let desc = Some("Requirements: TypeScript, React.");
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let base = FitContext { facts: facts(), remote: Some(true), ..FitContext::default() };
    let note = |title: &str| {
        compute_with(title, desc, Some(&profile), None, &w, &base).unwrap().components["seniority"]["note"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    for title in ["Tech Lead", "Lead Software Engineer", "Software Engineer L5", "Software Engineer III"] {
        let n = note(title);
        assert!(n.contains("title senior"), "{title}: {n}");
    }
}

#[test]
fn about_us_infra_is_not_required_and_later_requirements_still_count() {
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let about = compute(
        "Product Engineer",
        Some("About Acme: our platform runs on Kubernetes, Terraform and AWS, with PostgreSQL. Requirements: TypeScript, React."),
        Some(&profile),
        None,
        &w,
    )
    .unwrap();
    let plain =
        compute("Product Engineer", Some("Requirements: TypeScript, React."), Some(&profile), None, &w).unwrap();
    assert_eq!(about.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]));
    assert_eq!(about.skills["required"]["lacks"], serde_json::json!([]));
    assert_eq!(about.score, plain.score, "about-us infra must not change the score: about={about:?} plain={plain:?}");
    let bonus = compute(
        "Product Engineer",
        Some("We offer an annual bonus and equity. Requirements: TypeScript, React, Java, Kotlin, Kubernetes."),
        Some(&profile),
        None,
        &w,
    )
    .unwrap();
    assert_eq!(bonus.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]));
    for id in ["vocab:java", "vocab:kotlin", "vocab:kubernetes"] {
        assert!(
            bonus.skills["required"]["lacks"].as_array().unwrap().iter().any(|x| x == id),
            "later requirements must still count ({id}): {bonus:?}"
        );
    }
    assert!(
        bonus.score.expect("bonus") < plain.score.expect("plain"),
        "lacked later requirements should lower the score: bonus={bonus:?} plain={plain:?}"
    );
}

#[test]
fn about_you_and_you_have_are_requirement_sections() {
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let explicit =
        compute("Product Engineer", Some("Requirements: TypeScript, React."), Some(&profile), None, &w).unwrap();
    let about_you = compute(
        "Product Engineer",
        Some("About us\nOur platform runs on Kubernetes, Terraform and AWS.\n\nAbout you:\nTypeScript and React.\n"),
        Some(&profile),
        None,
        &w,
    )
    .unwrap();
    assert_eq!(
        about_you.skills["required"]["has"],
        serde_json::json!(["skill:typescript", "skill:react"]),
        "{about_you:?}"
    );
    for id in ["vocab:kubernetes", "vocab:terraform", "vocab:aws"] {
        let mentioned =
            |side: &str| about_you.skills["required"][side].as_array().into_iter().flatten().any(|x| x == id);
        assert!(!mentioned("has") && !mentioned("lacks"), "{id} from About us must stay skipped: {about_you:?}");
    }
    assert_eq!(about_you.components["confidence"], "normal", "{about_you:?}");
    assert_eq!(about_you.components["title_only_capped"], false, "{about_you:?}");
    assert_eq!(
        about_you.score, explicit.score,
        "About you skills must score like Requirements: about_you={about_you:?} explicit={explicit:?}"
    );
    assert!(about_you.score.expect("about you") > 50.0, "must not be title-only capped at 50: {about_you:?}");

    let you_have = compute(
        "Product Engineer",
        Some("About us\nOur platform runs on Kubernetes.\n\nYou have:\nTypeScript and React.\n"),
        Some(&profile),
        None,
        &w,
    )
    .unwrap();
    assert_eq!(
        you_have.skills["required"]["has"],
        serde_json::json!(["skill:typescript", "skill:react"]),
        "{you_have:?}"
    );
    let k8s = |side: &str| {
        you_have.skills["required"][side].as_array().into_iter().flatten().any(|x| x == "vocab:kubernetes")
    };
    assert!(!k8s("has") && !k8s("lacks"), "About us Kubernetes must stay skipped: {you_have:?}");
    assert_eq!(you_have.components["confidence"], "normal", "{you_have:?}");
    assert_eq!(
        you_have.score, explicit.score,
        "You have skills must score like Requirements: you_have={you_have:?} explicit={explicit:?}"
    );
}

#[test]
fn you_are_mid_paragraph_does_not_open_a_requirements_section() {
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let fit = compute(
        "Product Engineer",
        Some("About us\nWe run Kubernetes. You are joining a great team on AWS.\n\nRequirements: TypeScript and React.\n"),
        Some(&profile),
        None,
        &w,
    )
    .unwrap();
    assert_eq!(fit.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]), "{fit:?}");
    for id in ["vocab:kubernetes", "vocab:aws"] {
        let mentioned = |side: &str| fit.skills["required"][side].as_array().into_iter().flatten().any(|x| x == id);
        assert!(
            !mentioned("has") && !mentioned("lacks"),
            "{id} from mid-paragraph About us must stay skipped: {fit:?}"
        );
    }
    assert_eq!(fit.components["confidence"], "normal", "{fit:?}");
}

#[test]
fn boilerplate_description_is_low_confidence_and_capped() {
    let fit = compute(
        "Senior Product Engineer",
        Some("Join a kind team building great products for customers."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
    )
    .unwrap();
    let s = fit.score.expect("boilerplate should still use the title family");
    assert!(s <= 50.0, "boilerplate description must not escape the title-only cap, got {s} {fit:?}");
    assert_eq!(fit.components["confidence"], "low", "{fit:?}");
    assert!(fit.basis.contains("low-confidence"), "{}", fit.basis);
    assert!(fit.basis.contains("no scoreable skills in the description"), "{}", fit.basis);
    let reason = fit.components["confidence_reason"].as_str().unwrap_or("");
    assert!(reason.contains("no scoreable skills in the description"), "{reason}");
    assert_eq!(fit.components["confidence_reason"], reason);
}

#[test]
fn go_and_english_does_not_count_as_go() {
    let fit = compute(
        "Product Engineer",
        Some("Requirements: TypeScript, React. We go and ship weekly in go-to-market reviews."),
        Some(&read("profile.public.jsonl")),
        None,
        &default_weights(),
    )
    .unwrap();
    let has_go =
        |side: &str, key: &str| fit.skills[side][key].as_array().into_iter().flatten().any(|x| x == "vocab:go");
    assert!(!has_go("required", "has") && !has_go("required", "lacks"), "{fit:?}");
    assert!(!has_go("nice", "has") && !has_go("nice", "lacks"), "{fit:?}");
}

#[test]
fn payroll_firm_does_not_add_fintech_but_bank_word_does() {
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let desc = Some("Requirements: TypeScript and React.");
    let score = |firm: Option<&str>| {
        let ctx =
            FitContext { facts: facts(), remote: Some(true), firm: firm.map(String::from), ..FitContext::default() };
        compute_with("Product Engineer", desc, Some(&profile), None, &w, &ctx).unwrap()
    };
    let plain = score(None);
    let payroll = score(Some("Payroll Inc"));
    assert_eq!(plain.score, payroll.score, "Payroll must not match pay/bank: plain={plain:?} payroll={payroll:?}");
    let bank = score(Some("Nordic Bank"));
    assert!(bank.components["domain"]["note"].as_str().unwrap_or("").contains("fintech"), "{bank:?}");
}

#[test]
fn qualifications_and_nice_to_haves_are_section_headings() {
    let desc = "WHO WE ARE\n\nWe build products.\n\nQUALIFICATIONS:\n\nWorking towards a proficiency of one or more programming languages such as Typescript, Node.js, or Python.\n\nNICE TO HAVES:\n\nReact.\n";
    let fit =
        compute("Software Engineer Intern", Some(desc), Some(&read("profile.public.jsonl")), None, &default_weights())
            .unwrap();
    assert!(fit.skills["required"]["has"].as_array().unwrap().iter().any(|x| x == "skill:typescript"), "{fit:?}");
    assert_eq!(fit.skills["required"]["lacks"], serde_json::json!(["vocab:node"]), "{fit:?}");
    assert_eq!(fit.skills["nice"]["has"], serde_json::json!(["skill:react"]), "{fit:?}");
    assert!(!fit.skills["required"]["has"].as_array().unwrap().iter().any(|x| x == "skill:react"), "{fit:?}");
    assert_eq!(fit.components["confidence"], "normal", "{fit:?}");
}

#[test]
fn curly_apostrophe_skills_heading_is_required() {
    let desc = format!("SKILLS YOU{}LL NEED TO BRING:\nTypeScript and React.\n", '\u{2019}');
    let fit = compute("Product Engineer", Some(&desc), Some(&read("profile.public.jsonl")), None, &default_weights())
        .unwrap();
    assert_eq!(fit.skills["required"]["has"], serde_json::json!(["skill:typescript", "skill:react"]), "{fit:?}");
    assert_eq!(fit.components["confidence"], "normal", "{fit:?}");
}

fn seniority_fit_with(title: &str, facts: ProfileFacts) -> kanithanj_core::select::text_fit::TextFit {
    let desc = Some("Requirements: TypeScript, React.");
    let profile = read("profile.public.jsonl");
    let w = default_weights();
    let base = FitContext { facts, remote: Some(true), ..FitContext::default() };
    compute_with(title, desc, Some(&profile), None, &w, &base).unwrap()
}

fn seniority_fit(title: &str) -> kanithanj_core::select::text_fit::TextFit {
    seniority_fit_with(title, facts())
}

fn seniority_note_of(fit: &kanithanj_core::select::text_fit::TextFit) -> String {
    fit.components["seniority"]["note"].as_str().unwrap_or("").to_string()
}

#[test]
fn senior_slash_staff_with_spaces_matches_senior_profile() {
    let ranged = seniority_fit("Senior / Staff Product Engineer");
    let senior = seniority_fit("Senior Product Engineer");
    let staff = seniority_fit("Staff Product Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title senior"), "{note} {ranged:?}");
    assert!(!note.contains("title staff"), "{note} {ranged:?}");
    assert_eq!(ranged.score, senior.score, "ranged={ranged:?} senior={senior:?}");
    assert!(ranged.score.unwrap() > staff.score.unwrap(), "ranged={ranged:?} staff={staff:?}");
}

#[test]
fn senior_slash_staff_without_spaces_matches_senior_profile() {
    let ranged = seniority_fit("Senior/Staff Product Engineer");
    let senior = seniority_fit("Senior Product Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title senior"), "{note} {ranged:?}");
    assert!(!note.contains("title staff"), "{note} {ranged:?}");
    assert_eq!(ranged.score, senior.score, "ranged={ranged:?} senior={senior:?}");
}

#[test]
fn staff_slash_principal_matches_staff_for_senior_profile() {
    let ranged = seniority_fit("Staff/Principal Engineer");
    let staff = seniority_fit("Staff Engineer");
    let principal = seniority_fit("Principal Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title staff"), "{note} {ranged:?}");
    assert!(!note.contains("title principal"), "{note} {ranged:?}");
    assert_eq!(ranged.score, staff.score, "ranged={ranged:?} staff={staff:?}");
    assert!(ranged.score.unwrap() > principal.score.unwrap(), "ranged={ranged:?} principal={principal:?}");
}

#[test]
fn mid_slash_senior_matches_senior_profile() {
    let ranged = seniority_fit("Mid/Senior Software Engineer");
    let senior = seniority_fit("Senior Software Engineer");
    let mid = seniority_fit("Mid-level Software Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title senior"), "{note} {ranged:?}");
    assert!(!note.contains("title mid"), "{note} {ranged:?}");
    assert_eq!(ranged.score, senior.score, "ranged={ranged:?} senior={senior:?}");
    assert!(ranged.score.unwrap() > mid.score.unwrap(), "ranged={ranged:?} mid={mid:?}");
}

#[test]
fn claims_preamble_naming_node_and_postgres_claims_nothing() {
    let preamble = "# Notes\n\nWe do not claim node, node.js, postgres or postgresql here.\nThis preamble mentions those words only as prose.\n";
    let fit = compute(
        "Product Engineer",
        Some("Requirements: Node.js, PostgreSQL, TypeScript."),
        Some(&read("profile.public.jsonl")),
        Some(preamble),
        &default_weights(),
    )
    .unwrap();
    let has = fit.skills["required"]["has"].as_array().unwrap();
    let lacks = fit.skills["required"]["lacks"].as_array().unwrap();
    assert!(has.iter().any(|x| x == "skill:typescript"), "{fit:?}");
    assert!(!has.iter().any(|x| x == "vocab:node"), "{fit:?}");
    assert!(!has.iter().any(|x| x == "vocab:postgres"), "{fit:?}");
    assert!(lacks.iter().any(|x| x == "vocab:node"), "{fit:?}");
    assert!(lacks.iter().any(|x| x == "vocab:postgres"), "{fit:?}");
}

#[test]
fn synthetic_claim_rows_mark_node_and_postgres() {
    let claims = read("cv-claims-evidence.md");
    let row_claims_node = claims.lines().any(|l| {
        let t = l.trim();
        t.starts_with('|') && t.contains("Node.js") && t.contains("example.test")
    });
    let row_claims_postgres = claims.lines().any(|l| {
        let t = l.trim();
        t.starts_with('|') && t.contains("PostgreSQL") && t.contains("example.test")
    });
    assert!(row_claims_node, "evidence row for Node.js is missing (deleting it should fail this test): {claims}");
    assert!(
        row_claims_postgres,
        "evidence row for PostgreSQL is missing (deleting it should fail this test): {claims}"
    );
    let fit = compute(
        "Product Engineer",
        Some("Requirements: Node.js, PostgreSQL, GraphQL, TypeScript."),
        Some(&read("profile.public.jsonl")),
        Some(&claims),
        &default_weights(),
    )
    .unwrap();
    let has = fit.skills["required"]["has"].as_array().unwrap();
    let lacks = fit.skills["required"]["lacks"].as_array().unwrap();
    assert!(has.iter().any(|x| x == "vocab:node"), "{fit:?}");
    assert!(has.iter().any(|x| x == "vocab:postgres"), "{fit:?}");
    assert!(has.iter().any(|x| x == "skill:typescript"), "{fit:?}");
    assert!(lacks.iter().any(|x| x == "vocab:graphql"), "{fit:?}");
    assert!(!has.iter().any(|x| x == "vocab:graphql"), "{fit:?}");
}

#[test]
fn markdown_list_claim_entries_are_scanned() {
    let claims = "- Shipped Kubernetes checks for the Acme sandbox cluster.\n";
    let fit = compute(
        "Product Engineer",
        Some("Requirements: TypeScript, Kubernetes."),
        Some(&read("profile.public.jsonl")),
        Some(claims),
        &default_weights(),
    )
    .unwrap();
    let has = fit.skills["required"]["has"].as_array().unwrap();
    assert!(has.iter().any(|x| x == "vocab:kubernetes"), "{fit:?}");
}

#[test]
fn claim_source_cell_does_not_flip_a_skill() {
    let claims = "| # | Claim | Source |\n| --- | --- | --- |\n| 1 | Built a dashboard | https://example.test/postgres-notes |\n";
    let fit = compute(
        "Product Engineer",
        Some("Requirements: TypeScript, PostgreSQL."),
        Some(&read("profile.public.jsonl")),
        Some(claims),
        &default_weights(),
    )
    .unwrap();
    let has = fit.skills["required"]["has"].as_array().unwrap();
    let lacks = fit.skills["required"]["lacks"].as_array().unwrap();
    assert!(has.iter().any(|x| x == "skill:typescript"), "{fit:?}");
    assert!(
        lacks.iter().any(|x| x == "vocab:postgres"),
        "a URL in the source cell must not mark postgres as possessed: {fit:?}"
    );
    assert!(!has.iter().any(|x| x == "vocab:postgres"), "{fit:?}");
}

#[test]
fn slash_range_tie_picks_the_more_junior_band() {
    // mid=2 and staff=4 are equally far from senior=3; the tie picks mid.
    let ranged = seniority_fit("Mid/Staff Software Engineer");
    let mid = seniority_fit("Mid-level Software Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title mid"), "{note} {ranged:?}");
    assert!(!note.contains("title staff"), "{note} {ranged:?}");
    assert_eq!(ranged.score, mid.score, "ranged={ranged:?} mid={mid:?}");
}

#[test]
fn senior_slash_staff_matches_staff_when_profile_is_staff() {
    let mut staff_facts = facts();
    staff_facts.seniority = Some("staff".into());
    let ranged = seniority_fit_with("Senior / Staff Product Engineer", staff_facts.clone());
    let staff = seniority_fit_with("Staff Product Engineer", staff_facts);
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title staff"), "{note} {ranged:?}");
    assert!(note.contains("profile staff"), "{note} {ranged:?}");
    assert!(!note.contains("title senior"), "{note} {ranged:?}");
    assert_eq!(ranged.score, staff.score, "ranged={ranged:?} staff={staff:?}");
}

#[test]
fn synonyms_of_a_possessed_skill_are_not_a_second_penalty() {
    let profile = concat!(
        r#"{"id":"skill:typescript","type":"Skill","visibility":"public","label":"TypeScript","aliases":["typescript"]}"#,
        "\n",
        r#"{"id":"skill:react","type":"Skill","visibility":"public","label":"React","aliases":["react"]}"#,
        "\n",
        r#"{"id":"skill:node","type":"Skill","visibility":"public","label":"Node","aliases":["node"]}"#,
        "\n",
        r#"{"id":"skill:postgres","type":"Skill","visibility":"public","label":"Postgres","aliases":["postgres"]}"#,
        "\n",
    );
    let w = default_weights();
    let tooling = compute(
        "AI Tooling Engineer",
        Some("The platform runs on PostgreSQL. Operators query Supabase."),
        Some(profile),
        None,
        &w,
    )
    .unwrap();
    let lacks = tooling.skills["required"]["lacks"].to_string();
    assert!(!lacks.contains("postgres"), "{tooling:?}");
    assert!(tooling.score.unwrap() > 0.0, "{tooling:?}");
    assert_eq!(tooling.components["penalty_total"].as_f64().unwrap(), 0.0, "{tooling:?}");

    let product =
        compute("Product Engineer", Some("The work is TS, Node.js and React.js."), Some(profile), None, &w).unwrap();
    let has = product.skills["required"]["has"].to_string();
    assert!(has.contains("typescript") && has.contains("react") && has.contains("node"), "{product:?}");
    assert_eq!(product.components["penalty_total"].as_f64().unwrap(), 0.0, "{product:?}");
    assert!(product.score.unwrap() > 0.0, "{product:?}");
}

#[test]
fn highest_specified_title_wins_over_a_slash_range() {
    let ranged = seniority_fit("Principal Engineer (Senior/Staff level)");
    let principal = seniority_fit("Principal Engineer");
    let note = seniority_note_of(&ranged);
    assert!(note.contains("title principal"), "{note} {ranged:?}");
    assert!(!note.contains("title senior"), "{note} {ranged:?}");
    assert_eq!(ranged.score, principal.score, "ranged={ranged:?} principal={principal:?}");
}
