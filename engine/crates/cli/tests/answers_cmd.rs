fn run(args: &[&str]) -> Result<String, String> {
    let mut a = vec!["kanithanj", "--now", "2026-11-18T12:00:00+00:00"];
    a.extend_from_slice(args);
    kanithanj_cli::run(&a)
}

#[test]
fn answers_and_the_submit_sheet_follow_the_cv() {
    let d = tempfile::tempdir().unwrap();
    let form = d.path().join("form.json");
    let cv = d.path().join("cv.json");
    let out = d.path().join("answers.json");
    let sheet = d.path().join("SUBMIT.md");
    std::fs::write(
        &form,
        r#"{"form":{"fields":[
            {"label":"Preferred name","type":"String","required":true},
            {"label":"Which languages do you use?","type":"MultiValueSelect","required":false},
            {"label":"Phone","type":"String","required":true}
        ]}}"#,
    )
    .unwrap();
    std::fs::write(&cv, r#"{"person":{"name":"Alex Example"},"skills":[{"name":"Rust"}]}"#).unwrap();
    let text = run(&[
        "answers",
        "--form",
        form.to_str().unwrap(),
        "--cv",
        cv.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ])
    .unwrap();
    assert!(text.contains("$.person.name"), "{text}");
    assert!(text.contains("$.skills"), "{text}");
    let sheet_text = run(&[
        "pack",
        "--submit-ready",
        "--form",
        form.to_str().unwrap(),
        "--cv",
        cv.to_str().unwrap(),
        "--out",
        sheet.to_str().unwrap(),
    ])
    .unwrap();
    assert!(sheet_text.contains("Preferred name (String, required): Alex Example"), "{sheet_text}");
    assert!(sheet_text.contains("Enter in a single-line field can submit the form."), "{sheet_text}");
    assert!(sheet_text.contains("Resume autofill overwrites fields you already typed."), "{sheet_text}");
    assert!(sheet_text.contains("type this by hand"), "{sheet_text}");
    std::fs::write(&cv, r#"{"person":{"name":"Sam Example"},"skills":[{"name":"Rust"}]}"#).unwrap();
    let again = run(&[
        "answers",
        "--form",
        form.to_str().unwrap(),
        "--cv",
        cv.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ])
    .unwrap();
    assert!(again.contains("Sam Example"), "{again}");
    assert!(!again.contains("Alex Example"), "{again}");
}
