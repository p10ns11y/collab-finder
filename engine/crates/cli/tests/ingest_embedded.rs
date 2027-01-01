use std::fs;

#[test]
fn url_ingest_reads_embedded_job_data_and_does_not_ask_for_a_key() {
    let d = tempfile::tempdir().unwrap();
    let html = d.path().join("page.html");
    fs::write(
        &html,
        r#"<html><script type="application/ld+json">{"@type":"JobPosting","title":"Ledger Engineer","description":"Build the ledger."}</script></html>"#,
    )
    .unwrap();
    let ev = d.path().join("evidence");
    let args = [
        "kanithanj",
        "--home",
        d.path().to_str().unwrap(),
        "--now",
        "2026-11-18T12:00:00+00:00",
        "ingest",
        "--run",
        "run-embedded",
        "--url",
        "https://jobs.example.test/northwind/1",
        "--html",
        html.to_str().unwrap(),
        "--evidence-dir",
        ev.to_str().unwrap(),
    ];
    let out = kanithanj_cli::run(&args).unwrap();
    assert!(out.contains("1 posting from embedded"), "{out}");
    assert!(!out.contains("FIRECRAWL_API_KEY"), "{out}");
}
