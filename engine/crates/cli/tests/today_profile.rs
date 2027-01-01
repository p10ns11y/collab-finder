use std::path::PathBuf;

fn k(home: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let mut a = vec!["kanithanj", "--home", home.to_str().unwrap(), "--now", "2026-11-18T12:00:00+00:00"];
    a.extend_from_slice(args);
    kanithanj_cli::run(&a)
}

#[test]
fn today_without_a_profile_says_it_used_the_default() {
    let d = tempfile::tempdir().unwrap();
    let posts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/board/postings.json");
    let ledger = d.path().join("ledger.jsonl");
    std::fs::write(&ledger, "").unwrap();
    let ledger_s = ledger.to_str().unwrap();
    let out = k(
        d.path(),
        &["today", "--run", "run-default-profile", "--postings", posts.to_str().unwrap(), "--ledger", ledger_s],
    )
    .unwrap();
    assert!(
        out.contains("profile: default (max_age_days 21, daily_cap 3, max_active_per_firm 1, reject_window_days 90)"),
        "{out}"
    );
    let named = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/top5-2026-10-17/profile.json");
    let out = k(
        d.path(),
        &[
            "today",
            "--run",
            "run-named-profile",
            "--profile",
            named.to_str().unwrap(),
            "--postings",
            posts.to_str().unwrap(),
            "--ledger",
            ledger_s,
        ],
    )
    .unwrap();
    assert!(out.contains(&format!("profile: {}", named.display())), "{out}");
}
