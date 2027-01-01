//! c09 CLI loop: why, prepare, apply, submitted, followups. One posting goes prepare -> follow-up headless.
use kanithanj_cli::run;
use kanithanj_core::contract::validate_event;
use kanithanj_core::log::read_run;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-17T19:47:00+00:00";

fn fx(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/top5-2026-10-17")
        .join(n)
        .to_str()
        .unwrap()
        .into()
}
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
fn today(h: &Path, run_id: &str) {
    let (p, ps, s) = (fx("profile.json"), fx("postings.json"), fx("scores.json"));
    k(h, &["today", "--run", run_id, "--profile", &p, "--postings", &ps, "--scores", &s]).unwrap();
}

#[test]
fn prepare_to_followup_headless() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-a");
    k(h, &["approve", "--run", "run-a", "--id", "resend"]).unwrap();
    let w = k(h, &["why", "--run", "run-a", "--id", "resend"]).unwrap();
    assert!(w.contains("rank 1") && w.contains("82") && w.contains("rubric_estimate"), "{w}");
    k(h, &["prepare", "--run", "run-a"]).unwrap();
    let a = k(h, &["apply", "--run", "run-a"]).unwrap();
    assert!(a.contains("https://jobs.ashbyhq.com/resend/") && a.contains("never submits"), "{a}");
    k(h, &["submitted", "--run", "run-a", "--followup-days", "5"]).unwrap();
    let f = k(h, &["followups"]).unwrap();
    assert_eq!(f.trim(), "2026-10-22  run-a  resend");
    for e in read_run(&h.join("runs/run-a.jsonl")).unwrap() {
        assert_eq!(validate_event(&e), Ok(()), "{e}");
    }
}

#[test]
fn why_for_dropped_and_unknown_ids() {
    let d = tempfile::tempdir().unwrap();
    today(d.path(), "run-b");
    let w = k(d.path(), &["why", "--run", "run-b", "--id", "enode"]).unwrap();
    assert!(w.contains("hidden by rules") && w.contains("Stale"), "{w}");
    let w = k(d.path(), &["why", "--run", "run-b", "--id", "legora"]).unwrap();
    assert!(w.contains("rank 5") && w.contains("score unknown"), "{w}");
    assert!(k(d.path(), &["why", "--run", "run-b", "--id", "nope"]).unwrap_err().contains("not in this run"));
}

#[test]
fn apply_before_pick_errors_and_followups_empty_without_runs() {
    let d = tempfile::tempdir().unwrap();
    today(d.path(), "run-c");
    assert!(k(d.path(), &["apply", "--run", "run-c"]).unwrap_err().contains("nothing picked"));
    let e = tempfile::tempdir().unwrap();
    assert_eq!(k(e.path(), &["followups"]).unwrap(), "no follow-ups due\n");
}

#[test]
fn followups_sorted_by_due_and_filtered() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    for (r, id, days) in [("run-x", "pleo", "9"), ("run-y", "resend", "3")] {
        today(h, r);
        k(h, &["approve", "--run", r, "--id", id]).unwrap();
        k(h, &["prepare", "--run", r]).unwrap();
        k(h, &["submitted", "--run", r, "--followup-days", days]).unwrap();
    }
    assert_eq!(k(h, &["followups"]).unwrap(), "2026-10-20  run-y  resend\n2026-10-26  run-x  pleo\n");
    assert_eq!(k(h, &["followups", "--due-by", "2026-10-21"]).unwrap(), "2026-10-20  run-y  resend\n");
}

