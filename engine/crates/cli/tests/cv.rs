use std::process::Command;

#[test]
fn cv_subcommand_in_help() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let out = Command::new(bin).arg("--help").output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("cv"), "{text}");
}

/// End to end on the committed fictional fixture. Needs typst + python3/jsonschema, so CI runs it in
/// the `cv` job (`--include-ignored`); the plain `rust` job has no typst.
#[test]
#[ignore = "needs typst; run by the cv CI job"]
fn cv_release_builds_then_reuses_without_phone() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = repo.join("cv/fixtures/cv.release.json");
    let out = tempfile::tempdir().unwrap();
    let go = || {
        let o = Command::new(bin)
            .current_dir(&repo)
            .args(["cv", "release", "--data"])
            .arg(&data)
            .arg("--out")
            .arg(out.path())
            .output()
            .unwrap();
        let log = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(o.status.success(), "{log}");
        assert!(!log.to_lowercase().contains("phone"), "phone in log");
        log
    };
    assert!(go().starts_with("built v1 "));
    let pdf = std::fs::read(out.path().join("v1/cv.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(go().starts_with("unchanged v1 "));
    assert_eq!(pdf, std::fs::read(out.path().join("v1/cv.pdf")).unwrap());
    let public = std::fs::read_to_string(out.path().join("v1/public.json")).unwrap();
    assert!(!public.contains("\"phone\""));
    assert!(public.contains("Alex Example"));
}

/// No CV may render a phone number: build and release both refuse a record with a phone field
/// (fictional data; refused before typst runs, so no typst needed).
#[test]
fn cv_build_and_release_refuse_a_phone_field() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = tempfile::tempdir().unwrap();
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.join("cv/fixtures/cv.release.json")).unwrap()).unwrap();
    assert!(v["person"].get("phone").is_none(), "fixtures carry no phone field");
    v["person"]["phone"] = serde_json::json!("+1 555 0100");
    let data = tmp.path().join("cv.json");
    std::fs::write(&data, serde_json::to_vec(&v).unwrap()).unwrap();
    for args in [
        vec![
            "cv".into(),
            "build".into(),
            "--data".into(),
            data.clone().into_os_string(),
            "--output".into(),
            tmp.path().join("cv.pdf").into_os_string(),
        ],
        vec![
            "cv".into(),
            "release".into(),
            "--data".into(),
            data.clone().into_os_string(),
            "--out".into(),
            tmp.path().join("out").into_os_string(),
        ],
    ] {
        let o = Command::new(bin).current_dir(&repo).args(&args).output().unwrap();
        let log = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(!o.status.success() && log.contains("phone field"), "{args:?}: {log}");
        assert!(!log.contains("555 0100"), "value never printed");
    }
    assert!(!tmp.path().join("cv.pdf").exists() && !tmp.path().join("out").exists());
}

