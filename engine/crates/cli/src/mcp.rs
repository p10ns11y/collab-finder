//! `kanithanj mcp`: MCP over stdio (newline-delimited JSON-RPC 2.0). A thin adapter: every tool calls the same
//! CLI function and returns its text. Deny by default (KSP-40): only read-only tools are exposed unless the
//! operator passes `--allow`. Nothing here can submit an application; `mark_submitted` only records that he did.
use crate::run;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::Path;

pub const PROTOCOL: &str = "2025-06-18";
/// Exposed without --allow: they only read the run store.
pub const READ_ONLY: [&str; 4] = ["why", "status", "followups", "apply_url"];

struct Tool {
    name: &'static str,
    cmd: &'static str,
    /// (json arg, cli flag, required)
    args: &'static [(&'static str, &'static str, bool)],
    about: &'static str,
}

const TOOLS: [Tool; 7] = [
    Tool {
        name: "why",
        cmd: "why",
        args: &[("run", "--run", true), ("id", "--id", true)],
        about: "Why a posting ranks where it does: checks and factors from the select trace. Read-only.",
    },
    Tool { name: "status", cmd: "status", args: &[("run", "--run", true)], about: "Where a run stands. Read-only." },
    Tool {
        name: "followups",
        cmd: "followups",
        args: &[("due_by", "--due-by", false)],
        about: "Follow-ups across runs, soonest first. Read-only.",
    },
    Tool {
        name: "apply_url",
        cmd: "apply",
        args: &[("run", "--run", true)],
        about: "The picked posting's apply URL. He opens and submits it himself.",
    },
    Tool {
        name: "approve",
        cmd: "approve",
        args: &[("run", "--run", true), ("id", "--id", true)],
        about: "Approve a pick (his decision; needs --allow approve).",
    },
    Tool {
        name: "prepare",
        cmd: "prepare",
        args: &[("run", "--run", true), ("ledger", "--ledger", false)],
        about: "Render PACK.md for the approved pick. Never submits (needs --allow prepare). Pass ledger or set KANITHANJ_LEDGER.",
    },
    Tool {
        name: "mark_submitted",
        cmd: "submitted",
        args: &[("run", "--run", true)],
        about: "Record that HE submitted. Idempotent by `key` (needs --allow mark_submitted).",
    },
];

fn schema(t: &Tool) -> Value {
    let mut props = serde_json::Map::new();
    let mut req = vec![];
    for (a, _, r) in t.args {
        props.insert((*a).into(), json!({"type": "string"}));
        if *r {
            req.push(*a);
        }
    }
    if t.name == "mark_submitted" {
        props.insert("key".into(), json!({"type": "string", "description": "idempotency key, e.g. posting id + date"}));
        req.push("key");
    }
    json!({"type": "object", "properties": props, "required": req, "additionalProperties": false})
}

fn text(s: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": s}], "isError": is_error})
}

fn call(home: &Path, allow: &BTreeSet<String>, name: &str, a: &Value) -> Value {
    let Some(t) = TOOLS.iter().find(|t| t.name == name) else { return text(&format!("unknown tool {name}"), true) };
    if !allow.contains(name) {
        return text(&format!("tool {name} is denied (deny by default; start with --allow {name})"), true);
    }
    let h = home.to_string_lossy().to_string();
    let mut argv: Vec<String> = vec!["kanithanj".into(), "--home".into(), h, t.cmd.into()];
    for (k, flag, req) in t.args {
        match a[*k].as_str() {
            Some(v) => argv.extend([(*flag).to_string(), v.to_string()]),
            None if *req => return text(&format!("missing argument {k}"), true),
            None => {}
        }
    }
    let effects = home.join("mcp-effects.jsonl");
    let key = a["key"].as_str().map(String::from);
    if name == "mark_submitted" {
        let Some(k) = &key else { return text("missing argument key", true) };
        let seen = std::fs::read_to_string(&effects).unwrap_or_default();
        if seen.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|v| v["key"] == k.as_str()) {
            return text(&format!("already recorded for key {k}; nothing done"), false);
        }
    }
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    match run(&refs) {
        Ok(out) => {
            if let (Some(k), "mark_submitted") = (&key, name) {
                let line = json!({"key": k, "tool": name}).to_string() + "\n";
                let _ = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&effects)
                    .and_then(|mut f| f.write_all(line.as_bytes()));
            }
            text(&out, false)
        }
        Err(e) => text(&e, true),
    }
}