#[test]
fn ingest_then_today_on_the_public_pull() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let sel = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection");
    let (pull, rank) = (sel.join("pull.json"), sel.join("source_rank.csv"));
    let out = run(&[
        "kanithanj",
        "--home",
        h.to_str().unwrap(),
        "--now",
        "2026-10-20T00:00:00+00:00",
        "ingest",
        "--run",
        "run-i",
        "--pull",
        pull.to_str().unwrap(),
        "--source-rank",
        rank.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("35 postings, 3 duplicates, failed boards: klarna, mistral"), "{out}");
    let evs = read_run(&h.join("runs/run-i.jsonl")).unwrap();
    assert_eq!(evs.last().unwrap()["data"]["sources"][0]["yield_is_estimate"], true);
    for e in &evs {
        assert_eq!(validate_event(e), Ok(()), "{e}");
    }
    let prof = fx("profile.json");
    let ledger = h.join("ledger.jsonl");
    std::fs::write(&ledger, "").unwrap();
    let t = run(&[
        "kanithanj",
        "--home",
        h.to_str().unwrap(),
        "--now",
        "2026-10-20T00:00:00+00:00",
        "today",
        "--run",
        "run-i",
        "--profile",
        &prof,
        "--ledger",
        ledger.to_str().unwrap(),
    ])
    .unwrap();
    assert!(t.contains("hidden by rules"), "{t}");
}

#[test]
fn ingest_select_and_eval_on_public_fixtures() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().to_str().unwrap();
    let sel = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection");
    let s = |n: &str| sel.join(n).to_str().unwrap().to_string();
    let now = "2026-10-20T00:00:00+00:00";
    let (pull, rank, private) = (s("pull.json"), s("source_rank.csv"), s("private.synthetic.json"));
    let cfg = sel.to_str().unwrap();
    run(&["kanithanj", "--home", h, "--now", now, "ingest", "--run", "run-s", "--pull", &pull, "--source-rank", &rank])
        .unwrap();
    let out = run(&[
        "kanithanj",
        "--home",
        h,
        "--now",
        now,
        "select",
        "--run",
        "run-s",
        "--config",
        cfg,
        "--private",
        &private,
    ])
    .unwrap();
    assert!(out.contains("35 scored"), "{out}");
    assert!(
        out.ends_with("us_origin: 2 of 3 passing are US-HQ; HQ sourced (non-estimate) 3 of 3; joint flow+spacex bonus on 0; ordering violations 0\n"),
        "{out}"
    );
    let evs = read_run(&d.path().join("runs/run-s.jsonl")).unwrap();
    let last = evs.last().unwrap();
    assert_eq!(validate_event(last), Ok(()));
    assert_eq!(last["status"], "needs_user", "{last}");
    let traces: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(d.path().join("store/run-s/traces.json")).unwrap()).unwrap();
    assert_eq!(traces.as_array().unwrap().len(), 35);
    assert_eq!(traces[0]["factors"].as_array().unwrap().len(), 7);
    let oc = d.path().join("outcomes.json");
    std::fs::write(
        &oc,
        r#"[{"company":"acme","role":"Product Engineer","location":"Stockholm","outcome":"rejected"}]"#,
    )
    .unwrap();
    let e = run(&[
        "kanithanj",
        "--now",
        now,
        "select-eval",
        "--config",
        cfg,
        "--private",
        &private,
        "--outcomes",
        oc.to_str().unwrap(),
    ])
    .unwrap();
    let e: serde_json::Value = serde_json::from_str(&e).unwrap();
    assert_eq!(e["rejected"], 1);
    assert_eq!(e["success_rate_measurable"], false);

    // why reads the select trace: rank, every check, every factor with its label.
    let id = traces[0]["posting_id"].as_str().unwrap().to_string();
    let w = run(&["kanithanj", "--home", h, "why", "--run", "run-s", "--id", &id]).unwrap();
    assert!(w.starts_with(&format!("{id}: ")), "{w}");
    assert!(w.contains("rank 1 of 35 (det:select@1)"), "{w}");
    assert_eq!(w.matches("  check ").count(), 5, "{w}");
    assert_eq!(w.matches("  factor ").count(), 7, "{w}");
    assert!(w.contains("factor role_fit") && w.contains("(weight "), "{w}");
    assert!(w.contains("  check open pass: ") && !w.contains(" FAIL: "), "{w}");
    assert!(w.contains(") met [") && w.contains(", estimate]"), "{w}");
    assert!(
        w.contains("factor freshness") && w.lines().any(|l| l.contains("factor freshness") && !l.contains("estimate")),
        "{w}"
    );
    let last_id = traces[34]["posting_id"].as_str().unwrap().to_string();
    let w = run(&["kanithanj", "--home", h, "why", "--run", "run-s", "--id", &last_id]).unwrap();
    assert!(w.contains("rank 35 of 35") && w.contains(" FAIL: ") && w.contains(") not met ["), "{w}");

    // metrics: every line has n; small samples flagged; --json carries the same.
    let tr = d.path().join("store/run-s/traces.json");
    let mx = run(&[
        "kanithanj",
        "--now",
        now,
        "metrics",
        "--config",
        cfg,
        "--private",
        &private,
        "--outcomes",
        oc.to_str().unwrap(),
        "--traces",
        tr.to_str().unwrap(),
    ])
    .unwrap();
    assert!(mx.lines().all(|l| l.contains(" n=")), "{mx}");
    assert!(
        mx.lines().any(|l| l.starts_with("attention_rate ")
            && l.contains("1.000")
            && l.contains("n=1  insufficient data (n < 10)")),
        "{mx}"
    );
    assert!(mx.lines().any(|l| l.starts_with("label_coverage ") && !l.contains("insufficient")), "{mx}");
    assert!(mx.lines().any(|l| l.starts_with("time_to_response_days") && l.contains("n/a")), "{mx}");
    let mj = run(&[
        "kanithanj",
        "--now",
        now,
        "metrics",
        "--config",
        cfg,
        "--private",
        &private,
        "--outcomes",
        oc.to_str().unwrap(),
        "--json",
    ])
    .unwrap();
    let mj: serde_json::Value = serde_json::from_str(&mj).unwrap();
    assert_eq!(mj["min_n"], 10);

    // outcomes-migrate: v1 -> v2, unknowns explicit, idempotent.
    let v2 = d.path().join("v2.json");
    let m =
        run(&["kanithanj", "outcomes-migrate", "--in", oc.to_str().unwrap(), "--out", v2.to_str().unwrap()]).unwrap();
    assert_eq!(m, "1 rows -> kanithanj.outcome/2; unknown: location 0, stage 1, posting_text 1\n");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&v2).unwrap()).unwrap();
    assert_eq!(v[0]["location"]["value"], "Stockholm");
    assert_eq!(v[0]["stage"]["source"], "unknown");
    let v3 = d.path().join("v3.json");
    run(&["kanithanj", "outcomes-migrate", "--in", v2.to_str().unwrap(), "--out", v3.to_str().unwrap()]).unwrap();
    assert_eq!(std::fs::read_to_string(&v2).unwrap(), std::fs::read_to_string(&v3).unwrap());
}

