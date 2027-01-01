//! A2A adapter: `kanithanj serve --a2a ADDR --fixtures DIR`. Agent card at /.well-known/agent.json and JSON-RPC
//! (message/send, tasks/get) at POST /. Thin: skills run the same CLI steps. Deny by default: find_today is
//! read-only; prepare_pick (find, approve the top pick, render PACK.md) needs --allow prepare_pick. Never submits.
use crate::run;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

pub struct A2a {
    pub home: PathBuf,
    /// Dir with profile.json, postings.json, and ledger.jsonl (the handoff's input).
    pub fixtures: PathBuf,
    pub now: String,
    pub allow_prepare: bool,
    tasks: Vec<Value>,
}

pub fn card(url: &str) -> Value {
    json!({
        "name": "kanithanj",
        "description": "Finds today's job pick and prepares an application pack. Never submits; he submits himself.",
        "url": url,
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": "0.3.0",
        "capabilities": {"streaming": false, "pushNotifications": false},
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": [
            {"id": "find_today", "name": "Find today's picks", "description": "Hard rules over the postings; ranked survivors. Read-only.", "tags": ["jobs"]},
            {"id": "prepare_pick", "name": "Find and prepare today's pick", "description": "Find, take the top survivor, render PACK.md. Denied unless the operator allows prepare_pick.", "tags": ["jobs"]}
        ]
    })
}

impl A2a {
    pub fn new(home: &Path, fixtures: &Path, now: &str, allow: &[String]) -> Result<Self, String> {
        let mut allow_prepare = false;
        for a in allow.iter().flat_map(|x| x.split(',')).filter(|x| !x.is_empty()) {
            match a {
                "prepare_pick" => allow_prepare = true,
                other => return Err(format!("--allow {other}: no such A2A skill")),
            }
        }
        Ok(A2a { home: home.into(), fixtures: fixtures.into(), now: now.into(), allow_prepare, tasks: vec![] })
    }

    fn cli(&self, args: &[&str]) -> Result<String, String> {
        let h = self.home.to_string_lossy().to_string();
        let mut v = vec!["kanithanj", "--home", &h, "--now", &self.now];
        v.extend_from_slice(args);
        run(&v)
    }

    fn task(&mut self, ctx: &Value, state: &str, text: &str, artifact: Option<(&str, String)>) -> Value {
        let id = format!("task-{}", self.tasks.len() + 1);
        let mut t = json!({"kind": "task", "id": id, "contextId": ctx, "status": {"state": state, "message": {"kind": "message", "role": "agent", "messageId": format!("{id}-m"), "parts": [{"kind": "text", "text": text}]}}, "artifacts": []});
        if let Some((name, body)) = artifact {
            t["artifacts"] =
                json!([{"artifactId": format!("{id}-a"), "name": name, "parts": [{"kind": "text", "text": body}]}]);
        }
        self.tasks.push(t.clone());
        t
    }

