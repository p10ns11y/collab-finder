//! One contract suite for every interface (session 5). The same scenario runs through the CLI (`call`), the MCP
//! server on stdio and on local HTTP, and the ACP agent, each on a fresh synthetic store; every step must give
//! the identical result everywhere, and match contract/fixtures/interfaces/results.json.
//! Regenerate the golden with UPDATE_GOLDEN=1 cargo test -p kanithanj-app --test interfaces.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}
fn fix() -> PathBuf {
    root().join("contract/fixtures")
}
const STATE: &str = env!("CARGO_BIN_EXE_kanithanj-state");
const MCP: &str = env!("CARGO_BIN_EXE_kanithanj-mcp");
const ACP: &str = env!("CARGO_BIN_EXE_kanithanj-acp");

fn cli(db: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(STATE).arg(db).args(args).output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap())
}

/// A fresh store with the synthetic profile and the Today postings.
fn store(dir: &Path) -> PathBuf {
    let db = dir.join("k.db");
    assert!(cli(&db, &["import-linkedin", fix().join("profile/linkedin").to_str().unwrap()]).0);
    assert!(cli(&db, &["import-github", fix().join("profile/github-repos.json").to_str().unwrap()]).0);
    assert!(cli(&db, &["ingest-postings", fix().join("today/postings.jsonl").to_str().unwrap()]).0);
    db
}

fn steps() -> Vec<(String, Value)> {
    let text = std::fs::read_to_string(fix().join("interfaces/scenarios.json")).unwrap();
    let text = text.replace("$FIX", fix().to_str().unwrap());
    let v: Value = serde_json::from_str(&text).unwrap();
    v["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["op"].as_str().unwrap().to_string(), s.get("args").cloned().unwrap_or(json!({}))))
        .collect()
}

/// Normalised outcome: wall-clock timestamps (the time you made a correction) become "<time>".
fn outcome(r: Result<Value, String>) -> Value {
    let v = match r {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"error": e}),
    };
    let re = regex::Regex::new(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z").unwrap();
    serde_json::from_str(&re.replace_all(&v.to_string(), "<time>")).unwrap()
}

struct Rpc {
    child: Child,
    inp: ChildStdin,
    out: BufReader<ChildStdout>,
    next: u64,
}
impl Rpc {
    fn spawn(bin: &str, db: &Path) -> Rpc {
        let mut child =
            Command::new(bin).arg("--db").arg(db).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let inp = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Rpc { child, inp, out, next: 0 }
    }
    fn read(&mut self) -> Value {
        let mut l = String::new();
        self.out.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    }
    /// Send a request; return (notifications before the response, response).
    fn request(&mut self, method: &str, params: Value) -> (Vec<Value>, Value) {
        self.next += 1;
        writeln!(self.inp, "{}", json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}))
            .unwrap();
        let mut notes = vec![];
        loop {
            let m = self.read();
            if m["id"] == json!(self.next) {
                return (notes, m);
            }
            notes.push(m);
        }
    }
    fn notify(&mut self, method: &str) {
        writeln!(self.inp, "{}", json!({"jsonrpc": "2.0", "method": method})).unwrap();
    }
}
impl Drop for Rpc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn mcp_result(resp: &Value) -> Result<Value, String> {
    let r = &resp["result"];
    if r["isError"] == true {
        Err(r["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        let v = r["structuredContent"]["result"].clone();
        assert_eq!(r["content"][0]["text"].as_str().unwrap(), v.to_string(), "text content mirrors structured content");
        Ok(v)
    }
}

fn run_cli(db: &Path, steps: &[(String, Value)]) -> Vec<Value> {
    steps
        .iter()
        .map(|(op, a)| {
            let (ok, out) = cli(db, &["call", op, &a.to_string()]);
            let env: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(
                (env["schema"].as_str(), env["command"].as_str(), env["ok"].as_bool()),
                (Some("kanithanj.cli/v1"), Some(op.as_str()), Some(ok))
            );
            outcome(if ok { Ok(env["data"].clone()) } else { Err(env["error"].as_str().unwrap().to_string()) })
        })
        .collect()
}

fn run_mcp_stdio(db: &Path, steps: &[(String, Value)]) -> Vec<Value> {
    let mut p = Rpc::spawn(MCP, db);
    let (_, init) = p.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "contract", "version": "0"}}));
    assert_eq!(init["result"]["serverInfo"]["name"], "kanithanj");
    p.notify("notifications/initialized");
    steps
        .iter()
        .map(|(op, a)| outcome(mcp_result(&p.request("tools/call", json!({"name": op, "arguments": a})).1)))
        .collect()
}

