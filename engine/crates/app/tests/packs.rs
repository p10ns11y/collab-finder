//! Packs and outcomes (session 8b): append-only versions, answer rules, refusals. Synthetic data only.
use kanithanj_app::{api, bundled, packs::check_answer, store::Store, CHARTS};
use serde_json::{json, Value};

fn open(p: &std::path::Path) -> Store {
    Store::open(p, "test", CHARTS.iter().map(|(id, _)| bundled(id).unwrap()).collect()).unwrap()
}

fn pack(cv: &str, status: &str) -> Value {
    json!({"key": "k", "company": "Example Co", "title": "Engineer", "apply_url": "https://jobs.example.test/a",
        "cv_path": cv, "answers": [{"field": "Salary", "value": "Open to discuss", "source": "you"}],
        "liveness": {"status": status, "evidence": "synthetic", "checked_at": "2026-10-23T08:00:00Z"}})
}

#[test]
fn packs_are_versioned_never_edited_or_deleted() {
    let d = tempfile::tempdir().unwrap();
    let cv = d.path().join("cv.txt");
    std::fs::write(&cv, "synthetic cv").unwrap();
    let mut st = open(&d.path().join("a.db"));
    let cv = cv.to_str().unwrap();
    assert_eq!(api::call(&mut st, "pack_save", &pack(cv, "open")).unwrap()["version"], 1);
    assert_eq!(api::call(&mut st, "pack_save", &pack(cv, "open")).unwrap()["version"], 2);
    assert!(api::call(&mut st, "pack_save", &pack(cv, "unknown")).is_err(), "unknown liveness is not open");
    let p = api::call(&mut st, "pack", &json!({"key": "k"})).unwrap();
    assert_eq!(
        (p["version"].clone(), p["outcome"].clone(), p["cv_changed"].clone()),
        (json!(2), json!("ready, awaiting user submit"), json!(false))
    );
    std::fs::write(d.path().join("cv.txt"), "edited").unwrap();
    assert_eq!(api::call(&mut st, "pack", &json!({"key": "k"})).unwrap()["cv_changed"], true);
    drop(st);
    let c = rusqlite::Connection::open(d.path().join("a.db")).unwrap();
    for sql in
        ["DELETE FROM pack", "UPDATE pack SET title='x'", "DELETE FROM outcome", "UPDATE outcome SET label='submitted'"]
    {
        assert!(c.execute(sql, []).is_err(), "{sql} must be refused");
    }
    assert!(
        c.execute("INSERT INTO outcome(pack_key,pack_version,state,label,at) VALUES('k',2,'submitted','x','t')", [])
            .is_err(),
        "the core can only write the ready outcome"
    );
}

#[test]
fn answer_rules() {
    let r = json!({"blocked_numbers": ["4612345"], "pairs": [{"all": ["acme", "lead"], "require": "senior", "reason": "r"}]});
    assert!(check_answer(&r, "f", "call +46 12 345", "you").is_err());
    assert!(check_answer(&r, "f", "call +46 99 345", "you").is_ok());
    assert!(check_answer(&r, "f", "ACME Lead", "cv").is_err());
    assert!(check_answer(&r, "f", "Acme lead, then Senior", "cv").is_ok());
    assert!(check_answer(&r, "f", "Acme", "cv").is_ok());
    assert!(check_answer(&r, "f", "x", " ").is_err());
    assert!(check_answer(&json!({}), "f", "anything 4612345", "you").is_ok());
    assert!(check_answer(&json!({"blocked_numbers": [""]}), "f", "1", "you").is_ok());
}

#[test]
fn no_operation_submits() {
    assert!(api::OPS.iter().all(|o| !o.name.contains("submit")));
    let d = tempfile::tempdir().unwrap();
    let mut st = open(&d.path().join("a.db"));
    assert!(api::call(&mut st, "submit_application", &json!({})).is_err());
    assert!(api::call(&mut st, "pack_rules", &json!({"rules": []})).is_err());
}

#[test]
fn operation_table_has_no_submit_send_pay_or_sign() {
    const FORBIDDEN: [&str; 4] = ["submit", "send", "pay", "sign"];
    for op in api::OPS {
        let tokens: Vec<&str> = op.name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        for bad in FORBIDDEN {
            assert!(!tokens.iter().any(|t| t.eq_ignore_ascii_case(bad)), "operation {} must not {bad}", op.name);
        }
    }
    let d = tempfile::tempdir().unwrap();
    let mut st = open(&d.path().join("a.db"));
    for name in ["submit", "send", "pay", "sign", "submit_application", "message_send"] {
        assert!(api::op(name).is_none(), "{name}");
        assert!(api::call(&mut st, name, &json!({})).is_err(), "{name}");
    }
}
