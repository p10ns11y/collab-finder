//! CLI scrape flags: ATS URLs are rejected before any network call.
use kanithanj_cli::run;

#[test]
fn scrape_ats_url_is_rejected_without_network() {
    let d = tempfile::tempdir().unwrap();
    let ev = d.path().join("evidence");
    std::fs::create_dir(&ev).unwrap();
    let home = d.path().to_str().unwrap();
    let evs = ev.to_str().unwrap();
    let err = run(&[
        "kanithanj",
        "--home",
        home,
        "--now",
        "2026-11-10T12:00:00+00:00",
        "ingest",
        "--run",
        "run-fc",
        "--url",
        "https://jobs.ashbyhq.com/acme/role-1",
        "--evidence-dir",
        evs,
        "--firm",
        "Acme",
    ])
    .unwrap_err();
    assert!(err.contains("ashby"), "{err}");
    assert!(err.contains("ATS pull"), "{err}");
}