    fn send(&mut self, msg: &Value) -> Value {
        let ctx = msg["contextId"].clone();
        let text: String = msg["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let run_id = format!("run-a2a-{}", self.tasks.len() + 1);
        let (prof, posts, ledger) = (
            self.fixtures.join("profile.json"),
            self.fixtures.join("postings.json"),
            self.fixtures.join("ledger.jsonl"),
        );
        let (prof, posts, ledger) = (
            prof.to_string_lossy().to_string(),
            posts.to_string_lossy().to_string(),
            ledger.to_string_lossy().to_string(),
        );
        let wants_prepare = text.contains("prepare");
        if !text.contains("find") && !wants_prepare {
            return self.task(&ctx, "rejected", "unknown request; skills: find_today, prepare_pick", None);
        }
        if wants_prepare && !self.allow_prepare {
            return self.task(
                &ctx,
                "rejected",
                "prepare_pick is denied (deny by default; operator must allow prepare_pick)",
                None,
            );
        }
        let found =
            match self.cli(&["today", "--run", &run_id, "--profile", &prof, "--postings", &posts, "--ledger", &ledger])
            {
                Ok(o) => o,
                Err(e) => return self.task(&ctx, "failed", &e, None),
            };
        if !wants_prepare {
            return self.task(&ctx, "completed", &format!("{run_id}: today's survivors"), Some(("today", found)));
        }
        let surv: Value = std::fs::read_to_string(self.home.join("store").join(&run_id).join("survivors.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(json!([]));
        let Some(top) = surv[0]["posting_id"].as_str().map(String::from) else {
            return self.task(&ctx, "completed", &format!("{run_id}: no survivors today; nothing to prepare"), None);
        };
        let steps = self
            .cli(&["approve", "--run", &run_id, "--id", &top])
            .and_then(|_| self.cli(&["prepare", "--run", &run_id, "--ledger", &ledger]));
        if let Err(e) = steps {
            return self.task(&ctx, "failed", &e, None);
        }
        let pack = std::fs::read_to_string(self.home.join("packs").join(&run_id).join("PACK.md")).unwrap_or_default();
        self.task(
            &ctx,
            "input-required",
            &format!("{run_id}: pack for {top} ready. Open the posting and submit it yourself; nothing was submitted."),
            Some(("PACK.md", pack)),
        )
    }

    /// One JSON-RPC body in, one JSON-RPC response out.
    pub fn rpc(&mut self, body: &str) -> Value {
        let req: Value = match serde_json::from_str(body) {
            Ok(v) => v,
            Err(e) => return json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}),
        };
        let id = req["id"].clone();
        let ok = |r: Value| json!({"jsonrpc": "2.0", "id": id, "result": r});
        match req["method"].as_str().unwrap_or_default() {
            "message/send" => ok(self.send(&req["params"]["message"])),
            "tasks/get" => {
                let tid = req["params"]["id"].as_str().unwrap_or_default();
                match self.tasks.iter().find(|t| t["id"] == tid) {
                    Some(t) => ok(t.clone()),
                    None => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32001, "message": "task not found"}}),
                }
            }
            m => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method not found: {m}")}})
            }
        }
    }

    /// HTTP routing: GET /.well-known/agent.json, POST / (JSON-RPC).
    pub fn http(&mut self, method: &str, path: &str, body: &str, base: &str) -> (u16, String) {
        match (method, path) {
            ("GET", "/.well-known/agent.json") | ("GET", "/.well-known/agent-card.json") => {
                (200, card(base).to_string())
            }
            ("POST", "/") => (200, self.rpc(body).to_string()),
            _ => (404, json!({"error": "not found"}).to_string()),
        }
    }
}

pub fn serve_a2a(a: &mut A2a, addr: &str, max: Option<usize>, mut ready: impl FnMut(&str)) -> Result<(), String> {
    let l = TcpListener::bind(addr).map_err(|e| format!("{addr}: {e}"))?;
    let local = l.local_addr().map_err(|e| e.to_string())?.to_string();
    ready(&local);
    let base = format!("http://{local}/");
    for (n, s) in l.incoming().enumerate() {
        let mut s = s.map_err(|e| e.to_string())?;
        let mut r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let mut first = String::new();
        r.read_line(&mut first).map_err(|e| e.to_string())?;
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).map_err(|e| e.to_string())? == 0 || h.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = vec![0u8; len.min(1 << 20)];
        r.read_exact(&mut body).map_err(|e| e.to_string())?;
        let mut parts = first.split_whitespace();
        let (m, p) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (code, out) = a.http(m, p, &String::from_utf8_lossy(&body), &base);
        let head = format!(
            "HTTP/1.1 {code} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            if code == 200 { "OK" } else { "ERR" },
            out.len()
        );
        s.write_all(head.as_bytes()).and_then(|_| s.write_all(out.as_bytes())).map_err(|e| e.to_string())?;
        if max.is_some_and(|m| n + 1 >= m) {
            break;
        }
    }
    Ok(())
}