struct Http {
    child: Child,
    addr: String,
}
impl Http {
    fn spawn(db: &Path) -> Http {
        let mut child = Command::new(MCP)
            .arg("--db")
            .arg(db)
            .args(["--http", "127.0.0.1:0"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut l = String::new();
        BufReader::new(child.stderr.take().unwrap()).read_line(&mut l).unwrap();
        let addr = l.trim().rsplit("http://").next().unwrap().trim_end_matches("/mcp").to_string();
        Http { child, addr }
    }
    fn post(&self, path: &str, body: &Value, origin: Option<&str>) -> (String, String) {
        let mut s = TcpStream::connect(&self.addr).unwrap();
        let b = body.to_string();
        let o = origin.map(|o| format!("Origin: {o}\r\n")).unwrap_or_default();
        write!(s, "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{o}Content-Length: {}\r\n\r\n{b}", self.addr, b.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let (head, body) = out.split_once("\r\n\r\n").unwrap();
        (head.lines().next().unwrap().to_string(), body.to_string())
    }
    fn rpc(&self, id: u64, method: &str, params: Value) -> Value {
        let (status, body) =
            self.post("/mcp", &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}), None);
        assert!(status.contains("200"), "{status}");
        serde_json::from_str(&body).unwrap()
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn run_mcp_http(db: &Path, steps: &[(String, Value)]) -> Vec<Value> {
    let h = Http::spawn(db);
    assert_eq!(
        h.rpc(
            0,
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "c", "version": "0"}})
        )["result"]["protocolVersion"],
        "2025-06-18"
    );
    steps
        .iter()
        .enumerate()
        .map(|(i, (op, a))| {
            outcome(mcp_result(&h.rpc(i as u64 + 1, "tools/call", json!({"name": op, "arguments": a}))))
        })
        .collect()
}

fn run_acp(db: &Path, steps: &[(String, Value)]) -> Vec<Value> {
    let mut p = Rpc::spawn(ACP, db);
    let (_, init) = p.request("initialize", json!({"protocolVersion": 1, "clientCapabilities": {}}));
    assert_eq!(init["result"]["protocolVersion"], 1);
    let (_, s) = p.request("session/new", json!({"cwd": "/tmp", "mcpServers": []}));
    let sid = s["result"]["sessionId"].as_str().unwrap().to_string();
    let cmds = p.read();
    assert_eq!(cmds["params"]["update"]["sessionUpdate"], "available_commands_update");
    steps
        .iter()
        .map(|(op, a)| {
            let (notes, resp) = p.request(
                "session/prompt",
                json!({"sessionId": sid, "prompt": [{"type": "text", "text": format!("/{op} {a}")}]}),
            );
            assert_eq!(resp["result"]["stopReason"], "end_turn");
            let call = &notes[0]["params"]["update"];
            assert_eq!(call["sessionUpdate"], "tool_call");
            let done = &notes[1]["params"]["update"];
            assert_eq!(
                (done["sessionUpdate"].as_str(), &done["toolCallId"]),
                (Some("tool_call_update"), &call["toolCallId"])
            );
            outcome(match done["status"].as_str() {
                Some("completed") => Ok(done["rawOutput"]["result"].clone()),
                _ => Err(done["rawOutput"]["error"].as_str().unwrap().to_string()),
            })
        })
        .collect()
}

#[test]
fn every_interface_gives_identical_results() {
    let steps = steps();
    let runs: Vec<(&str, Vec<Value>)> = [
        ("cli", run_cli as fn(&Path, &[(String, Value)]) -> Vec<Value>),
        ("mcp-stdio", run_mcp_stdio),
        ("mcp-http", run_mcp_http),
        ("acp", run_acp),
    ]
    .into_iter()
    .map(|(name, f)| {
        let d = tempfile::tempdir().unwrap();
        let db = store(d.path());
        (name, f(&db, &steps))
    })
    .collect();
    let (_, want) = &runs[0];
    for (name, got) in &runs[1..] {
        for (i, (a, b)) in want.iter().zip(got).enumerate() {
            assert!(a == b, "step {i} ({}) differs between cli and {name}:\n{a}\n{b}", steps[i].0);
        }
        assert_eq!(want.len(), got.len());
    }
    let golden: Value =
        json!(steps.iter().zip(want).map(|((op, _), r)| json!({"op": op, "result": r})).collect::<Vec<_>>());
    let text = serde_json::to_string_pretty(&golden).unwrap().replace(fix().to_str().unwrap(), "$FIX") + "\n";
    let p = fix().join("interfaces/results.json");
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&p, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&p).expect("missing golden"), text, "results drifted from results.json");
    // The scenario covers errors and every operation.
    let ops: std::collections::BTreeSet<&str> = steps.iter().map(|(o, _)| o.as_str()).collect();
    assert_eq!(ops.len(), kanithanj_app::api::OPS.len(), "every operation is in the scenario");
    assert!(want.iter().filter(|r| r.get("error").is_some()).count() >= 4);
}

