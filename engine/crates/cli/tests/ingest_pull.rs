fn run(args: &[&str]) -> Result<String, String> {
    let mut a = vec!["kanithanj", "--now", "2026-11-18T12:00:00+00:00"];
    a.extend_from_slice(args);
    kanithanj_cli::run(&a)
}

#[test]
fn help_names_the_default_and_a_raw_board_needs_no_source_rank() {
    let help = run(&["ingest", "--help"]).unwrap();
    assert!(help.contains("bundled source_rank.csv"), "{help}");
    assert!(!help.contains("required"), "{help}");

    let d = tempfile::tempdir().unwrap();
    let pull = d.path().join("board.json");
    std::fs::write(
        &pull,
        r#"{"jobs":[{"title":"Backend Engineer","jobUrl":"https://jobs.ashbyhq.com/northwind/aaaaaaaa-0000-4000-8000-000000000001","location":"Stockholm","isListed":true,"publishedAt":"2026-11-01T00:00:00Z","descriptionPlain":"Build ledger services."}]}"#,
    )
    .unwrap();
    let out =
        run(&["--home", d.path().to_str().unwrap(), "ingest", "--run", "run-board", "--pull", pull.to_str().unwrap()])
            .unwrap();
    assert!(out.contains("1 postings"), "{out}");
}
