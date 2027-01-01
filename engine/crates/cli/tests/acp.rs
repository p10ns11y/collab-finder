//! c30 ACP adapter: sessions, streamed session/update, permission asked of the client, deny by default.
use kanithanj_cli::acp::{acp_loop, Acp};
use kanithanj_cli::run;
use serde_json::{json, Value};
use std::path::PathBuf;

fn fx(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/top5-2026-10-17")
        .join(n)
        .to_str()
        .unwrap()
        .to_string()
}

fn today(h: &std::path::Path) -> String {
    let hs = h.to_str().unwrap();
    run(&[
        "kanithanj",
        "--home",
        hs,
        "--now",
        "2026-10-17T08:00:00+00:00",
        "today",
        "--run",
        "run-a",
        "--profile",
        &fx("profile.json"),
        "--postings",
        &fx("postings.json"),
        "--ledger",
        &fx("ledger.jsonl"),
    ])
    .unwrap();
    let s: Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-a/survivors.json")).unwrap()).unwrap();
    s[0]["posting_id"].as_str().unwrap().to_string()
}

fn call(a: &mut Acp, line: Value, answer: Option<&str>) -> (Vec<Value>, Vec<Value>) {
    let mut out = vec![];
    let mut asked = vec![];
    let mut ask = |r: Value| {
        asked.push(r.clone());
        answer.map(
            |o| json!({"jsonrpc": "2.0", "id": r["id"], "result": {"outcome": {"outcome": "selected", "optionId": o}}}),
        )
    };
    a.handle(&line.to_string(), &mut out, &mut ask);
    (out, asked)
}

fn prompt(sid: &str, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": {"sessionId": sid, "prompt": [{"type": "text", "text": text}]}})
}

#[test]
fn acp_session_streams_cli_output() {
    let d = tempfile::tempdir().unwrap();
    let id = today(d.path());
    let mut a = Acp::new(d.path(), &[]).unwrap();
    let (o, _) = call(
        &mut a,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1}}),
        None,
    );
    assert_eq!(o[0]["result"]["protocolVersion"], 1);
    assert_eq!(o[0]["result"]["agentInfo"]["name"], "kanithanj");
    let (o, _) = call(
        &mut a,
        json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": "/", "mcpServers": []}}),
        None,
    );
    assert_eq!(o[0]["result"]["sessionId"], "sess-1");
    let (o, asked) = call(&mut a, prompt("sess-1", &format!("why run-a {id}")), None);
    assert!(asked.is_empty());
    let cli = run(&["kanithanj", "--home", d.path().to_str().unwrap(), "why", "--run", "run-a", "--id", &id]).unwrap();
    assert_eq!(o[0]["method"], "session/update");
    assert_eq!(o[0]["params"]["update"]["sessionUpdate"], "agent_message_chunk");
    assert_eq!(o[0]["params"]["update"]["content"]["text"], cli);
    assert_eq!(o[1]["result"]["stopReason"], "end_turn");
    let (o, _) = call(&mut a, prompt("sess-9", "status run-a"), None);
    assert_eq!(o[0]["error"]["code"], -32602);
    let (o, _) = call(&mut a, prompt("sess-1", "why run-a"), None);
    assert_eq!(o[0]["params"]["update"]["content"]["text"], "why needs 2 argument(s): --run --id");
    let (o, _) = call(&mut a, prompt("sess-1", "rm -rf"), None);
    assert!(o[0]["params"]["update"]["content"]["text"].as_str().unwrap().starts_with("unknown command rm"));
    let (o, _) = call(&mut a, prompt("sess-1", ""), None);
    assert_eq!(o[0]["params"]["update"]["content"]["text"], "empty prompt");
    let (o, _) = call(&mut a, json!({"jsonrpc": "2.0", "id": 5, "method": "nope"}), None);
    assert_eq!(o[0]["error"]["code"], -32601);
    let (o, _) = call(&mut a, json!({"jsonrpc": "2.0", "method": "session/cancel"}), None);
    assert!(o.is_empty(), "notification: no reply");
}

#[test]
fn acp_denies_by_default_and_asks_before_writes() {
    let d = tempfile::tempdir().unwrap();
    let id = today(d.path());
    let mut a = Acp::new(d.path(), &[]).unwrap();
    call(&mut a, json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {}}), None);
    let (o, asked) = call(&mut a, prompt("sess-1", &format!("approve run-a {id}")), Some("allow"));
    assert!(asked.is_empty(), "denied before asking");
    assert_eq!(o[1]["result"]["stopReason"], "refusal");
    let mut a = Acp::new(d.path(), &["approve,prepare".into()]).unwrap();
    call(&mut a, json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {}}), None);
    let (o, asked) = call(&mut a, prompt("sess-1", &format!("approve run-a {id}")), Some("reject"));
    assert_eq!(asked[0]["method"], "session/request_permission");
    assert_eq!(asked[0]["params"]["options"][0]["kind"], "allow_once");
    assert_eq!(o[0]["params"]["update"]["content"]["text"], "approve not run: you did not allow it");
    assert!(!d.path().join("store/run-a/picked.json").exists());
    let (o, _) = call(&mut a, prompt("sess-1", &format!("approve run-a {id}")), None);
    assert_eq!(o[1]["result"]["stopReason"], "refusal", "no answer = reject");
    let (o, asked) = call(&mut a, prompt("sess-1", &format!("approve run-a {id}")), Some("allow"));
    assert_eq!(asked[0]["id"], "perm-3");
    assert_eq!(o[1]["result"]["stopReason"], "end_turn");
    assert!(d.path().join("store/run-a/picked.json").exists());
    let (_, _) = call(&mut a, prompt("sess-1", &format!("prepare run-a {}", fx("ledger.jsonl"))), Some("allow"));
    assert!(d.path().join("packs/run-a/PACK.md").exists());
}

#[test]
fn acp_stdio_loop_round_trips_permission() {
    let d = tempfile::tempdir().unwrap();
    let id = today(d.path());
    let input = format!(
        "{}\n\n{}\n{}\n{}\nnot json\n",
        json!({"jsonrpc": "2.0", "id": 1, "method": "session/new", "params": {}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "session/prompt", "params": {"sessionId": "sess-1", "prompt": [{"type": "text", "text": format!("approve run-a {id}")}]}}),
        json!({"jsonrpc": "2.0", "id": "perm-1", "result": {"outcome": {"outcome": "selected", "optionId": "allow"}}}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": {"sessionId": "sess-1", "prompt": [{"type": "text", "text": "status run-a"}]}}),
    );
    let mut out = vec![];
    acp_loop(d.path(), &["approve".into()], input.as_bytes(), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let kinds: Vec<String> =
        lines.iter().map(|l| l["method"].as_str().map_or(format!("reply {}", l["id"]), String::from)).collect();
    assert_eq!(
        kinds,
        [
            "reply 1",
            "session/request_permission",
            "session/update",
            "reply 2",
            "session/update",
            "reply 3",
            "reply null"
        ]
    );
    assert_eq!(lines[3]["result"]["stopReason"], "end_turn");
    assert_eq!(lines[6]["error"]["code"], -32700);
    assert!(acp_loop(d.path(), &["bogus".into()], "".as_bytes(), &mut vec![]).is_err());
}
