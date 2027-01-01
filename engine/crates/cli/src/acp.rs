//! `kanithanj acp`: Agent Client Protocol over stdio (newline JSON-RPC 2.0). Thin: a prompt is one command line
//! ("why <run> <id>", "status <run>", "followups", "apply_url <run>", "approve <run> <id>", "prepare <run> <ledger>"),
//! run through the same CLI. Deny by default like MCP: approve/prepare need --allow, and even then the agent asks
//! the client first (session/request_permission = needs_user). Never submits.
use crate::mcp::allow_set;
use crate::run;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::Path;

pub const PROTOCOL_VERSION: u64 = 1;
/// (command word, cli subcommand, positional flags, asks the client first)
const CMDS: [(&str, &str, &[&str], bool); 6] = [
    ("why", "why", &["--run", "--id"], false),
    ("status", "status", &["--run"], false),
    ("followups", "followups", &[], false),
    ("apply_url", "apply", &["--run"], false),
    ("approve", "approve", &["--run", "--id"], true),
    ("prepare", "prepare", &["--run", "--ledger"], true),
];

pub struct Acp<'a> {
    home: &'a Path,
    allow: BTreeSet<String>,
    sessions: Vec<String>,
    next_id: u64,
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}
fn error(id: &Value, code: i64, m: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}})
}
fn chunk(sid: &str, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})
}

impl<'a> Acp<'a> {
    pub fn new(home: &'a Path, extra: &[String]) -> Result<Self, String> {
        Ok(Acp { home, allow: allow_set(extra)?, sessions: vec![], next_id: 0 })
    }

    /// Handle one inbound line; `out` gets every line to send; `ask` sends a request to the client and
    /// returns its response (used for permission prompts).
    pub fn handle(&mut self, line: &str, out: &mut Vec<Value>, ask: &mut dyn FnMut(Value) -> Option<Value>) {
        let req: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return out.push(error(&Value::Null, -32700, &e.to_string())),
        };
        let Some(id) = req.get("id").cloned() else { return };
        let p = &req["params"];
        match req["method"].as_str().unwrap_or_default() {
            "initialize" => out.push(reply(&id, json!({
                "protocolVersion": PROTOCOL_VERSION,
                "agentCapabilities": {"loadSession": false, "promptCapabilities": {"image": false, "audio": false, "embeddedContext": false}},
                "authMethods": [],
                "agentInfo": {"name": "kanithanj", "version": env!("CARGO_PKG_VERSION")}
            }))),
            "session/new" => {
                let sid = format!("sess-{}", self.sessions.len() + 1);
                self.sessions.push(sid.clone());
                out.push(reply(&id, json!({"sessionId": sid})));
            }
            "session/cancel" => out.push(reply(&id, json!({}))),
            "session/prompt" => {
                let sid = p["sessionId"].as_str().unwrap_or_default().to_string();
                if !self.sessions.contains(&sid) {
                    return out.push(error(&id, -32602, "unknown session"));
                }
                let text: String = p["prompt"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let msg = self.prompt(&sid, &text, ask);
                out.push(chunk(&sid, &msg.0));
                out.push(reply(&id, json!({"stopReason": msg.1})));
            }
            m => out.push(error(&id, -32601, &format!("method not found: {m}"))),
        }
    }

    fn prompt(&mut self, sid: &str, text: &str, ask: &mut dyn FnMut(Value) -> Option<Value>) -> (String, &'static str) {
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some((word, rest)) = words.split_first() else { return ("empty prompt".into(), "end_turn") };
        let Some((name, cmd, flags, gated)) = CMDS.iter().find(|c| c.0 == *word) else {
            let known: Vec<&str> = CMDS.iter().map(|c| c.0).collect();
            return (format!("unknown command {word}; known: {}", known.join(", ")), "end_turn");
        };
        if !self.allow.contains(*name) {
            return (format!("{name} is denied (deny by default; start with --allow {name})"), "refusal");
        }
        if rest.len() != flags.len() {
            return (format!("{name} needs {} argument(s): {}", flags.len(), flags.join(" ")), "end_turn");
        }
        if *gated {
            self.next_id += 1;
            let rid = format!("perm-{}", self.next_id);
            let r = ask(json!({"jsonrpc": "2.0", "id": rid, "method": "session/request_permission", "params": {
                "sessionId": sid,
                "toolCall": {"toolCallId": rid, "title": text, "kind": "edit", "status": "pending"},
                "options": [{"optionId": "allow", "name": "Allow once", "kind": "allow_once"}, {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]
            }}));
            let chosen = r.as_ref().and_then(|v| v["result"]["outcome"]["optionId"].as_str()).unwrap_or("reject");
            if chosen != "allow" {
                return (format!("{name} not run: you did not allow it"), "refusal");
            }
        }
        let mut argv: Vec<String> =
            vec!["kanithanj".into(), "--home".into(), self.home.to_string_lossy().into(), (*cmd).into()];
        for (f, v) in flags.iter().zip(rest) {
            argv.extend([(*f).to_string(), (*v).to_string()]);
        }
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        match run(&refs) {
            Ok(o) => (o, "end_turn"),
            Err(e) => (e, "end_turn"),
        }
    }
}

pub fn acp_loop(home: &Path, extra: &[String], input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    let mut a = Acp::new(home, extra)?;
    let mut lines = input.lines();
    while let Some(l) = lines.next() {
        let l = l.map_err(|e| e.to_string())?;
        if l.trim().is_empty() {
            continue;
        }
        let mut out = vec![];
        let mut ask = |req: Value| -> Option<Value> {
            writeln!(output, "{req}").ok()?;
            output.flush().ok()?;
            let resp = lines.next()?.ok()?;
            serde_json::from_str(&resp).ok()
        };
        a.handle(&l, &mut out, &mut ask);
        for v in out {
            writeln!(output, "{v}").map_err(|e| e.to_string())?;
        }
        output.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}
