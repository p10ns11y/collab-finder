//! Ported from prototype tests/test_cli.py (3 of 4; validate+extract lands with the S1 trait).
use kanithanj_cli::run;
use kanithanj_core::contract::validate_event;
use kanithanj_core::log::read_run;
use serde_json::Value;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-19T12:00:00+00:00";

fn fix() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/n1")
}

fn k(home: &Path, args: &[&str]) -> Result<String, String> {
    // Other tests supply an empty ledger so they keep exercising the command, not the missing-ledger check.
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

#[test]
fn sample_run_end_to_end_all_events_valid() {
    let d = tempfile::tempdir().unwrap();
    k(d.path(), &["sample-run", "--run", "run-e2e", "--fixtures", fix().to_str().unwrap()]).unwrap();
    let evs = read_run(&d.path().join("runs/run-e2e.jsonl")).unwrap();
    for e in &evs {
        assert_eq!(validate_event(e), Ok(()), "{e}");
    }
    let last = evs.last().unwrap();
    assert_eq!((last["step"].as_str(), last["status"].as_str()), (Some("followup"), Some("done")));
    assert_eq!(last["data"]["due"], "2026-10-26");
    for e in &evs {
        if matches!((e["step"].as_str(), e["status"].as_str()), (Some("pick" | "confirm"), Some("done"))) {
            assert_eq!(e["system"], "human");
        }
    }
    assert!(!evs.iter().any(|e| e["si_used"] == true));
    assert!(d.path().join("packs/run-e2e/PACK.md").exists());
}

#[test]
fn step_by_step_and_illegal() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let run_ = ["--run", "run-s"];
    k(h, &["steer", run_[0], run_[1], "--note", "x"]).unwrap();
    assert!(k(h, &["confirm", "--run", "run-s"]).unwrap_err().contains("illegal_transition"));
    let src = fix().join("sources.json");
    k(h, &["sweep", "--run", "run-s", "--sources", src.to_str().unwrap()]).unwrap();
    let (p, hi) = (fix().join("profile.json"), fix().join("history.json"));
    k(h, &["today", "--run", "run-s", "--profile", p.to_str().unwrap(), "--history", hi.to_str().unwrap()]).unwrap();
    assert!(k(h, &["approve", "--run", "run-s", "--id", "p-nope"]).unwrap_err().contains("not in today"));
    assert!(k(h, &["pack", "--run", "run-s"]).unwrap_err().contains("illegal_transition"));
    let evs = read_run(&h.join("runs/run-s.jsonl")).unwrap();
    let last = evs.last().unwrap();
    assert_eq!((last["status"].as_str(), last["data"]["error"].as_str()), (Some("failed"), Some("illegal_transition")));
    let surv: Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-s/survivors.json")).unwrap()).unwrap();
    let sid = surv[0]["posting_id"].as_str().unwrap();
    k(h, &["approve", "--run", "run-s", "--id", sid]).unwrap();
    k(h, &["pack", "--run", "run-s"]).unwrap();
    k(h, &["confirm", "--run", "run-s"]).unwrap();
    assert!(k(h, &["status", "--run", "run-s"]).unwrap().contains("\"step\":\"followup\""));
}

#[test]
fn bad_run_id() {
    let d = tempfile::tempdir().unwrap();
    assert!(k(d.path(), &["status", "--run", "Bad_ID"]).is_err());
}

