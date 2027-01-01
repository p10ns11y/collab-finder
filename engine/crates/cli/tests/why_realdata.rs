//! KSP-51: `why` with rule_ids from rules (no trace needed) and `today` on the real queue via --data-dir.
//! Real-data cases read KANITHANJ_DATA_DIR (outside git) and are #[ignore]d: run with KANITHANJ_DATA_DIR=<dir> cargo test -- --ignored.
use kanithanj_cli::run;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-27T07:00:00+00:00";

fn k(home: &Path, now: &str, args: &[&str]) -> Result<String, String> {
    let mut owned =
        vec!["kanithanj".into(), "--home".into(), home.to_str().unwrap().into(), "--now".into(), now.into()];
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
fn real() -> Option<String> {
    let d = std::env::var("KANITHANJ_DATA_DIR").ok().filter(|d| !d.is_empty());
    // these tests are #[ignore]d; run on purpose without the dir they fail instead of passing empty
    assert!(d.is_some(), "KANITHANJ_DATA_DIR not set");
    d
}
/// Copy of the 17 Oct top-5 fixture with the missed posting renamed to a made-up firm.
fn fx(n: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/why-fictional").join(n);
    p.to_str().unwrap().into()
}

#[test]
fn why_explains_the_17_oct_fifth_miss_by_rule_id_without_a_trace() {
    let d = tempfile::tempdir().unwrap();
    let (p, ps, s) = (fx("profile.json"), fx("postings.json"), fx("scores.json"));
    let base = ["--profile", &p, "--postings", &ps, "--scores", &s];
    let mut a = vec!["why", "--run", "run-w17", "--id", "lz-example"];
    a.extend_from_slice(&base);
    let w = k(d.path(), "2026-10-17T19:47:00+00:00", &a).unwrap();
    assert!(w.contains("[rank.score] unknown") && w.contains("[rank.cutoff] drop"), "{w}");
}

#[test]
#[ignore = "needs KANITHANJ_DATA_DIR"]
fn today_and_why_on_the_real_queue() {
    let Some(dd) = real() else { return };
    let d = tempfile::tempdir().unwrap();
    let t = k(d.path(), NOW, &["today", "--run", "run-r1", "--data-dir", &dd, "--top", "5"]).unwrap();
    let first = t.lines().find(|l| l.starts_with("  ") && !l.contains("hidden")).unwrap();
    let first = first.split_whitespace().next().unwrap().to_string();
    let w = k(d.path(), NOW, &["why", "--run", "run-r1", "--id", &first, "--data-dir", &dd]).unwrap();
    assert!(w.contains("[rules.open] pass") && w.contains("[rank.position] pass"), "{w}");
}

#[test]
#[ignore = "needs KANITHANJ_DATA_DIR"]
fn why_on_real_data_needs_no_run_and_hides_firms_with_an_active_apply() {
    let Some(dd) = real() else { return };
    let rd = |n: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(Path::new(&dd).join(n)).unwrap()).unwrap()
    };
    let (posts, hist) = (rd("postings.json"), rd("history.json"));
    let key = |s: &str| kanithanj_core::rules::firm_key(s);
    for h in hist.as_array().unwrap().iter().filter(|h| h["outcome"] == "applied") {
        let f = key(h["firm"].as_str().unwrap());
        let p = posts.as_array().unwrap().iter().find(|p| key(p["firm"].as_str().unwrap()) == f && p["open"] == true);
        let Some(id) = p.and_then(|p| p["posting_id"].as_str()) else { continue };
        let d = tempfile::tempdir().unwrap();
        let w = k(d.path(), NOW, &["why", "--run", "run-fresh", "--id", id, "--data-dir", &dd]).unwrap();
        assert!(w.contains("[rules.same_firm_guard] drop") || w.contains("[rules.active_apply] drop"), "{w}");
    }
}