#[test]
fn select_with_general_prints_three_scores_with_coverage_and_score_cmd_returns_json() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().to_str().unwrap();
    let sel = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures/selection");
    let s = |n: &str| sel.join(n).to_str().unwrap().to_string();
    let now = "2026-10-20T00:00:00+00:00";
    let (pull, rank, private, gen) =
        (s("pull.json"), s("source_rank.csv"), s("private.synthetic.json"), s("general.synthetic.json"));
    let cfg = sel.to_str().unwrap();
    run(&["kanithanj", "--home", h, "--now", now, "ingest", "--run", "run-g", "--pull", &pull, "--source-rank", &rank])
        .unwrap();
    let out = run(&[
        "kanithanj",
        "--home",
        h,
        "--now",
        now,
        "select",
        "--run",
        "run-g",
        "--config",
        cfg,
        "--private",
        &private,
        "--general",
        &gen,
    ])
    .unwrap();
    assert!(out.contains("preference ") && out.contains(" general ") && out.contains(" combined "), "{out}");
    assert!(out.contains("% cov") || out.contains("(cov "), "{out}");
    let evs = read_run(&d.path().join("runs/run-g.jsonl")).unwrap();
    let ranked = &evs.last().unwrap()["data"]["ranked"];
    for r in ranked.as_array().unwrap() {
        for k in ["preference", "general", "combined"] {
            assert!(r[k].get("coverage").is_some() && r[k].get("factors_used").is_some(), "{k}: {r}");
        }
        assert!(r["thin"].is_boolean(), "{r}");
        assert!(["pass", "fail", "pending"].contains(&r["work_rights"].as_str().unwrap()), "{r}");
    }
    let store = d.path().join("store/run-g/postings.json");
    let j = run(&[
        "kanithanj",
        "--home",
        h,
        "--now",
        now,
        "score",
        "--config",
        cfg,
        "--private",
        &private,
        "--postings",
        store.to_str().unwrap(),
        "--general",
        &gen,
    ])
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert!(v[0]["combined"]["coverage"].is_number(), "{}", v[0]);
}

