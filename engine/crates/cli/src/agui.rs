//! AG-UI adapter: contract events -> AG-UI events, served as SSE. Thin and read-only: it replays a run log;
//! actions still go through the CLI or `serve` (never submits).
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;

/// One run's contract events as an AG-UI stream: RUN_STARTED, per event STEP_STARTED / STEP_FINISHED,
/// data as STATE_DELTA (JSON Patch under /steps/<step>), needs_user and failed as CUSTOM, then RUN_FINISHED.
/// Every frame built from a core event carries that event, unchanged, in `rawEvent` (the AG-UI base-event field),
/// so a client can rebuild the contract stream without loss. RUN_STARTED / RUN_FINISHED have no core event.
pub fn to_agui(run_id: &str, events: &[Value]) -> Vec<Value> {
    let mut out = vec![json!({"type": "RUN_STARTED", "threadId": run_id, "runId": run_id})];
    for e in events {
        let step = e["step"].as_str().unwrap_or("unknown");
        let ts = &e["ts"];
        out.push(match e["status"].as_str().unwrap_or_default() {
            "running" => json!({"type": "STEP_STARTED", "stepName": step, "timestamp": ts, "rawEvent": e}),
            "done" => json!({"type": "STEP_FINISHED", "stepName": step, "timestamp": ts, "rawEvent": e}),
            "needs_user" => json!({"type": "CUSTOM", "name": "needs_user", "value": {"step": step, "awaits": e["data"]["awaits"], "actions": e["data"]["actions"]}, "timestamp": ts, "rawEvent": e}),
            other => json!({"type": "CUSTOM", "name": format!("step_{other}"), "value": {"step": step}, "timestamp": ts, "rawEvent": e}),
        });
        if !e["data"].is_null() {
            let patch = json!([{"op": "add", "path": format!("/steps/{step}"), "value": e["data"]}]);
            out.push(json!({"type": "STATE_DELTA", "delta": patch, "rawEvent": e}));
        }
    }
    out.push(json!({"type": "RUN_FINISHED", "threadId": run_id, "runId": run_id}));
    out
}

pub fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

/// Response for one request line: `GET /runs/<run_id> HTTP/1.1` -> SSE body; anything else 404/400.
pub fn respond(home: &Path, request_line: &str) -> (u16, String) {
    let mut parts = request_line.split_whitespace();
    let (Some("GET"), Some(path)) = (parts.next(), parts.next()) else { return (400, "bad request\n".into()) };
    let Some(run_id) = path.strip_prefix("/runs/") else { return (404, "not found\n".into()) };
    if !kanithanj_core::contract::valid_run_id(run_id) {
        return (400, "bad run id\n".into());
    }
    match kanithanj_core::log::read_run(&home.join("runs").join(format!("{run_id}.jsonl"))) {
        Ok(ev) if !ev.is_empty() => (200, sse(&to_agui(run_id, &ev))),
        _ => (404, "no such run\n".into()),
    }
}

/// Serve until `max` requests (None = forever). Each request gets the whole replay and the connection closes.
pub fn serve_agui(home: &Path, addr: &str, max: Option<usize>, mut ready: impl FnMut(&str)) -> Result<(), String> {
    let l = TcpListener::bind(addr).map_err(|e| format!("{addr}: {e}"))?;
    ready(&l.local_addr().map_err(|e| e.to_string())?.to_string());
    for (n, s) in l.incoming().enumerate() {
        let mut s = s.map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(&s).read_line(&mut line).map_err(|e| e.to_string())?;
        let (code, body) = respond(home, &line);
        let ct = if code == 200 { "text/event-stream" } else { "text/plain" };
        let head = format!("HTTP/1.1 {code} {}\r\nContent-Type: {ct}\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if code == 200 { "OK" } else { "ERR" }, body.len());
        s.write_all(head.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
        if max.is_some_and(|m| n + 1 >= m) {
            break;
        }
    }
    Ok(())
}