/// KSP-136/139: `cv stale-report` lists copies; `--strict` fails while any data copy differs from
/// the source of truth or any CV PDF maps to no release (fictional data).
#[test]
fn cv_stale_report_lists_copies_and_strict_fails_on_drift() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    let src = r.join("sot/cv.json");
    std::fs::create_dir_all(r.join("sot")).unwrap();
    std::fs::create_dir_all(r.join("copies/a")).unwrap();
    std::fs::write(&src, br#"{"schema":1,"person":{"name":"Alex Example"}}"#).unwrap();
    std::fs::copy(&src, r.join("copies/a/cvdata.json")).unwrap();
    let digits = r.join("digits");
    std::fs::write(&digits, "15550100").unwrap();
    let go = |strict: bool| {
        let mut c = Command::new(bin);
        c.args(["cv", "stale-report", "--source"]).arg(&src).arg("--out").arg(r.join("out"));
        c.arg("--root").arg(r.join("copies")).arg("--digits-file").arg(&digits);
        if strict {
            c.arg("--strict");
        }
        let o = c.output().unwrap();
        (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };
    let (ok, out, e) = go(true);
    assert!(ok, "{out}{e}");
    assert!(out.contains("copies/a/cvdata.json\t") && out.contains("\tsource\tno\tno"), "{out}");
    std::fs::write(r.join("copies/a/cvdata.toon"), "contact:\n  phone: +1 555 0100\n").unwrap();
    let (ok, out, e) = go(true);
    assert!(!ok && e.contains("1 copy"), "{out}{e}");
    assert!(out.contains("cvdata.toon\t") && out.contains("\tdiffers\tyes\tyes"), "{out}");
    assert!(!e.contains("555"), "never print the value");
    assert!(go(false).0, "without --strict the report is informational");
}

/// Fit loop: an overlong fictional CV fails a plain build, then fits with `--fit`; a far-too-long
/// one still fails after 8 passes and writes no PDF.
#[test]
#[ignore = "needs typst; run by the cv CI job"]
fn cv_build_fit_drops_bullets_until_two_pages() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = tempfile::tempdir().unwrap();
    let build = |fixture: &str, pdf: &str, fit: bool| {
        let mut c = Command::new(bin);
        c.current_dir(&repo).args(["cv", "build", "--data"]).arg(repo.join("cv/fixtures").join(fixture));
        c.arg("--output").arg(out.path().join(pdf));
        if fit {
            c.arg("--fit");
        }
        let o = c.output().unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let (ok, log) = build("cv.fit-overlong.json", "plain/cv.pdf", false);
    assert!(!ok, "plain build should fail on page count: {log}");
    assert!(!out.path().join("plain/cv.pdf").exists());
    let (ok, log) = build("cv.fit-overlong.json", "fit/cv.pdf", true);
    assert!(ok, "{log}");
    assert!(log.contains("fit: dropped"), "{log}");
    assert!(std::fs::read(out.path().join("fit/cv.pdf")).unwrap().starts_with(b"%PDF"));
    let (ok, log) = build("cv.break-overlong.json", "over/cv.pdf", true);
    assert!(!ok, "{log}");
    assert!(log.contains("8 passes"), "{log}");
    assert!(!out.path().join("over/cv.pdf").exists());
}

/// K1: project a private fictional record to a public file; stale-report --strict
/// exits 0 when the only copy is that projection (and fails if a private field leaks back).
#[test]
fn cv_project_and_stale_report_accept_a_public_copy() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let t = tempfile::tempdir().unwrap();
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.join("cv/fixtures/cv.synthetic.json")).unwrap()).unwrap();
    v["person"]["private_notes"] = serde_json::json!("hide me");
    v["secret_flag"] = serde_json::json!(true);
    let src = t.path().join("private.json");
    let public = t.path().join("copies/site/cv.json");
    std::fs::create_dir_all(public.parent().unwrap()).unwrap();
    std::fs::write(&src, serde_json::to_vec(&v).unwrap()).unwrap();
    let go = |args: &[&str]| {
        let o = Command::new(bin).current_dir(&repo).args(args).output().unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let (ok, log) = go(&["cv", "project", "--source", src.to_str().unwrap(), "--out", public.to_str().unwrap()]);
    assert!(ok, "{log}");
    let written = std::fs::read_to_string(&public).unwrap();
    assert!(!written.contains("hide me") && !written.contains("secret_flag") && !written.contains("phone"));
    let o = Command::new(bin)
        .current_dir(&repo)
        .env("KANITHANJ_CV_SOURCE", &src)
        .args(["cv", "check-public", "--file", public.to_str().unwrap()])
        .output()
        .unwrap();
    let log = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success(), "{log}");
    assert!(!log.contains("hide me"), "values stay out of check-public output");
    let (ok, log) = go(&[
        "cv",
        "stale-report",
        "--strict",
        "--source",
        src.to_str().unwrap(),
        "--out",
        t.path().join("releases").to_str().unwrap(),
        "--root",
        t.path().join("copies").to_str().unwrap(),
    ]);
    assert!(ok, "{log}");
    assert!(log.contains("\tpublic\t") || log.contains("\tpublic\n") || log.contains("public"), "{log}");
    // a copy that is neither the source nor the public projection must fail --strict
    let drifted = t.path().join("copies/drifted/cvdata.json");
    std::fs::create_dir_all(drifted.parent().unwrap()).unwrap();
    std::fs::write(&drifted, br#"{"schema":1,"person":{"name":"Sam Sample"}}"#).unwrap();
    let (ok, log) = go(&[
        "cv",
        "stale-report",
        "--strict",
        "--source",
        src.to_str().unwrap(),
        "--out",
        t.path().join("releases").to_str().unwrap(),
        "--root",
        t.path().join("copies").to_str().unwrap(),
    ]);
    assert!(!ok, "a drifted copy should fail --strict: {log}");
    assert!(log.contains("differs"), "{log}");
    assert!(!log.contains("hide me"), "values stay out of the report");
}

