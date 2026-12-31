use serde_json::Value;
use std::path::PathBuf;

pub fn contract_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract")
}

/// The single golden fixture, shared with surfaces/lab. Used in place, never copied.
pub fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/events.jsonl")
}

pub fn jsonl(name: &str) -> Vec<Value> {
    let path = if name == "events.jsonl" { golden_path() } else { contract_dir().join("fixtures").join(name) };
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
}