fn runs(home: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(home.join("runs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".jsonl")).map(String::from))
        .collect();
    v.sort();
    v
}

fn read_resource(home: &Path, uri: &str) -> Result<String, String> {
    let rest = uri.strip_prefix("kanithanj://runs/").ok_or("unknown resource")?;
    let (run_id, kind) = rest.split_once('/').ok_or("unknown resource")?;
    if !kanithanj_core::contract::valid_run_id(run_id) {
        return Err("bad run id".into());
    }
    match kind {
        "events" => {
            std::fs::read_to_string(home.join("runs").join(format!("{run_id}.jsonl"))).map_err(|e| e.to_string())
        }
        "candidates" => {
            let t: Value = serde_json::from_str(
                &std::fs::read_to_string(home.join("store").join(run_id).join("traces.json"))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let c: Vec<Value> = t
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["gates_passed"] == true)
                .map(|x| json!({"posting_id": x["posting_id"], "firm": x["firm"], "title": x["title"], "city": x["city"], "meets_criteria_pct": x["meets_criteria_pct"], "score": x["score"], "preference_score": x["preference_score"], "general_score": x["general_score"], "combined_score": x["combined_score"], "preference": x["preference"], "general": {"score": x["general"]["score"], "coverage": x["general"]["coverage"], "factors_used": x["general"]["factors_used"], "unknown_factors": x["general"]["unknown_factors"]}, "combined": x["combined"], "vetoed": x["general"]["vetoed"]}))
                .collect();
            serde_json::to_string_pretty(&c).map_err(|e| e.to_string())
        }
        _ => Err("unknown resource".into()),
    }
}

/// One JSON-RPC line in, at most one line out (notifications get none).
pub fn mcp_line(home: &Path, allow: &BTreeSet<String>, line: &str) -> Option<Value> {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}))
        }
    };
    let id = req.get("id").cloned()?;
    let p = &req["params"];
    let ok = |r: Value| Some(json!({"jsonrpc": "2.0", "id": id, "result": r}));
    let err = |code: i64, m: &str| Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}));
    match req["method"].as_str().unwrap_or_default() {
        "initialize" => ok(json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {"tools": {}, "resources": {}},
            "serverInfo": {"name": "kanithanj", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Thin adapter over the kanithanj CLI. Deny by default; never submits applications."
        })),
        "ping" => ok(json!({})),
        "tools/list" => ok(
            json!({"tools": TOOLS.iter().filter(|t| allow.contains(t.name)).map(|t| json!({"name": t.name, "description": t.about, "inputSchema": schema(t)})).collect::<Vec<_>>()}),
        ),
        "tools/call" => ok(call(home, allow, p["name"].as_str().unwrap_or_default(), &p["arguments"])),
        "resources/list" => ok(json!({"resources": runs(home).iter().flat_map(|r| [
            json!({"uri": format!("kanithanj://runs/{r}/events"), "name": format!("{r} events"), "mimeType": "application/jsonl"}),
            json!({"uri": format!("kanithanj://runs/{r}/candidates"), "name": format!("{r} candidates"), "mimeType": "application/json"}),
        ]).collect::<Vec<_>>()})),
        "resources/read" => {
            let uri = p["uri"].as_str().unwrap_or_default();
            match read_resource(home, uri) {
                Ok(t) => ok(json!({"contents": [{"uri": uri, "mimeType": "text/plain", "text": t}]})),
                Err(e) => err(-32002, &e),
            }
        }
        m => err(-32601, &format!("method not found: {m}")),
    }
}

pub fn mcp_loop(home: &Path, allow: &BTreeSet<String>, input: impl BufRead, mut out: impl Write) -> Result<(), String> {
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(r) = mcp_line(home, allow, &line) {
            writeln!(out, "{r}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Read-only defaults plus whatever the operator allows explicitly; unknown names are rejected.
pub fn allow_set(extra: &[String]) -> Result<BTreeSet<String>, String> {
    let mut s: BTreeSet<String> = READ_ONLY.iter().map(|x| x.to_string()).collect();
    for e in extra.iter().flat_map(|x| x.split(',')).filter(|x| !x.is_empty()) {
        if !TOOLS.iter().any(|t| t.name == e) {
            return Err(format!("--allow {e}: no such tool"));
        }
        s.insert(e.to_string());
    }
    Ok(s)
}
