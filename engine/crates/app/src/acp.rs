//! ACP agent over the core operation table (session 5, https://agentclientprotocol.com): JSON-RPC 2.0,
//! newline-delimited on stdio. Each prompt line is `/<operation> {json args}`, or a CCM command string
//! (`:verify <id>`, `5j`, `gq`) run through the `command` operation;
//! each runs as an ACP tool call (kind `read` or `edit`) whose rawOutput is the core result. Stateful and
//! destructive commands say so in their description. Nothing here submits an application.
use crate::api::{self, Effect};
use crate::store::Store;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub const PROTOCOL: u64 = 1;

pub struct Agent {
    sessions: Vec<String>,
    calls: u64,
}

impl Default for Agent {
    fn default() -> Self {
        Self::new()
    }
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}
fn err(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}
fn update(session: &str, u: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": u}})
}

pub fn commands() -> Value {
    Value::Array(
        api::OPS
            .iter()
            .map(|o| {
                json!({"name": o.name, "description": o.description, "input": {"hint": "JSON arguments object"},
                "_meta": {"kanithanj/effect": o.effect.as_str()}})
            })
            .collect(),
    )
}

impl Agent {
    pub fn new() -> Self {
        Agent { sessions: vec![], calls: 0 }
    }

    /// One message in; the messages to write out, in order (notifications first, then the response).
    pub fn handle(&mut self, st: &mut Store, msg: &Value) -> Vec<Value> {
        let Some(id) = msg.get("id").cloned() else { return vec![] }; // session/cancel etc.: nothing runs async
        let p = &msg["params"];
        match msg["method"].as_str().unwrap_or("") {
            "initialize" => vec![ok(
                &id,
                json!({"protocolVersion": PROTOCOL,
                "agentCapabilities": {"loadSession": false, "promptCapabilities": {"image": false, "audio": false, "embeddedContext": false}},
                "authMethods": [], "agentInfo": {"name": "kanithanj", "title": "kanithanj core", "version": env!("CARGO_PKG_VERSION")}}),
            )],
            "session/new" => {
                let sid = format!("sess-{}", self.sessions.len() + 1);
                self.sessions.push(sid.clone());
                vec![
                    ok(&id, json!({"sessionId": sid})),
                    update(
                        &sid,
                        json!({"sessionUpdate": "available_commands_update", "availableCommands": commands()}),
                    ),
                ]
            }
            "session/prompt" => {
                let sid = p["sessionId"].as_str().unwrap_or("").to_string();
                if !self.sessions.contains(&sid) {
                    return vec![err(&id, -32602, "unknown session")];
                }
                let mut out = vec![];
                for b in p["prompt"].as_array().into_iter().flatten().filter(|b| b["type"] == "text") {
                    for line in b["text"].as_str().unwrap_or("").lines().map(str::trim).filter(|l| !l.is_empty()) {
                        out.extend(self.run(st, &sid, line));
                    }
                }
                out.push(ok(&id, json!({"stopReason": "end_turn"})));
                out
            }
            m => vec![err(&id, -32601, &format!("method not found: {m}"))],
        }
    }

    fn run(&mut self, st: &mut Store, sid: &str, line: &str) -> Vec<Value> {
        let help = || {
            update(
                sid,
                json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text",
            "text": format!("Commands: {}. Usage: /<command> {{json args}}. Nothing here submits an application.",
                api::OPS.iter().map(|o| o.name).collect::<Vec<_>>().join(", "))}}),
            )
        };
        // `/<op> {json}` calls an operation; any other line is a command string (`:verify <id>`, `5j`, `gq`).
        let Some(rest) = line.strip_prefix('/') else {
            return self.tool(st, sid, api::op("command").unwrap(), json!({"text": line}));
        };
        let (name, raw) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let Some(o) = api::op(name) else { return vec![help()] };
        let args: Value = if raw.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str(raw) {
                Ok(v) => v,
                Err(e) => {
                    return vec![update(
                        sid,
                        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": format!("bad JSON arguments: {e}")}}),
                    )]
                }
            }
        };
        self.tool(st, sid, o, args)
    }

    fn tool(&mut self, st: &mut Store, sid: &str, o: &api::Op, args: Value) -> Vec<Value> {
        let name = o.name;
        self.calls += 1;
        let tc = format!("call-{}", self.calls);
        let kind = if o.effect == Effect::Read { "read" } else { "edit" };
        let mut out = vec![update(
            sid,
            json!({"sessionUpdate": "tool_call", "toolCallId": tc, "title": o.title, "kind": kind,
            "status": "in_progress", "rawInput": args, "_meta": {"kanithanj/effect": o.effect.as_str()}}),
        )];
        let (status, raw_out, text) = match api::call(st, name, &args) {
            Ok(v) => ("completed", json!({"result": v}), v.to_string()),
            Err(e) => ("failed", json!({"error": e}), e),
        };
        out.push(update(
            sid,
            json!({"sessionUpdate": "tool_call_update", "toolCallId": tc, "status": status, "rawOutput": raw_out,
            "content": [{"type": "content", "content": {"type": "text", "text": text}}]}),
        ));
        out
    }
}

pub fn serve_stdio(st: &mut Store, input: impl BufRead, mut out: impl Write) -> std::io::Result<()> {
    let mut a = Agent::new();
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msgs = match serde_json::from_str::<Value>(&line) {
            Ok(m) => a.handle(st, &m),
            Err(e) => vec![err(&Value::Null, -32700, &e.to_string())],
        };
        for m in msgs {
            writeln!(out, "{m}")?;
        }
        out.flush()?;
    }
    Ok(())
}
