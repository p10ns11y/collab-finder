//! c28 MCP adapter: same output as the CLI, deny by default, idempotent mark_submitted, resources.
use kanithanj_cli::mcp::{allow_set, mcp_line, mcp_loop};
use kanithanj_cli::run;
use serde_json::{json, Value};
use std::path::PathBuf;

fn setup() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().to_str().unwrap();
    let sel = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection");
    let s = |n: &str| sel.join(n).to_str().unwrap().to_string();
    let now = "2026-10-20T00:00:00+00:00";
    run(&[
        "kanithanj",
        "--home",
        h,
        "--now",
        now,
        "ingest",
        "--run",
        "run-m",
        "--pull",
        &s("pull.json"),
        "--source-rank",
        &s("source_rank.csv"),
    ])
    .unwrap();
    run(&[
        "kanithanj",
        "--home",
        h,
        "--now",
        now,
        "select",
        "--run",
        "run-m",
        "--config",
        sel.to_str().unwrap(),
        "--private",
        &s("private.synthetic.json"),
    ])
    .unwrap();
    std::fs::write(d.path().join("ledger.jsonl"), "").unwrap();
    d
}

fn rpc(home: &std::path::Path, allow: &[&str], method: &str, params: Value) -> Value {
    let a = allow_set(&allow.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
    let line = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params}).to_string();
    let r = mcp_line(home, &a, &line).unwrap();
    assert_eq!(r["id"], 7);
    r
}

#[test]
fn mcp_initialize_list_and_why_equals_cli() {
    let d = setup();
    let h = d.path();
    let init = rpc(h, &[], "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "kanithanj");
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let tools = rpc(h, &[], "tools/list", json!({}));
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["why", "status", "followups", "apply_url"], "read-only by default");
    let traces: Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-m/traces.json")).unwrap()).unwrap();
    let id = traces[0]["posting_id"].as_str().unwrap();
    let cli = run(&["kanithanj", "--home", h.to_str().unwrap(), "why", "--run", "run-m", "--id", id]).unwrap();
    let r = rpc(h, &[], "tools/call", json!({"name": "why", "arguments": {"run": "run-m", "id": id}}));
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["content"][0]["text"], cli, "byte-equal to the CLI");
    let miss = rpc(h, &[], "tools/call", json!({"name": "why", "arguments": {"run": "run-m"}}));
    assert_eq!(miss["result"]["isError"], true);
    assert_eq!(miss["result"]["content"][0]["text"], "missing argument id");
    assert_eq!(rpc(h, &[], "ping", json!({}))["result"], json!({}));
    let f = rpc(h, &[], "tools/call", json!({"name": "followups", "arguments": {}}));
    assert_eq!(f["result"]["isError"], false, "due_by is optional: {f}");
    assert_eq!(rpc(h, &[], "nope", json!({}))["error"]["code"], -32601);
}

#[test]
fn mcp_denies_by_default_and_mark_submitted_is_idempotent() {
    let d = setup();
    let h = d.path();
    let r = rpc(h, &[], "tools/call", json!({"name": "approve", "arguments": {"run": "run-m", "id": "x"}}));
    assert_eq!(r["result"]["isError"], true);
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("denied"));
    assert_eq!(
        rpc(h, &[], "tools/call", json!({"name": "rm_rf", "arguments": {}}))["result"]["content"][0]["text"],
        "unknown tool rm_rf"
    );
    assert!(allow_set(&["delete_everything".into()]).is_err());
    let all = ["approve,prepare,mark_submitted"];
    let tools = rpc(h, &all, "tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 7);
    let ms =
        tools["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "mark_submitted").unwrap().clone();
    assert_eq!(ms["inputSchema"]["required"], json!(["run", "key"]));
    let traces: Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-m/traces.json")).unwrap()).unwrap();
    let id = traces[0]["posting_id"].as_str().unwrap();
    assert_eq!(
        rpc(h, &all, "tools/call", json!({"name": "approve", "arguments": {"run": "run-m", "id": id}}))["result"]
            ["isError"],
        false
    );
    assert_eq!(
        rpc(
            h,
            &all,
            "tools/call",
            json!({"name": "prepare", "arguments": {"run": "run-m", "ledger": h.join("ledger.jsonl").to_str().unwrap()}})
        )["result"]["isError"],
        false
    );
    let no_key = rpc(h, &all, "tools/call", json!({"name": "mark_submitted", "arguments": {"run": "run-m"}}));
    assert_eq!(no_key["result"]["content"][0]["text"], "missing argument key");
    let first =
        rpc(h, &all, "tools/call", json!({"name": "mark_submitted", "arguments": {"run": "run-m", "key": "k1"}}));
    assert_eq!(first["result"]["isError"], false, "{first}");
    let again =
        rpc(h, &all, "tools/call", json!({"name": "mark_submitted", "arguments": {"run": "run-m", "key": "k1"}}));
    assert_eq!(again["result"]["content"][0]["text"], "already recorded for key k1; nothing done");
    assert_eq!(std::fs::read_to_string(h.join("mcp-effects.jsonl")).unwrap().lines().count(), 1);
}

#[test]
fn mcp_resources_and_stdio_loop() {
    let d = setup();
    let h = d.path();
    let l = rpc(h, &[], "resources/list", json!({}));
    let uris: Vec<&str> =
        l["result"]["resources"].as_array().unwrap().iter().map(|r| r["uri"].as_str().unwrap()).collect();
    assert_eq!(uris, ["kanithanj://runs/run-m/events", "kanithanj://runs/run-m/candidates"]);
    let c = rpc(h, &[], "resources/read", json!({"uri": "kanithanj://runs/run-m/candidates"}));
    let cands: Value = serde_json::from_str(c["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(cands.as_array().unwrap().len(), 3);
    let e = rpc(h, &[], "resources/read", json!({"uri": "kanithanj://runs/run-m/events"}));
    assert!(e["result"]["contents"][0]["text"].as_str().unwrap().contains("\"step\":\"pick\""));
    for bad in [
        "kanithanj://runs/../x/events",
        "kanithanj://runs/run-m/secrets",
        "file:///etc/passwd",
        "kanithanj://runs/run-m",
    ] {
        assert_eq!(rpc(h, &[], "resources/read", json!({"uri": bad}))["error"]["code"], -32002, "{bad}");
    }
    let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\nnot json\n";
    let mut out = vec![];
    mcp_loop(h, &allow_set(&[]).unwrap(), input.as_bytes(), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2, "notification gets no reply");
    assert_eq!(lines[0]["result"], json!({}));
    assert_eq!(lines[1]["error"]["code"], -32700);
}
