use std::path::Path;

fn run(args: &[&str]) -> Result<String, String> {
    let mut a = vec!["kanithanj", "--now", "2026-11-18T12:00:00+00:00"];
    a.extend_from_slice(args);
    kanithanj_cli::run(&a)
}

#[test]
fn check_writes_the_evidence_file_from_fixtures_and_does_not_need_the_network() {
    let d = tempfile::tempdir().unwrap();
    let posting = d.path().join("posting.json");
    let form = d.path().join("form.json");
    let out = d.path().join("evidence.json");
    std::fs::write(
        &posting,
        r#"{"jobs":[{"id":"aaaaaaaa-0000-4000-8000-000000000001","title":"Backend Engineer","descriptionPlain":"Build ledger services.","isListed":true}]}"#,
    )
    .unwrap();
    std::fs::write(
        &form,
        r#"{"applicationForm":{"sections":[{"fieldEntries":[{"isRequired":false,"field":{"type":"MultiValueSelect","title":"Which languages do you use?","selectableValues":[{"label":"Rust"},{"label":"Go"}]}}]}]}}"#,
    )
    .unwrap();
    let text = run(&[
        "check",
        "--url",
        "https://jobs.ashbyhq.com/northwind/aaaaaaaa-0000-4000-8000-000000000001",
        "--posting",
        posting.to_str().unwrap(),
        "--form",
        form.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ])
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["form"]["fields"][0]["type"], "MultiValueSelect");
    assert_eq!(v["form"]["fields"][0]["options"], serde_json::json!(["Rust", "Go"]));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), text);
    let err = run(&["check", "--url", "https://jobs.example.test/1", "--out", out.to_str().unwrap()]).unwrap_err();
    assert!(err.contains("Ashby"), "{err}");
    assert!(Path::new(out.to_str().unwrap()).is_file());
}
