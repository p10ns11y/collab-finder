//! c08 serve: long-running JSON-line service over a Session (stdin ops in, events out).
use kanithanj_cli::serve;
use kanithanj_core::contract::validate_event;
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn scenario() -> Value {
    serde_json::from_str(&std::fs::read_to_string(root().join("contract/fixtures/scenario-run-0007.json")).unwrap())
        .unwrap()
}
fn golden() -> Vec<Value> {
    let t = std::fs::read_to_string(root().join("core/tests/fixtures/events.jsonl")).unwrap();
    t.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
}
fn talk(input: &str) -> Vec<Value> {
    let mut out = Vec::new();
    serve(&scenario(), input.as_bytes(), &mut out).expect("serve ends cleanly at EOF");
    String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn replay_streams_the_golden_run_field_for_field() {
    let got = talk("{\"op\":\"replay\"}\n");
    let want = golden();
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "line {}", i + 1);
        assert_eq!(validate_event(g), Ok(()));
    }
}

#[test]
fn step_emits_one_item_at_a_time_then_done() {
    let n = scenario()["items"].as_array().unwrap().len();
    let input = "{\"op\":\"step\"}\n".repeat(n + 1);
    let got = talk(&input);
    assert_eq!(got[..got.len() - 1], golden()[..]);
    assert_eq!(got.last().unwrap(), &json!({"error": "no more items", "op": "step"}));
}

#[test]
fn bad_lines_answer_with_error_and_keep_serving() {
    let got = talk("not json\n{\"op\":\"nope\"}\n\n{\"op\":\"status\"}\n");
    assert!(got[0]["error"].as_str().unwrap().starts_with("bad json"));
    assert_eq!(got[1], json!({"error": "unknown op nope", "op": "nope"}));
    assert_eq!(got[2]["status"]["events"], 0);
    assert_eq!(got.len(), 3);
}

#[test]
fn act_is_validated_and_illegal_actions_do_not_kill_the_service() {
    let got = talk(
        "{\"op\":\"act\",\"action\":{\"action\":\"confirm_submitted\",\"step\":\"confirm\",\"run_id\":\"run-0007\"}}\n{\"op\":\"status\"}\n",
    );
    assert!(got[0]["error"].is_string(), "{}", got[0]);
    assert_eq!(got[0]["op"], "act");
    assert_eq!(got[1]["status"]["events"], 0);
}

#[test]
fn quit_stops_before_eof() {
    let got = talk("{\"op\":\"quit\"}\n{\"op\":\"replay\"}\n");
    assert_eq!(got, vec![json!({"bye": true})]);
}

#[test]
fn cli_serve_rejects_missing_scenario() {
    let e = kanithanj_cli::run(&["kanithanj", "serve", "--scenario", "/nonexistent.json"]).unwrap_err();
    assert!(e.contains("nonexistent"), "{e}");
}