#[test]
fn validate_and_extract_commands() {
    let d = tempfile::tempdir().unwrap();
    k(d.path(), &["sample-run", "--run", "run-v", "--fixtures", fix().to_str().unwrap()]).unwrap();
    let log = d.path().join("runs/run-v.jsonl");
    assert!(k(d.path(), &["validate", log.to_str().unwrap()]).unwrap().contains("OK"));
    let post = fix().join("posting.txt");
    let out = k(d.path(), &["extract", post.to_str().unwrap(), "--schema", r#"{"deadline":"date"}"#]).unwrap();
    assert!(out.contains("2026-11-15"));
}

#[test]
fn today_ranks_the_17_oct_fixture_and_labels_scores() {
    let d = tempfile::tempdir().unwrap();
    let f = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/top5-2026-10-17");
    let p = |n: &str| f.join(n).to_str().unwrap().to_string();
    let (prof, posts, scores, ledger) = (p("profile.json"), p("postings.json"), p("scores.json"), p("ledger.jsonl"));
    let a = vec![
        "kanithanj",
        "--home",
        d.path().to_str().unwrap(),
        "--now",
        "2026-10-17T19:47:00+00:00",
        "today",
        "--run",
        "run-top5",
        "--profile",
        &prof,
        "--postings",
        &posts,
        "--scores",
        &scores,
        "--ledger",
        &ledger,
    ];
    let out = run(&a).unwrap();
    assert!(out.contains("resend"), "{out}");
    let evs = read_run(&d.path().join("runs/run-top5.jsonl")).unwrap();
    let last = evs.last().unwrap();
    assert_eq!(last["status"], "needs_user");
    let ids: Vec<&str> =
        last["data"]["ranked"].as_array().unwrap().iter().map(|r| r["posting_id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["resend", "pleo", "elevenlabs", "modal", "legora"]);
    assert_eq!(last["data"]["fields"].as_array().unwrap().len(), 5);
    assert_eq!(last["data"]["ranked"][0]["score_kind"], "rubric_estimate");
    assert_eq!(validate_event(last), Ok(()));
}

#[test]
fn today_accepts_a_plain_board_file_and_approve_emits_real_why() {
    let d = tempfile::tempdir().unwrap();
    let f = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
    let posts = f.join("board/postings.json").to_str().unwrap().to_string();
    let prof = f.join("top5-2026-10-17/profile.json").to_str().unwrap().to_string();
    let h = d.path();
    let out = k(h, &["today", "--run", "run-board", "--profile", &prof, "--postings", &posts]).unwrap();
    assert!(out.contains("Acme Synthetic"), "{out}");
    let evs = read_run(&h.join("runs/run-board.jsonl")).unwrap();
    let find = evs.iter().find(|e| e["step"] == "find" && e["status"] == "done").unwrap();
    assert_eq!(find["data"]["format"], "board");
    let pick = evs.last().unwrap();
    let id = pick["data"]["fields"][0].as_str().unwrap().to_string();
    assert!(id.starts_with("p-"));
    let out = k(h, &["approve", "--run", "run-board", "--id", &id]).unwrap();
    assert!(out.contains("why "), "{out}");
    let evs = read_run(&h.join("runs/run-board.jsonl")).unwrap();
    let why = evs.iter().find(|e| e["step"] == "why").unwrap();
    assert_eq!(validate_event(why), Ok(()));
    assert_ne!(why["data"]["phase"], "stub");
    let reasons = why["data"]["reasons"].as_array().unwrap();
    assert!(reasons.len() >= 5);
    assert!(reasons.iter().any(|r| r["known"] == false && r["value"] == "Unknown"));
    for e in &evs {
        assert_eq!(validate_event(e), Ok(()), "{e}");
    }
}

/// Sample and walkthrough runs must never land in the default tracker home
/// (~/.local/share/kanithanj). They need --home or $KANITHANJ_HOME; normal runs are unchanged.
#[test]
fn sample_runs_refuse_the_default_home() {
    let bin = env!("CARGO_BIN_EXE_kanithanj");
    let fake_home = tempfile::tempdir().unwrap();
    let default = fake_home.path().join(".local/share/kanithanj");
    let go = |args: &[&str], kh: Option<&Path>| {
        let mut c = std::process::Command::new(bin);
        c.env("HOME", fake_home.path()).env_remove("KANITHANJ_HOME").args(["--now", NOW]).args(args);
        if let Some(h) = kh {
            c.env("KANITHANJ_HOME", h);
        }
        let o = c.output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let f = fix();
    let f = f.to_str().unwrap();
    for id in ["run-sample-20261103", "sample-1", "walkthrough-resend", "run-walkthrough-2"] {
        let (ok, err) = go(&["sample-run", "--run", id, "--fixtures", f], None);
        assert!(!ok, "{id} should be refused");
        assert!(err.contains("--home"), "{err}");
        let (ok, err) = go(&["status", "--run", id], None);
        assert!(!ok && err.contains("--home"), "{id}: {err}");
    }
    assert!(!default.join("runs").exists(), "sample run wrote to the default home");

    let other = tempfile::tempdir().unwrap();
    let (ok, err) =
        go(&["--home", other.path().to_str().unwrap(), "sample-run", "--run", "run-sample-a", "--fixtures", f], None);
    assert!(ok, "{err}");
    let (ok, err) = go(&["sample-run", "--run", "run-sample-b", "--fixtures", f], Some(other.path()));
    assert!(ok, "{err}");
    assert!(other.path().join("runs/run-sample-b.jsonl").is_file());

    let (ok, err) = go(&["sample-run", "--run", "run-real-1", "--fixtures", f], None);
    assert!(ok, "normal run on the default home: {err}");
    assert!(default.join("runs/run-real-1.jsonl").is_file());
}
