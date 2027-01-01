//! Consent: off by default; start lasts for its session; enable lasts until the next version; consent changes never
//! block undoing his own changes. Activity reads back all three records. MCP offers the slash commands.
use kanithanj_app::consent::version;
use kanithanj_app::{api::call, bundled, mcp, store::Store, CHARTS};
use serde_json::json;
use std::path::Path;

fn open(p: &Path) -> Store {
    Store::open(p, "laptop-1", CHARTS.iter().map(|(id, _)| bundled(id).unwrap()).collect()).unwrap()
}
fn state(s: &Store, session: Option<&str>) -> String {
    s.consent(session).unwrap()["state"].as_str().unwrap().to_string()
}

#[test]
fn off_then_session_then_trusted_until_the_version_changes() {
    let d = tempfile::tempdir().unwrap();
    let mut s = open(&d.path().join("k.db"));
    assert_eq!(state(&s, Some("a")), "off");
    assert_eq!(s.consent(None).unwrap()["said"], "Off: the app only does what you tap.");
    assert!(s.consent_set("start", None).is_err(), "start needs a session");
    assert_eq!(s.consent_set("start", Some("a")).unwrap()["state"], "session");
    assert_eq!(state(&s, Some("a")), "session");
    assert_eq!(state(&s, Some("b")), "off", "a new start of the app is a new session");
    assert_eq!(state(&s, None), "off");
    assert_eq!(s.consent_set("stop", Some("a")).unwrap()["state"], "off");
    let t = s.consent_set("enable", None).unwrap();
    assert_eq!((t["state"].as_str(), t["version"].as_str()), (Some("trusted"), Some(version().as_str())));
    assert_eq!(state(&s, Some("anything")), "trusted");
    // A different version: off again, and it says why.
    s.set_pref("consent", &json!({"mode": "trusted", "version": "0.0.0-old", "at": "x"}).to_string()).unwrap();
    assert_eq!(state(&s, None), "off");
    assert_eq!(
        s.consent(None).unwrap()["said"],
        "Off: a new version is running. Turn it on again if you still want it."
    );
    assert_eq!(s.consent_set("disable", None).unwrap()["state"], "off");
    assert!(s.consent_set("go", None).is_err());
}

#[test]
fn consent_changes_never_block_undo_and_activity_reads_them_back() {
    let d = tempfile::tempdir().unwrap();
    let mut s = open(&d.path().join("k.db"));
    s.import_cv(Path::new(&format!("{}/../../contract/fixtures/profile/cv-claims.md", env!("CARGO_MANIFEST_DIR"))))
        .unwrap();
    let id = s.skill_claims("rust", "check").unwrap()[0].clone();
    call(&mut s, "claim_verify", &json!({"id": id})).unwrap();
    call(&mut s, "consent_set", &json!({"mode": "start", "session": "a"})).unwrap();
    call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(
        s.claim_status(&id).unwrap().as_deref(),
        Some("check"),
        "undo reached his change past the consent change"
    );
    let a = call(&mut s, "activity", &json!({"n": 10})).unwrap();
    assert_eq!(a["changes"][0]["op"], "claim_verify");
    assert_eq!(a["changes"][0]["state"], "undone");
    assert!(a["statuses"].as_array().unwrap().iter().any(|x| x["instance"] == format!("claim:{id}")));
    assert_eq!(a["consent"][0]["how"], "start");
}

#[test]
fn mcp_offers_slash_commands_that_only_instruct() {
    let d = tempfile::tempdir().unwrap();
    let mut s = open(&d.path().join("k.db"));
    let init = mcp::handle(&mut s, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})).unwrap();
    assert!(init["result"]["capabilities"]["prompts"].is_object());
    let list = mcp::handle(&mut s, &json!({"jsonrpc": "2.0", "id": 2, "method": "prompts/list"})).unwrap();
    let names: Vec<&str> =
        list["result"]["prompts"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["start", "stop", "enable", "disable", "today", "facts", "activity"]);
    let get = |s: &mut Store, n: &str| {
        mcp::handle(s, &json!({"jsonrpc": "2.0", "id": 3, "method": "prompts/get", "params": {"name": n}})).unwrap()
    };
    let start = get(&mut s, "start")["result"]["messages"][0]["content"]["text"].as_str().unwrap().to_string();
    assert!(
        start.contains("consent_set") && start.contains("\"start\"") && start.contains("session \"mcp-"),
        "{start}"
    );
    assert!(get(&mut s, "enable")["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .starts_with("Ask me first"));
    let facts = get(&mut s, "facts")["result"]["messages"][0]["content"]["text"].as_str().unwrap().to_string();
    assert!(facts.contains("Only after I answer") && facts.contains("Never call claim_reject unless"));
    assert_eq!(get(&mut s, "nope")["error"]["code"], -32602);
    assert_eq!(state(&s, None), "off", "a prompt never acts by itself");
}
