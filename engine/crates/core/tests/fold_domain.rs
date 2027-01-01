//! Hiring-study fold: agentic domain phrases in prepare text_fit domain scoring.
#![deny(dead_code, unused)]
use kanithanj_core::select::text_fit::{compute_with, default_weights, FitContext, ProfileFacts};
use serde_json::Value;
use std::path::PathBuf;

fn fx(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text-fit").join(name);
    std::fs::read_to_string(p).unwrap()
}

fn fit(title: &str, desc: &str) -> kanithanj_core::select::text_fit::TextFit {
    let facts = ProfileFacts::from_value(&serde_json::from_str::<Value>(&fx("profile.facts.json")).unwrap());
    let ctx = FitContext { facts, ..FitContext::default() };
    compute_with(title, Some(desc), Some(&fx("profile.public.jsonl")), None, &default_weights(), &ctx).unwrap()
}

fn domain_note(title: &str, desc: &str) -> String {
    fit(title, desc).components["domain"]["note"].as_str().unwrap_or("").to_string()
}

const PHRASES: [&str; 8] = [
    "agent execution infrastructure",
    "durable execution",
    "idempotent retries",
    "Temporal",
    "production LLM agents",
    "RAG",
    "MCP",
    "Vercel AI SDK",
];

#[test]
fn each_agentic_phrase_marks_the_agentic_domain() {
    for p in PHRASES {
        let note = domain_note("Backend Engineer", &format!("You will work with TypeScript and {p} every day."));
        assert!(note.contains("agentic"), "{p}: {note}");
    }
}

#[test]
fn agentic_phrase_raises_domain_points_for_an_agentic_profile() {
    let plain = fit("Backend Engineer", "You will write TypeScript services.");
    let hit = fit("Backend Engineer", "You will build TypeScript services with durable execution.");
    let d = |f: &kanithanj_core::select::text_fit::TextFit| f.components["domain"]["score"].as_f64();
    assert_eq!(d(&hit), Some(25.0), "{hit:?}");
    assert_ne!(d(&plain), Some(25.0), "{plain:?}");
    assert!(hit.score > plain.score, "plain {:?} hit {:?}", plain.score, hit.score);
}

#[test]
fn substrings_and_ordinary_prose_do_not_mark_agentic() {
    for desc in [
        "TypeScript. Experience with storage systems and fragmentation.",
        "We study temporal logic and temporal databases.",
        "Knowledge of MCPs is not a thing; dragon, brag.",
        "You will manage durable goods and execution of invoices.",
        "Ragged arrays and storages.",
        "Vercel hosting and AI SDK-free stacks.",
    ] {
        let note = domain_note("Backend Engineer", desc);
        assert!(!note.contains("agentic"), "{desc}: {note}");
    }
}

#[test]
fn rag_and_mcp_match_as_whole_words_in_any_case() {
    for desc in
        ["TypeScript rag pipelines", "TypeScript. Experience with Rag.", "TypeScript mcp servers", "TypeScript MCP."]
    {
        let note = domain_note("Backend Engineer", desc);
        assert!(note.contains("agentic"), "{desc}: {note}");
    }
}

#[test]
fn senior_agentic_engineer_lands_in_the_agentic_family() {
    let f = fit("Senior Agentic Engineer", "Join our team.");
    assert_eq!(f.family.as_deref(), Some("agentic"), "{f:?}");
}
