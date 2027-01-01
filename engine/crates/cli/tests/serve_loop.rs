//! KSP-51 serve --loop: the R1 loop commands (today -> prepare -> apply -> submitted -> followups) over one long-running JSON-line service.
use kanithanj_cli::serve_loop;
use kanithanj_core::contract::validate_event;
use kanithanj_core::log::read_run;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-17T19:47:00+00:00";

fn fx(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/top5-2026-10-17")
        .join(n)
        .to_str()
        .unwrap()
        .into()
}
fn cmd(args: &[&str]) -> String {
    json!({"op": "cmd", "args": args}).to_string() + "\n"
}
fn talk(home: &Path, input: &str) -> Vec<Value> {
    let mut out = Vec::new();
    serve_loop(home, Some(NOW), input.as_bytes(), &mut out).expect("serve --loop ends cleanly at EOF");
    String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn one_service_drives_today_to_followups() {
    let d = tempfile::tempdir().unwrap();
    let (p, ps, s) = (fx("profile.json"), fx("postings.json"), fx("scores.json"));
    let ledger = fx("ledger.jsonl");
    let input = [
        cmd(&["today", "--run", "run-s", "--profile", &p, "--postings", &ps, "--scores", &s, "--ledger", &ledger]),
        cmd(&["approve", "--run", "run-s", "--id", "resend"]),
        cmd(&["prepare", "--run", "run-s", "--ledger", &ledger]),
        cmd(&["apply", "--run", "run-s"]),
        cmd(&["submitted", "--run", "run-s", "--followup-days", "5"]),
        cmd(&["followups"]),
    ]
    .concat();
    let got = talk(d.path(), &input);
    assert_eq!(got.len(), 6);
    for g in &got {
        assert!(g["ok"].is_string(), "{g}");
    }
    let apply = got[3]["ok"].as_str().unwrap();
    assert!(apply.contains("https://jobs.ashbyhq.com/resend/") && apply.contains("never submits"), "{apply}");
    assert_eq!(got[5]["ok"].as_str().unwrap().trim(), "2026-10-22  run-s  resend");
    for e in read_run(&d.path().join("runs/run-s.jsonl")).unwrap() {
        assert_eq!(validate_event(&e), Ok(()), "{e}");
    }
}

#[test]
fn bad_lines_and_refused_commands_keep_serving() {
    let d = tempfile::tempdir().unwrap();
    let input = [
        "not json\n".to_string(),
        "{\"op\":\"nope\"}\n".into(),
        cmd(&["serve", "--loop"]),
        cmd(&["followups", "--home", "/tmp"]),
        "{\"op\":\"cmd\",\"args\":[1]}\n".into(),
        cmd(&["apply", "--run", "run-z"]),
        cmd(&["followups"]),
    ]
    .concat();
    let got = talk(d.path(), &input);
    assert!(got[0]["error"].as_str().unwrap().starts_with("bad json"));
    assert_eq!(got[1], json!({"error": "unknown op nope", "op": "nope"}));
    assert_eq!(got[2]["error"], "not a loop command: serve");
    assert_eq!(got[3]["error"], "--home and --now are set by the service");
    assert_eq!(got[4]["error"], "args: array of strings expected");
    assert!(got[5]["error"].is_string(), "{}", got[5]);
    assert_eq!(got[6], json!({"ok": "no follow-ups due\n"}));
}

#[test]
fn quit_stops_before_eof() {
    let d = tempfile::tempdir().unwrap();
    let got = talk(d.path(), &format!("{{\"op\":\"quit\"}}\n{}", cmd(&["followups"])));
    assert_eq!(got, vec![json!({"bye": true})]);
}

#[test]
fn cli_rejects_loop_with_scenario() {
    let e = kanithanj_cli::run(&["kanithanj", "serve", "--loop", "--scenario", "x.json"]).unwrap_err();
    assert!(e.contains("cannot be used with"), "{e}");
}
