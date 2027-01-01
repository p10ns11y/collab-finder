//! c29 AG-UI adapter: contract events -> AG-UI events over SSE; replays a run with no core logic.
use kanithanj_cli::agui::{respond, serve_agui, sse, to_agui};
use serde_json::{json, Value};
use std::io::{Read, Write};

fn ev(step: &str, status: &str, data: Value) -> Value {
    json!({"ts": "2026-10-20T15:00:00Z", "run_id": "run-a", "step": step, "status": status, "data": data})
}

#[test]
fn maps_contract_events_to_agui() {
    let evs = [
        ev("find", "running", json!({"source": "pull"})),
        ev("find", "done", Value::Null),
        ev("pick", "needs_user", json!({"awaits": "approve", "actions": ["approve", "steer"]})),
        ev("pack", "failed", json!({"error": "x"})),
    ];
    let a = to_agui("run-a", &evs);
    let types: Vec<&str> = a.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(
        types,
        [
            "RUN_STARTED",
            "STEP_STARTED",
            "STATE_DELTA",
            "STEP_FINISHED",
            "CUSTOM",
            "STATE_DELTA",
            "CUSTOM",
            "STATE_DELTA",
            "RUN_FINISHED"
        ]
    );
    assert_eq!(a[0], json!({"type": "RUN_STARTED", "threadId": "run-a", "runId": "run-a"}));
    assert_eq!(a[1]["stepName"], "find");
    assert_eq!(a[2]["delta"], json!([{"op": "add", "path": "/steps/find", "value": {"source": "pull"}}]));
    assert_eq!(a[4]["name"], "needs_user");
    assert_eq!(a[4]["value"], json!({"step": "pick", "awaits": "approve", "actions": ["approve", "steer"]}));
    assert_eq!(a[6]["name"], "step_failed");
    // Every frame from a core event carries it unchanged in `rawEvent`; run frames have none.
    let raw: Vec<&Value> = a[1..a.len() - 1].iter().map(|f| &f["rawEvent"]).collect();
    assert_eq!(raw, [&evs[0], &evs[0], &evs[1], &evs[2], &evs[2], &evs[3], &evs[3]]);
    assert!(a[0].get("rawEvent").is_none() && a[8].get("rawEvent").is_none());
    assert_eq!(sse(&a[..1]), "data: {\"type\":\"RUN_STARTED\",\"threadId\":\"run-a\",\"runId\":\"run-a\"}\n\n");
}

#[test]
fn sse_endpoint_replays_a_run_and_rejects_bad_paths() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("runs")).unwrap();
    let line = |e: Value| e.to_string() + "\n";
    let full = |s: &str, st: &str| json!({"ts": "2026-10-20T15:00:00Z", "run_id": "run-a", "step": s, "status": st, "si_used": false, "system": "det", "confidence": null, "model": "det:x@1", "escalated_from": null, "cache": null, "data": {"n": 1}});
    std::fs::write(d.path().join("runs/run-a.jsonl"), line(full("find", "running")) + &line(full("find", "done")))
        .unwrap();
    let (code, body) = respond(d.path(), "GET /runs/run-a HTTP/1.1\r\n");
    assert_eq!(code, 200);
    assert_eq!(body.matches("data: ").count(), 6, "{body}");
    assert!(body.ends_with("{\"type\":\"RUN_FINISHED\",\"threadId\":\"run-a\",\"runId\":\"run-a\"}\n\n"), "{body}");
    assert_eq!(respond(d.path(), "GET /runs/run-zz HTTP/1.1").0, 404);
    assert_eq!(respond(d.path(), "GET /runs/../etc HTTP/1.1").0, 400);
    assert_eq!(respond(d.path(), "GET /other HTTP/1.1").0, 404);
    assert_eq!(respond(d.path(), "POST /runs/run-a HTTP/1.1").0, 400);

    let (tx, rx) = std::sync::mpsc::channel();
    let home = d.path().to_path_buf();
    let h = std::thread::spawn(move || serve_agui(&home, "127.0.0.1:0", Some(2), |a| tx.send(a.to_string()).unwrap()));
    let addr = rx.recv().unwrap();
    let get = |path: &str| {
        let mut s = std::net::TcpStream::connect(&addr).unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        r
    };
    let ok = get("/runs/run-a");
    assert!(ok.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"), "{ok}");
    assert!(ok.contains("\"type\":\"STEP_FINISHED\""));
    let nf = get("/runs/run-q");
    assert!(nf.starts_with("HTTP/1.1 404 ERR\r\nContent-Type: text/plain"), "{nf}");
    h.join().unwrap().unwrap();
}