fn pack_text(h: &Path, run_id: &str) -> String {
    std::fs::read_to_string(h.join("packs").join(run_id).join("PACK.md")).unwrap()
}

#[test]
fn prepare_pack_marks_cv_fit_and_form_unknown_when_absent() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-p1");
    k(h, &["approve", "--run", "run-p1", "--id", "legora"]).unwrap();
    k(h, &["prepare", "--run", "run-p1"]).unwrap();
    let t = pack_text(h, "run-p1");
    assert!(t.contains("## CV\n\n- Unknown: no released CV under cv/releases"), "{t}");
    assert!(t.contains("## Fit score\n\n- Unknown"), "{t}");
    assert!(t.contains("## Form fields to fill\n\n- Unknown: no form capture at forms/legora.json"), "{t}");
}

#[test]
fn prepare_pack_computes_text_fit_from_profile_when_ranked_score_absent() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-tf");
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/text-fit");
    std::fs::copy(fx.join("profile.public.jsonl"), h.join("profile.public.jsonl")).unwrap();
    let approved = k(h, &["approve", "--run", "run-tf", "--id", "legora"]).unwrap();
    assert!(
        approved.contains("fit score (text_fit)")
            && approved.contains("scores.generated.json")
            && approved.contains("50"),
        "{approved}"
    );
    k(h, &["prepare", "--run", "run-tf"]).unwrap();
    let t = pack_text(h, "run-tf");
    // Title-only fullstack family, scaled 0.7, plus inferred domain; seniority omitted without facts.
    assert!(t.contains("## Fit score\n\n- Known: 50 (text_fit), rank "), "{t}");
    assert!(t.contains("- Skills: 35/50"), "{t}");
    assert!(t.contains("- Seniority: omitted"), "{t}");
    assert!(t.contains("- Domain:"), "{t}");
    assert!(t.contains("- Total: 50"), "{t}");
    assert!(t.contains("- Confidence: low"), "{t}");
    assert!(t.contains("- Title-only cap: 50"), "{t}");
    let gen: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-tf/scores.generated.json")).unwrap()).unwrap();
    assert_eq!(gen["scores"]["legora"]["score"], 50.0);
    assert_eq!(gen["scores"]["legora"]["kind"], "text_fit");
    assert!(gen["scores"]["legora"]["components"]["skills"]["score"].is_number());
    let ev = read_run(&h.join("runs/run-tf.jsonl")).unwrap();
    let done = ev.iter().find(|e| e["step"] == "pack" && e["status"] == "done").unwrap();
    assert_eq!(done["data"]["fit"]["known"], true);
    assert_eq!(done["data"]["fit"]["score"], 50.0);
    assert_eq!(done["data"]["fit"]["kind"], "text_fit");
    let w = k(h, &["why", "--run", "run-tf", "--id", "legora"]).unwrap();
    assert!(w.contains("50") && (w.contains("text_fit") || w.contains("scores.generated")), "{w}");
    let ranked: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-tf/ranked.json")).unwrap()).unwrap();
    let row = ranked.as_array().unwrap().iter().find(|r| r["posting_id"] == "legora").unwrap();
    assert!(row["score"].is_null(), "prepare must not write generated scores into ranked.json: {row}");
    assert!(gen["scores"]["legora"]["inputs_digest"].as_str().is_some());
    // ranked score stays null, so pack/why keep reading the generated breakdown
    // (a second `prepare` cannot re-enter pack after confirm/needs_user).
    assert!(t.contains("- Skills: 35/50"), "{t}");
}