#[test]
fn cv_check_public_fails_closed_without_known_source() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let t = tempfile::tempdir().unwrap();
    let src = repo.join("cv/fixtures/cv.synthetic.json");
    let public = t.path().join("public.json");
    let o = Command::new(bin)
        .current_dir(&repo)
        .args(["cv", "project", "--source", src.to_str().unwrap(), "--out", public.to_str().unwrap()])
        .output()
        .unwrap();
    let log = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success(), "{log}");

    let assert_hides_known = |log: &str| {
        let lower = log.to_lowercase();
        let digits: String = log.chars().filter(|c| c.is_ascii_digit()).collect();
        for form in [
            "alex@example.com",
            "alex at example dot com",
            "alex at example . com",
            "alex[at]example[dot]com",
            "alex%40example.com",
        ] {
            assert!(!lower.contains(form), "known form {form:?} leaked in output: {log}");
        }
        assert!(!lower.contains("alex@"), "known email leaked in output: {log}");
        // Digit forms of the fixture phone are not in this public copy, but
        // still must not appear if the checker ever printed known contacts.
        for d in ["15550199", "5550199"] {
            assert!(!digits.contains(d), "known digits {d} leaked in output: {log}");
        }
    };

    let run = |env_val: Option<&str>, extra: &[&str]| {
        let mut c = Command::new(bin);
        c.current_dir(&repo);
        match env_val {
            None => {
                c.env_remove("KANITHANJ_CV_SOURCE");
            }
            Some(v) => {
                c.env("KANITHANJ_CV_SOURCE", v);
            }
        }
        c.args(["cv", "check-public", "--file", public.to_str().unwrap()]);
        c.args(extra);
        let o = c.output().unwrap();
        (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };

    let (ok, stdout, stderr) = run(None, &[]);
    let log = format!("{stdout}{stderr}");
    assert!(!ok, "unset KANITHANJ_CV_SOURCE must fail: {log}");
    assert!(stderr.contains("KANITHANJ_CV_SOURCE") && stderr.contains("unset"), "{log}");
    assert_hides_known(&log);

    let (ok, stdout, stderr) = run(Some(""), &[]);
    let log = format!("{stdout}{stderr}");
    assert!(!ok, "blank KANITHANJ_CV_SOURCE must fail: {log}");
    assert!(stderr.contains("KANITHANJ_CV_SOURCE") && stderr.contains("blank"), "{log}");
    assert_hides_known(&log);

    let (ok, stdout, stderr) = run(None, &["--no-known-values"]);
    let log = format!("{stdout}{stderr}");
    assert!(ok, "flag should continue: {log}");
    assert!(stderr.contains("--no-known-values"), "loud warning missing: {log}");
    assert_hides_known(&log);
    assert!(stdout.contains("public ok") || stderr.contains("public ok") || log.contains("public ok"), "{log}");
}