#[test]
fn tools_are_labelled_and_none_submits() {
    let d = tempfile::tempdir().unwrap();
    let db = store(d.path());
    let mut p = Rpc::spawn(MCP, &db);
    let tools = p.request("tools/list", json!({})).1["result"]["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "profile",
            "export",
            "claim_verify",
            "skill_verify",
            "role_verify",
            "consent",
            "consent_set",
            "activity",
            "claims_verify",
            "claims_reopen",
            "claim_reopen",
            "claim_reject",
            "claim_fix",
            "postings",
            "match",
            "today",
            "today_last",
            "filters",
            "view",
            "parse",
            "nav",
            "keys",
            "command",
            "undo",
            "redo",
            "mic",
            "voice_start",
            "voice",
            "voice_audio",
            "voice_log",
            "pack_save",
            "pack_rules",
            "packs",
            "pack",
            "search"
        ]
    );
    for t in tools.as_array().unwrap() {
        let (name, desc) = (t["name"].as_str().unwrap(), t["description"].as_str().unwrap());
        assert!(
            !name.contains("submit")
                && !name.contains("apply")
                && !desc.to_lowercase().contains("submits an application"),
            "{name}"
        );
        let a = &t["annotations"];
        let effect = t["_meta"]["kanithanj/effect"].as_str().unwrap();
        assert_eq!(a["readOnlyHint"] == true, effect == "read", "{name}");
        assert_eq!(a["destructiveHint"] == true, effect == "destructive", "{name}");
        assert_eq!(a["openWorldHint"], false);
        match effect {
            "read" => assert!(desc.ends_with("Read only."), "{name}"),
            "stateful" => assert!(desc.starts_with("STATEFUL"), "{name}"),
            "destructive" => assert!(desc.starts_with("DESTRUCTIVE"), "{name}"),
            e => panic!("{e}"),
        }
        assert_eq!(t["inputSchema"]["type"], "object");
    }
    let destructive: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["annotations"]["destructiveHint"] == true)
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(destructive, ["claim_reject", "claim_fix", "keys", "command", "voice", "voice_audio"]);
    // Unknown tools (including any submit) are refused by every interface.
    let r = p.request("tools/call", json!({"name": "submit_application", "arguments": {}})).1;
    assert_eq!(r["error"]["code"], -32602);
    let (ok, out) = cli(&db, &["call", "submit_application"]);
    assert!(!ok && out.contains("unknown operation"));
    let mut a = Rpc::spawn(ACP, &db);
    a.request("initialize", json!({"protocolVersion": 1}));
    let sid = a.request("session/new", json!({"cwd": "/tmp", "mcpServers": []})).1["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    let cmds = a.read();
    let kinds: Vec<(String, String)> = cmds["params"]["update"]["availableCommands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].as_str().unwrap().into(), c["_meta"]["kanithanj/effect"].as_str().unwrap().into()))
        .collect();
    assert_eq!(kinds.len(), names.len());
    let (notes, _) = a.request(
        "session/prompt",
        json!({"sessionId": sid, "prompt": [{"type": "text", "text": "/submit_application {}"}]}),
    );
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["params"]["update"]["sessionUpdate"], "agent_message_chunk", "help text, no tool call");
    let (notes, _) = a.request("session/prompt", json!({"sessionId": sid, "prompt": [{"type": "text", "text": "/claim_reject {\"id\":\"project:dotfiles:repo\"}"}]}));
    assert_eq!(notes[0]["params"]["update"]["kind"], "edit", "writes show as edit tool calls in ACP");
    assert_eq!(notes[0]["params"]["update"]["_meta"]["kanithanj/effect"], "destructive");
    // A thin ACP client can send plain command strings; they run through the `command` operation.
    let (notes, _) = a.request(
        "session/prompt",
        json!({"sessionId": sid, "prompt": [{"type": "text", "text": ":verify skill:react:declared"}]}),
    );
    assert_eq!(notes[0]["params"]["update"]["rawInput"], json!({"text": ":verify skill:react:declared"}));
    assert_eq!(notes[1]["params"]["update"]["rawOutput"]["result"]["applied"][0]["op"], "claim_verify");
}