#[test]
fn approve_degrades_to_unknown_when_profile_is_unusable() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-bad");
    std::fs::write(h.join("profile.public.jsonl"), r#"{"id":"x","type":"Skill","visibility":"private","label":"X"}"#)
        .unwrap();
    let out = k(h, &["approve", "--run", "run-bad", "--id", "legora"]).expect("approve must not fail hard");
    assert!(out.contains("warning: fit score unknown"), "{out}");
    assert!(out.contains("Unknown"), "{out}");
    assert!(!h.join("store/run-bad/scores.generated.json").exists());
}

#[test]
fn approve_skips_generated_write_when_ranked_score_exists() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-rs");
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/text-fit");
    std::fs::copy(fx.join("profile.public.jsonl"), h.join("profile.public.jsonl")).unwrap();
    let out = k(h, &["approve", "--run", "run-rs", "--id", "resend"]).unwrap();
    assert!(out.contains("82"), "{out}");
    assert!(!h.join("store/run-rs/scores.generated.json").exists());
}

#[test]
fn prepare_pack_text_fit_uses_posting_description_when_present() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-tf2");
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/text-fit");
    std::fs::copy(fx.join("profile.public.jsonl"), h.join("profile.public.jsonl")).unwrap();
    k(h, &["approve", "--run", "run-tf2", "--id", "legora"]).unwrap();
    let path = h.join("store/run-tf2/survivors.json");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for p in v.as_array_mut().unwrap() {
        if p["posting_id"] == "legora" {
            p["description"] = serde_json::json!("Requirements: TypeScript, React and Kubernetes.");
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    k(h, &["prepare", "--run", "run-tf2"]).unwrap();
    let t = pack_text(h, "run-tf2");
    assert!(t.contains("## Fit score\n\n- Known: 67 (text_fit), rank "), "{t}");
    assert!(t.contains("- Skills: 50/50"), "{t}");
    assert!(t.contains("- Penalties:"), "{t}");
    let ev = read_run(&h.join("runs/run-tf2.jsonl")).unwrap();
    let done = ev.iter().find(|e| e["step"] == "pack" && e["status"] == "done").unwrap();
    assert_eq!(done["data"]["fit"]["score"], 67.0);
    assert!(done["data"]["fit"]["basis"].as_str().unwrap().contains("description"), "{done}");
}

#[test]
fn prepare_pack_names_latest_cv_release_fit_score_and_form_fields() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    for (v, sha) in [("v1", "aaa"), ("v2", "bbb"), ("v10", "ccc")] {
        let dir = h.join("cv/releases").join(v);
        std::fs::create_dir_all(&dir).unwrap();
        let m = format!(r#"{{"template":"ledger","files":{{"cv.pdf":"{sha}"}}}}"#);
        std::fs::write(dir.join("manifest.json"), m).unwrap();
        std::fs::write(dir.join("cv.pdf"), b"%PDF").unwrap();
    }
    std::fs::create_dir_all(h.join("forms")).unwrap();
    std::fs::write(
        h.join("forms/resend.json"),
        r#"{"source":"ashby","fetched_at":"2026-11-04T17:00:00+01:00","fields":[
            {"label":"Name","type":"String","required":true},
            {"label":"Resume","type":"File","required":true},
            {"label":"LinkedIn","type":"String","required":false}]}"#,
    )
    .unwrap();
    today(h, "run-p2");
    k(h, &["approve", "--run", "run-p2", "--id", "resend"]).unwrap();
    k(h, &["prepare", "--run", "run-p2"]).unwrap();
    let t = pack_text(h, "run-p2");
    assert!(t.contains("- Release: v10 (cv/releases/v10/cv.pdf)") && t.contains("- sha256: ccc"), "{t}");
    assert!(t.contains("- Known: 82 (rubric_estimate), rank 1 of"), "{t}");
    assert!(t.contains("Read-only, from ashby at 2026-11-04T17:00:00+01:00. Nothing is filled for you."), "{t}");
    assert!(t.contains("- [ ] Name (String, required)") && t.contains("- [ ] LinkedIn (String, optional)"), "{t}");
    let ev = read_run(&h.join("runs/run-p2.jsonl")).unwrap();
    let done = ev.iter().find(|e| e["step"] == "pack" && e["status"] == "done").unwrap();
    assert_eq!(done["data"]["cv"]["version"], "v10");
    assert_eq!(done["data"]["fit"]["known"], true);
    assert_eq!(done["data"]["form_fields"], 3);
}

