//! c30 A2A adapter: agent card, message/send + tasks/get, fixture handoff returns a pack, nothing submitted.
use kanithanj_cli::a2a::{card, serve_a2a, A2a};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;

const NOW: &str = "2026-10-17T08:00:00+00:00";
fn fx() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/top5-2026-10-17")
}
fn send(text: &str) -> String {
    json!({"jsonrpc": "2.0", "id": 1, "method": "message/send", "params": {"message": {"kind": "message", "role": "user", "messageId": "m1", "contextId": "c1", "parts": [{"kind": "text", "text": text}]}}}).to_string()
}

#[test]
fn handoff_find_and_prepare_returns_a_pack_and_submits_nothing() {
    let d = tempfile::tempdir().unwrap();
    let mut a = A2a::new(d.path(), &fx(), NOW, &["prepare_pick".into()]).unwrap();
    let r = a.rpc(&send("Find and prepare today's pick"));
    let t = &r["result"];
    assert_eq!(t["kind"], "task");
    assert_eq!(t["contextId"], "c1");
    assert_eq!(t["status"]["state"], "input-required", "{r}");
    assert!(t["status"]["message"]["parts"][0]["text"].as_str().unwrap().contains("nothing was submitted"));
    assert_eq!(t["artifacts"][0]["name"], "PACK.md");
    let pack = t["artifacts"][0]["parts"][0]["text"].as_str().unwrap();
    assert!(pack.starts_with("# ") && pack.contains("kanithanj never submits"), "{pack}");
    let log = std::fs::read_to_string(d.path().join("runs/run-a2a-1.jsonl")).unwrap();
    let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(
        (last["step"].as_str(), last["status"].as_str()),
        (Some("confirm"), Some("needs_user")),
        "stops waiting for him"
    );
    assert!(!log.contains("\"step\":\"confirm\",\"status\":\"done\""), "nothing marked submitted");
    let g = a.rpc(&json!({"jsonrpc": "2.0", "id": 2, "method": "tasks/get", "params": {"id": "task-1"}}).to_string());
    assert_eq!(g["result"], *t);
    assert_eq!(
        a.rpc(&json!({"jsonrpc": "2.0", "id": 3, "method": "tasks/get", "params": {"id": "task-9"}}).to_string())
            ["error"]["code"],
        -32001
    );
    let f = a.rpc(&send("find today's picks"));
    assert_eq!(f["result"]["status"]["state"], "completed");
    assert_eq!(f["result"]["artifacts"][0]["name"], "today");
    assert_eq!(f["result"]["id"], "task-2");
}

#[test]
fn deny_by_default_and_errors() {
    let d = tempfile::tempdir().unwrap();
    let mut a = A2a::new(d.path(), &fx(), NOW, &[]).unwrap();
    let r = a.rpc(&send("find and prepare today's pick"));
    assert_eq!(r["result"]["status"]["state"], "rejected");
    assert!(!d.path().join("packs").exists());
    assert_eq!(a.rpc(&send("sing a song"))["result"]["status"]["state"], "rejected");
    assert_eq!(a.rpc("nope")["error"]["code"], -32700);
    assert_eq!(a.rpc(&json!({"jsonrpc": "2.0", "id": 1, "method": "x"}).to_string())["error"]["code"], -32601);
    assert!(A2a::new(d.path(), &fx(), NOW, &["submit".into()]).is_err());
    let missing = tempfile::tempdir().unwrap();
    let mut b = A2a::new(d.path(), missing.path(), NOW, &[]).unwrap();
    assert_eq!(b.rpc(&send("find"))["result"]["status"]["state"], "failed");
    let c = card("http://x/");
    assert_eq!(c["skills"].as_array().unwrap().len(), 2);
    assert_eq!(c["url"], "http://x/");
}

#[test]
fn http_card_and_rpc() {
    let d = tempfile::tempdir().unwrap();
    let mut a = A2a::new(d.path(), &fx(), NOW, &[]).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let h = std::thread::spawn(move || serve_a2a(&mut a, "127.0.0.1:0", Some(3), |x| tx.send(x.to_string()).unwrap()));
    let addr = rx.recv().unwrap();
    let req = |m: &str, p: &str, body: &str| {
        let mut s = std::net::TcpStream::connect(&addr).unwrap();
        s.write_all(format!("{m} {p} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        r
    };
    let c = req("GET", "/.well-known/agent.json", "");
    assert!(c.starts_with("HTTP/1.1 200 OK"), "{c}");
    let cj: Value = serde_json::from_str(c.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(cj["url"], format!("http://{addr}/"));
    let r = req("POST", "/", &send("find today's picks"));
    let rj: Value = serde_json::from_str(r.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(rj["result"]["status"]["state"], "completed");
    assert!(req("GET", "/secrets", "").starts_with("HTTP/1.1 404 ERR"));
    h.join().unwrap().unwrap();
}