#[test]
fn agui_events_are_the_same_from_cli_and_http() {
    let d = tempfile::tempdir().unwrap();
    let db = store(d.path());
    let (ok, out) = cli(&db, &["agui", "claim_verify", r#"{"id":"skill:react:declared"}"#, "run-1"]);
    assert!(ok);
    let ev: Vec<Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let types: Vec<&str> = ev.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(
        types,
        [
            "RUN_STARTED",
            "TOOL_CALL_START",
            "TOOL_CALL_ARGS",
            "TOOL_CALL_END",
            "TOOL_CALL_RESULT",
            "STATE_DELTA",
            "RUN_FINISHED"
        ]
    );
    assert_eq!(ev[5]["delta"][0]["path"], "/claims/skill:react:declared");
    assert_eq!(ev[6]["result"]["status"], "verified");

    let d2 = tempfile::tempdir().unwrap();
    let h = Http::spawn(&store(d2.path()));
    let (status, sse) = h.post(
        "/agui",
        &json!({"op": "claim_verify", "args": {"id": "skill:react:declared"}, "run_id": "run-1"}),
        Some("http://127.0.0.1:4180"),
    );
    assert!(status.contains("200"));
    let frames: Vec<Value> =
        sse.split("\n\n").filter_map(|b| b.strip_prefix("data: ")).map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(frames, ev, "same events over SSE");

    // Reads have no STATE_DELTA; errors end in RUN_ERROR.
    let (_, out) = cli(&db, &["agui", "filters"]);
    assert!(!out.contains("STATE_DELTA"));
    let (ok, out) = cli(&db, &["agui", "match", r#"{"posting_id":999}"#]);
    assert!(!ok);
    assert_eq!(serde_json::from_str::<Value>(out.lines().last().unwrap()).unwrap()["type"], "RUN_ERROR");
}

#[test]
fn http_is_local_only() {
    let d = tempfile::tempdir().unwrap();
    let db = store(d.path());
    let h = Http::spawn(&db);
    assert!(h.addr.starts_with("127.0.0.1:"));
    let (status, _) =
        h.post("/mcp", &json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}), Some("https://evil.example"));
    assert!(status.contains("403"), "{status}");
    let (status, _) =
        h.post("/mcp", &json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}), Some("http://localhost:4180"));
    assert!(status.contains("200"));
    let (status, _) = h.post("/mcp", &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), None);
    assert!(status.contains("202"));
    let o = Command::new(MCP).arg("--db").arg(&db).args(["--http", "0.0.0.0:0"]).output().unwrap();
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("127.0.0.1 only"));
}

fn raw(addr: &str, req: &str) -> String {
    let mut s = TcpStream::connect(addr).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out.lines().next().unwrap_or("").to_string()
}

#[test]
fn http_refuses_rebinding_hosts_non_json_and_survives_bad_dates() {
    let d = tempfile::tempdir().unwrap();
    let h = Http::spawn(&store(d.path()));
    let b = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let req = |host: &str, ct: &str| {
        format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\n\r\n{b}", b.len())
    };
    let port = h.addr.rsplit(':').next().unwrap();
    assert!(raw(&h.addr, &req(&format!("evil.test:{port}"), "application/json")).contains("421"));
    assert!(raw(
        &h.addr,
        &format!("POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", b.len())
    )
    .contains("421"));
    assert!(raw(&h.addr, &req(&format!("localhost:{}", port.parse::<u16>().unwrap() ^ 1), "application/json"))
        .contains("421"));
    assert!(raw(&h.addr, &req(&h.addr, "text/plain")).contains("415"));
    assert!(raw(&h.addr, &req(&format!("localhost:{port}"), "application/json")).contains("200"));
    // Non-ASCII and wrong-typed arguments are errors, not a crashed server.
    for args in [json!({"date": "aaaaaaaaaå"}), json!({"n": -1}), json!({"n": "5"}), json!({"n": 0})] {
        let r = h.rpc(2, "tools/call", json!({"name": "today", "arguments": args}));
        assert_eq!(r["result"]["isError"], true, "{args}");
    }
    let r = h.rpc(4, "tools/call", json!({"name": "search", "arguments": {"inputs": {}, "limit": 1_000_000}}));
    assert_eq!(r["result"]["isError"], false, "the bridge's full-index limit stays allowed");
    let r = h.rpc(5, "tools/call", json!({"name": "search", "arguments": {"inputs": {}, "limit": 0}}));
    assert_eq!(r["result"]["isError"], true);
    assert!(h.rpc(3, "ping", json!({}))["result"].is_object(), "still serving");
}