/// Tiny made-up two-page PDF. Never a real CV.
const TINY_PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type /Catalog /Pages 2 0 R>>endobj\n2 0 obj<</Type /Pages /Kids [3 0 R 4 0 R] /Count 2>>endobj\n3 0 obj<</Type /Page /Parent 2 0 R>>endobj\n4 0 obj<</Type /Page /Parent 2 0 R>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

fn choose_tiny(h: &Path) -> (String, String) {
    let src = h.join("made-up-cv.pdf");
    std::fs::write(&src, TINY_PDF).unwrap();
    let out = k(h, &["cv", "choose", src.to_str().unwrap()]).unwrap();
    (out, kanithanj_cli::cv_release::sha256_hex(TINY_PDF))
}

#[test]
fn cv_choose_pins_copy_sha_pages_and_date_in_home() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (out, sha) = choose_tiny(h);
    assert!(out.contains(&sha) && out.contains("2 pages"), "{out}");
    assert_eq!(std::fs::read(h.join("cv/chosen/cv.pdf")).unwrap(), TINY_PDF);
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.join("cv/chosen/chosen.json")).unwrap()).unwrap();
    assert_eq!(m["sha256"], sha);
    assert_eq!(m["pages"], 2);
    assert_eq!(m["chosen_at"], "2026-10-17");
    assert_eq!(m["source_name"], "made-up-cv.pdf");
}

#[test]
fn cv_choose_refuses_a_non_pdf() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("cv.txt");
    std::fs::write(&src, b"not a pdf").unwrap();
    let e = k(d.path(), &["cv", "choose", src.to_str().unwrap()]).unwrap_err();
    assert!(e.contains("not a PDF"), "{e}");
    assert!(!d.path().join("cv/chosen").exists());
}

#[test]
fn prepare_copies_chosen_cv_into_pack_and_lists_its_sha() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (_, sha) = choose_tiny(h);
    today(h, "run-c1");
    k(h, &["approve", "--run", "run-c1", "--id", "resend"]).unwrap();
    k(h, &["prepare", "--run", "run-c1"]).unwrap();
    let t = pack_text(h, "run-c1");
    assert!(t.contains("## CV\n\n- Chosen: cv.pdf (made-up-cv.pdf, chosen 2026-10-17, 2 pages)"), "{t}");
    assert!(t.contains(&format!("- sha256: {sha}")), "{t}");
    assert_eq!(std::fs::read(h.join("packs/run-c1/cv.pdf")).unwrap(), TINY_PDF);
    let ev = read_run(&h.join("runs/run-c1.jsonl")).unwrap();
    let done = ev.iter().find(|e| e["step"] == "pack" && e["status"] == "done").unwrap();
    assert_eq!(done["data"]["cv"]["chosen"], true);
    assert_eq!(done["data"]["cv"]["sha256"], sha);
    assert!(done["data"]["files"].as_array().unwrap().iter().any(|f| f == "packs/run-c1/cv.pdf"));
}

#[test]
fn prepare_says_unknown_when_chosen_cv_hash_no_longer_matches() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    choose_tiny(h);
    std::fs::write(h.join("cv/chosen/cv.pdf"), b"%PDF-1.4 changed").unwrap();
    today(h, "run-c2");
    k(h, &["approve", "--run", "run-c2", "--id", "resend"]).unwrap();
    k(h, &["prepare", "--run", "run-c2"]).unwrap();
    let t = pack_text(h, "run-c2");
    assert!(t.contains("## CV\n\n- Unknown: chosen CV changed since `kanithanj cv choose`"), "{t}");
    assert!(!h.join("packs/run-c2/cv.pdf").exists());
}

