//! History file resolution for `today` / `approve`: --history, then data-dir, then tracker home.
//! Fixtures are synthetic (Acme, example.test).
use kanithanj_cli::run;
use kanithanj_core::log::read_run;
use serde_json::{json, Value};
use std::path::Path;

const NOW: &str = "2026-10-19T12:00:00+00:00";

fn k(home: &Path, args: &[&str]) -> Result<String, String> {
    let mut owned =
        vec!["kanithanj".into(), "--home".into(), home.to_str().unwrap().into(), "--now".into(), NOW.into()];
    owned.extend(args.iter().map(|s| (*s).to_string()));
    let cmd = args.first().copied().unwrap_or("");
    let needs = matches!(cmd, "today" | "pack" | "prepare");
    let has = args.windows(2).any(|w| w[0] == "--ledger") || args.contains(&"--skip-dedupe");
    let env = std::env::var_os("KANITHANJ_LEDGER").is_some_and(|s| !s.is_empty());
    let ledger = home.join("empty-ledger.jsonl");
    if needs && !has && !env {
        if !ledger.exists() {
            std::fs::write(&ledger, "").unwrap();
        }
        owned.push("--ledger".into());
        owned.push(ledger.to_str().unwrap().into());
    }
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    run(&refs)
}

fn write_json(dir: &Path, name: &str, v: &Value) -> String {
    let p = dir.join(name);
    std::fs::write(&p, serde_json::to_string(v).unwrap()).unwrap();
    p.to_str().unwrap().to_string()
}

fn profile() -> Value {
    json!({"max_age_days": 21, "daily_cap": 3, "max_active_per_firm": 1, "reject_window_days": 90})
}

fn acme_posting() -> Value {
    json!([{
        "posting_id": "acme-fs-product",
        "url": "https://jobs.example.test/acme/fullstack",
        "firm": "Acme",
        "title": "Fullstack Engineer - Product Engineering",
        "source": "file",
        "fetched_at": NOW,
        "content_hash": "test",
        "open": true,
        "published_at": "2026-10-18T00:00:00Z",
        "location": "Example City",
        "country": "XX",
        "work_permit": "yes"
    }])
}

fn acme_reject() -> Value {
    json!([{
        "firm": "Acme AB",
        "title": "AI Software Engineer",
        "outcome": "rejected",
        "at": "2026-08-20T00:00:00Z"
    }])
}

fn pick_running(home: &Path, run_id: &str) -> Value {
    let evs = read_run(&home.join(format!("runs/{run_id}.jsonl"))).unwrap();
    evs.into_iter().find(|e| e["step"] == "pick" && e["status"] == "running").unwrap()
}

#[test]
fn today_reads_history_from_home_and_blocks_same_firm() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    write_json(home.path(), "history.json", &acme_reject());
    let out = k(home.path(), &["today", "--run", "run-home-hist", "--profile", &prof, "--postings", &posts]).unwrap();
    assert!(out.contains("same_firm_reject"), "{out}");
    assert!(out.contains("AI Software Engineer"), "{out}");
    assert!(out.contains("2026-08-20"), "{out}");
    assert!(!out.contains("acme-fs-product  Acme"), "{out}");
    let running = pick_running(home.path(), "run-home-hist");
    assert_eq!(running["data"]["history_source"], "home", "{running}");
}

#[test]
fn today_prefers_history_flag_over_data_dir_and_home() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    write_json(home.path(), "history.json", &acme_reject());
    write_json(data.path(), "history.json", &acme_reject());
    let flag = write_json(work.path(), "history.json", &json!([]));
    let out = k(
        home.path(),
        &[
            "today",
            "--run",
            "run-flag-hist",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--data-dir",
            data.path().to_str().unwrap(),
            "--history",
            &flag,
        ],
    )
    .unwrap();
    assert!(out.contains("acme-fs-product"), "{out}");
    assert!(!out.contains("same_firm_reject"), "{out}");
    let running = pick_running(home.path(), "run-flag-hist");
    assert_eq!(running["data"]["history_source"], "flag", "{running}");
}

#[test]
fn today_prefers_data_dir_over_home() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    write_json(home.path(), "history.json", &json!([]));
    write_json(data.path(), "history.json", &acme_reject());
    let out = k(
        home.path(),
        &[
            "today",
            "--run",
            "run-dd-hist",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--data-dir",
            data.path().to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(out.contains("same_firm_reject"), "{out}");
    let running = pick_running(home.path(), "run-dd-hist");
    assert_eq!(running["data"]["history_source"], "data-dir", "{running}");
}

#[test]
fn today_errors_on_unreadable_history_flag() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    let bad = work.path().join("history.json");
    std::fs::write(&bad, "not-json").unwrap();
    let err = k(
        home.path(),
        &[
            "today",
            "--run",
            "run-bad-hist",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--history",
            bad.to_str().unwrap(),
        ],
    )
    .unwrap_err();
    assert!(err.contains("history.json"), "{err}");
}

#[test]
fn today_errors_on_unreadable_home_history() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    std::fs::write(home.path().join("history.json"), "not-json").unwrap();
    let err =
        k(home.path(), &["today", "--run", "run-bad-home", "--profile", &prof, "--postings", &posts]).unwrap_err();
    assert!(err.contains("history.json"), "{err}");
}

#[test]
fn approve_refuses_when_home_history_blocks() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let prof = write_json(work.path(), "profile.json", &profile());
    let posts = write_json(work.path(), "postings.json", &acme_posting());
    write_json(home.path(), "history.json", &acme_reject());
    k(home.path(), &["today", "--run", "run-appr", "--profile", &prof, "--postings", &posts]).unwrap();
    let err = k(home.path(), &["approve", "--run", "run-appr", "--id", "acme-fs-product"]).unwrap_err();
    assert!(err.contains("not in today's pick queue"), "{err}");
}
