//! CLI contract (kanithanj.cli/v1): the machine-facing commands print one JSON envelope each,
//! and their output on the synthetic fixtures matches the goldens in contract/fixtures/cli/
//! (which contract/check/validate.py validates against contract/schemas/cli.schema.json).
//! Regenerate with UPDATE_GOLDEN=1 cargo test -p kanithanj-app --test cli_contract.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(db: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_kanithanj-state")).arg(db).args(args).output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap())
}

fn json(db: &Path, args: &[&str]) -> (bool, Value) {
    let (ok, out) = run(db, args);
    assert_eq!(out.lines().count(), 1, "{args:?}: exactly one JSON line");
    (ok, serde_json::from_str(&out).unwrap())
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("k.db");
    let fx = root().join("contract/fixtures");
    assert!(run(&db, &["import-linkedin", fx.join("profile/linkedin").to_str().unwrap()]).0);
    assert!(run(&db, &["import-github", fx.join("profile/github-repos.json").to_str().unwrap()]).0);
    let (_, p) = run(&db, &["profile"]);
    let p: Value = serde_json::from_str(&p).unwrap();
    for e in p["entities"].as_array().unwrap() {
        for c in e["claims"].as_array().unwrap() {
            let id = c["id"].as_str().unwrap();
            if id.starts_with("role:") || id.ends_with(":language") || id == "skill:react:declared" {
                assert!(run(&db, &["claim", id, "VERIFY"]).0, "{id}");
            }
        }
    }
    assert!(run(&db, &["ingest-postings", fx.join("today/postings.jsonl").to_str().unwrap()]).0);
    (dir, db)
}

fn golden(name: &str, v: &Value) {
    let p = root().join("contract/fixtures/cli").join(format!("{name}.json"));
    let text = serde_json::to_string_pretty(v).unwrap() + "\n";
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&p, text).unwrap();
    } else {
        let want = std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("missing golden {p:?}"));
        assert_eq!(serde_json::from_str::<Value>(&want).unwrap(), *v, "{name} drifted from its golden");
    }
}

fn envelope(v: &Value, command: &str, ok: bool) {
    assert_eq!(v["schema"], "kanithanj.cli/v1");
    assert_eq!(v["command"], command);
    assert_eq!(v["ok"], ok);
}

#[test]
fn json_commands_match_goldens() {
    let (_d, db) = setup();
    let (ok, v) = json(&db, &["today-last"]);
    assert!(ok);
    envelope(&v, "today-last", true);
    assert!(v["data"].is_null(), "nothing built yet");
    golden("today-last-empty", &v);

    let (ok, v) = json(&db, &["today", "2026-10-23"]);
    assert!(ok);
    envelope(&v, "today", true);
    let rows = v["data"]["rows"].as_array().unwrap();
    assert!(!rows.is_empty());

    golden("today", &v);

    let (_, last) = json(&db, &["today-last"]);
    assert_eq!(last["data"], v["data"], "today-last is the list exactly as shown");

    let id = rows[0]["id"].as_i64().unwrap().to_string();
    let (ok, m) = json(&db, &["match", &id]);
    assert!(ok);
    envelope(&m, "match", true);
    assert_eq!(m["data"]["match"], rows[0]["match"], "match explains the same thing Today shows");
    golden("match", &m);

    let (ok, f) = json(&db, &["filters"]);
    assert!(ok);
    envelope(&f, "filters", true);
    assert_eq!(f["data"]["target_only"], true);
    golden("filters", &f);

    let (ok, nf) = json(&db, &["today", "2026-10-23", r#"{"regions":["SE"]}"#, "5"]);
    assert!(ok);
    assert!(nf["data"]["rows"].as_array().unwrap().iter().all(|r| r["region"] == "SE"));
    golden("today-se", &nf);
}

#[test]
fn errors_are_json_envelopes_too() {
    let (_d, db) = setup();
    for (args, cmd) in [
        (vec!["match", "999"], "match"),
        (vec!["match", "x"], "match"),
        (vec!["today", "not-a-date"], "today"),
        (vec!["today", "2026-10-23", "{bad"], "today"),
        (vec!["today", "2026-10-23", "{}", "ten"], "today"),
    ] {
        let (ok, v) = json(&db, &args);
        assert!(!ok, "{args:?} exits non-zero");
        envelope(&v, cmd, false);
        assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()));
        assert!(v.get("data").is_none());
    }
    let (ok, v) = json(&db, &["match", "999"]);
    assert!(!ok);
    golden("match-error", &v);
}

#[test]
fn ops_table_and_schema_agree() {
    let (_d, db) = setup();
    let (ok, v) = json(&db, &["ops"]);
    assert!(ok);
    envelope(&v, "ops", true);
    golden("ops", &v);
    let schema: Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("contract/schemas/cli.schema.json")).unwrap())
            .unwrap();
    let allowed = schema["properties"]["command"]["enum"].as_array().unwrap();
    for o in kanithanj_app::api::OPS {
        assert!(allowed.contains(&Value::from(o.name)), "{} missing from cli.schema.json", o.name);
    }
    let (ok, v) = json(&db, &["call", "filters"]);
    assert!(ok);
    let (_, f) = json(&db, &["filters"]);
    assert_eq!(v["data"], f["data"], "call filters == filters");
    golden("call-claim-error", &json(&db, &["call", "claim_verify", r#"{"id":"nope"}"#]).1);
}