#[test]
fn cv_choose_refuses_a_missing_file() {
    let d = tempfile::tempdir().unwrap();
    let missing = d.path().join("gone.pdf");
    let e = k(d.path(), &["cv", "choose", missing.to_str().unwrap()]).unwrap_err();
    assert!(e.contains("gone.pdf"), "{e}");
    assert!(!d.path().join("cv/chosen").exists());
}

#[test]
fn cv_choose_replaces_a_prior_pin() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (_, sha1) = choose_tiny(h);
    let src2 = h.join("other.pdf");
    // One-page made-up PDF. Never a real CV.
    let pdf2: &[u8] = b"%PDF-1.4\n1 0 obj<</Type /Catalog /Pages 2 0 R>>endobj\n2 0 obj<</Type /Pages /Kids [3 0 R] /Count 1>>endobj\n3 0 obj<</Type /Page /Parent 2 0 R>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
    std::fs::write(&src2, pdf2).unwrap();
    let out = k(h, &["cv", "choose", src2.to_str().unwrap()]).unwrap();
    let sha2 = kanithanj_cli::cv_release::sha256_hex(pdf2);
    assert_ne!(sha1, sha2);
    assert!(out.contains(&sha2) && out.contains("1 pages"), "{out}");
    assert_eq!(std::fs::read(h.join("cv/chosen/cv.pdf")).unwrap(), pdf2);
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.join("cv/chosen/chosen.json")).unwrap()).unwrap();
    assert_eq!(m["sha256"], sha2);
    assert_eq!(m["pages"], 1);
    assert_eq!(m["source_name"], "other.pdf");
}

#[test]
fn why_claims_recomputes_when_digest_differs() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-wc");
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/text-fit");
    std::fs::copy(fx.join("profile.public.jsonl"), h.join("profile.public.jsonl")).unwrap();
    let path = h.join("store/run-wc/survivors.json");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for p in v.as_array_mut().unwrap() {
        if p["posting_id"] == "legora" {
            p["description"] = serde_json::json!("Requirements: TypeScript, React and Node.js.");
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    k(h, &["approve", "--run", "run-wc", "--id", "legora"]).unwrap();
    let gen: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-wc/scores.generated.json")).unwrap()).unwrap();
    let stale = gen["scores"]["legora"]["score"].as_f64().expect("stored score");
    assert!(stale < 100.0, "baseline should miss claimed Node: {gen}");

    let claims = h.join("node-claims.md");
    std::fs::write(
        &claims,
        "| # | Claim | Source |\n| --- | --- | --- |\n| 1 | Shipped Node.js APIs | https://example.test/acme/app |\n",
    )
    .unwrap();
    let why = k(h, &["why", "--run", "run-wc", "--id", "legora", "--claims", claims.to_str().unwrap()]).unwrap();
    assert!(
        !why.contains(&format!("score {stale}")),
        "must not print the stored score as current after --claims changes inputs: stale={stale} {why}"
    );
    assert!(!why.contains("score stale") || why.contains("score "), "{why}");
    assert!(why.contains("text_fit"), "{why}");
    // A later read of the store still has the old number; why must not have treated it as current.
    let still: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(h.join("store/run-wc/scores.generated.json")).unwrap()).unwrap();
    assert_eq!(still["scores"]["legora"]["score"], stale);
}

#[test]
fn why_claims_errors_when_path_is_missing() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    today(h, "run-wc-missing");
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/text-fit");
    std::fs::copy(fx.join("profile.public.jsonl"), h.join("profile.public.jsonl")).unwrap();
    k(h, &["approve", "--run", "run-wc-missing", "--id", "legora"]).unwrap();
    let missing = h.join("nope-claims.md");
    let err =
        k(h, &["why", "--run", "run-wc-missing", "--id", "legora", "--claims", missing.to_str().unwrap()]).unwrap_err();
    assert!(err.contains("--claims"), "{err}");
    assert!(err.contains("not found"), "{err}");
}
