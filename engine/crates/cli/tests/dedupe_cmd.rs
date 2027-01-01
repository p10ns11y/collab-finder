use std::fs;
use std::path::Path;

fn k(home: &Path, args: &[&str]) -> Result<String, String> {
    let mut a = vec!["kanithanj", "--home", home.to_str().unwrap(), "--now", "2026-10-23T12:00:00+00:00"];
    a.extend_from_slice(args);
    kanithanj_cli::run(&a)
}

fn empty_ledger(dir: &Path) -> String {
    let p = dir.join("ledger.jsonl");
    if !p.exists() {
        fs::write(&p, "").unwrap();
    }
    p.to_str().unwrap().to_string()
}

fn confirmations(dir: &Path) -> String {
    let p = dir.join("confirmations.jsonl");
    fs::write(
        &p,
        r#"{"company":"Acme Synthetic","role":"Full-Stack Engineer","ats":"ashby","received":"2026-11-01","message_id":"msg-synthetic-1"}
"#,
    )
    .unwrap();
    p.to_str().unwrap().to_string()
}

#[test]
fn dedupe_blocks_on_a_confirmation_and_force_records_the_reason() {
    let d = tempfile::tempdir().unwrap();
    let conf = confirmations(d.path());
    let ledger = empty_ledger(d.path());
    let err = k(
        d.path(),
        &[
            "dedupe",
            "--company",
            "Acme Synthetic AB",
            "--role",
            "Senior Full-Stack Engineer",
            "--ledger",
            &ledger,
            "--confirmations",
            &conf,
        ],
    )
    .unwrap_err();
    assert!(
        err.contains(
            "dedupe block: Acme Synthetic AB / Senior Full-Stack Engineer on 2026-11-01 from ats-confirmation ashby"
        ),
        "{err}"
    );
    let forced = k(
        d.path(),
        &[
            "dedupe",
            "--company",
            "Acme Synthetic",
            "--role",
            "Full-Stack Engineer",
            "--ledger",
            &ledger,
            "--confirmations",
            &conf,
            "--force",
            "--reason",
            "the earlier application was a different team",
        ],
    )
    .unwrap();
    assert!(forced.contains("dedupe force recorded: the earlier application was a different team"), "{forced}");
    let recorded = fs::read_to_string(d.path().join("dedupe-force.jsonl")).unwrap();
    assert!(recorded.contains("different team"), "{recorded}");
    assert!(!recorded.contains('@'), "{recorded}");
    let missing = k(
        d.path(),
        &[
            "dedupe",
            "--company",
            "Acme Synthetic",
            "--role",
            "Full-Stack Engineer",
            "--ledger",
            &ledger,
            "--confirmations",
            &conf,
            "--force",
        ],
    )
    .unwrap_err();
    assert!(missing.contains("--force needs a reason"), "{missing}");
}

#[test]
fn today_and_pack_stop_on_a_prior_application() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let posts = h.join("postings.json");
    fs::write(
        &posts,
        r#"[
          {"url":"https://jobs.example.test/acme/1","title":"Full-Stack Engineer","company":"Acme Synthetic","location":"Stockholm","posted":"2026-10-20"},
          {"url":"https://jobs.example.test/tide/2","title":"Platform Engineer","company":"Tidepool","location":"Remote","posted":"2026-10-22","evergreen":true}
        ]"#,
    )
    .unwrap();
    let prof = h.join("profile.json");
    fs::write(&prof, r#"{"max_age_days":21,"daily_cap":3,"max_active_per_firm":1,"reject_window_days":90}"#).unwrap();
    let conf = confirmations(h);
    let ledger = empty_ledger(h);
    let today = k(
        h,
        &[
            "today",
            "--run",
            "run-dedupe",
            "--profile",
            prof.to_str().unwrap(),
            "--postings",
            posts.to_str().unwrap(),
            "--ledger",
            &ledger,
            "--confirmations",
            &conf,
        ],
    )
    .unwrap();
    assert!(
        today.contains("dedupe block: Acme Synthetic / Full-Stack Engineer on 2026-11-01 from ats-confirmation ashby"),
        "{today}"
    );
    assert!(today.contains("dedupe warning: evergreen"), "{today}");
    assert!(!today.lines().any(|l| l.contains("Acme Synthetic —")), "{today}");
    let id = today.lines().find(|l| l.contains("Tidepool —")).unwrap().split_whitespace().next().unwrap().to_string();
    k(h, &["approve", "--run", "run-dedupe", "--id", &id]).unwrap();
    k(h, &["pack", "--run", "run-dedupe", "--ledger", &ledger, "--confirmations", &conf]).unwrap();
    assert!(h.join("packs/run-dedupe/PACK.md").is_file());

    let blocked_home = tempfile::tempdir().unwrap();
    let bh = blocked_home.path();
    fs::copy(&posts, bh.join("postings.json")).unwrap();
    fs::copy(&prof, bh.join("profile.json")).unwrap();
    let conf2 = confirmations(bh);
    let ledger2 = empty_ledger(bh);
    let listed = k(
        bh,
        &[
            "today",
            "--run",
            "run-block",
            "--profile",
            bh.join("profile.json").to_str().unwrap(),
            "--postings",
            bh.join("postings.json").to_str().unwrap(),
            "--ledger",
            &ledger2,
        ],
    )
    .unwrap();
    let acme =
        listed.lines().find(|l| l.contains("Acme Synthetic —")).unwrap().split_whitespace().next().unwrap().to_string();
    k(bh, &["approve", "--run", "run-block", "--id", &acme]).unwrap();
    let err = k(bh, &["pack", "--run", "run-block", "--ledger", &ledger2, "--confirmations", &conf2]).unwrap_err();
    assert!(err.contains("on 2026-11-01 from ats-confirmation ashby"), "{err}");
    assert!(!bh.join("packs/run-block/PACK.md").exists());
    let ok = k(
        bh,
        &[
            "pack",
            "--run",
            "run-block",
            "--ledger",
            &ledger2,
            "--confirmations",
            &conf2,
            "--force",
            "--reason",
            "reposted under a new team",
        ],
    )
    .unwrap();
    assert!(ok.contains("dedupe force recorded: reposted under a new team"), "{ok}");
    assert!(bh.join("packs/run-block/PACK.md").is_file());
    let recorded = fs::read_to_string(bh.join("dedupe-force.jsonl")).unwrap();
    assert!(recorded.contains("reposted under a new team"), "{recorded}");
}

fn posts(dir: &Path, body: &str) -> (String, String) {
    let posts = dir.join("postings.json");
    let prof = dir.join("profile.json");
    fs::write(&posts, body).unwrap();
    fs::write(&prof, r#"{"max_age_days":21,"daily_cap":1,"max_active_per_firm":1,"reject_window_days":90}"#).unwrap();
    (posts.to_str().unwrap().to_string(), prof.to_str().unwrap().to_string())
}

#[test]
fn unset_ledger_fails_closed_unless_skip_dedupe_records_a_reason() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let err = k(h, &["dedupe", "--company", "Acme Synthetic", "--role", "Backend Engineer"]).unwrap_err();
    assert!(err.contains("KANITHANJ_LEDGER") && err.contains("--skip-dedupe"), "{err}");
    let (posts, prof) = posts(
        h,
        r#"[{"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme Synthetic","location":"Stockholm","posted":"2026-10-20"}]"#,
    );
    let err = k(h, &["today", "--run", "run-unset", "--profile", &prof, "--postings", &posts]).unwrap_err();
    assert!(err.contains("KANITHANJ_LEDGER"), "{err}");
    let skipped = k(
        h,
        &[
            "today",
            "--run",
            "run-skip",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--skip-dedupe",
            "--reason",
            "fixture has no ledger",
        ],
    )
    .unwrap();
    assert!(skipped.contains("dedupe skipped: fixture has no ledger"), "{skipped}");
    assert!(skipped.contains("Acme Synthetic —"), "{skipped}");
    let recorded = fs::read_to_string(h.join("dedupe-force.jsonl")).unwrap();
    assert!(recorded.contains("fixture has no ledger") && recorded.contains("skip_dedupe"), "{recorded}");
    assert!(!recorded.contains('@'), "{recorded}");
    let refused = k(
        h,
        &[
            "dedupe",
            "--company",
            "Acme Synthetic",
            "--role",
            "Backend Engineer",
            "--skip-dedupe",
            "--reason",
            "ping a@example.test",
        ],
    )
    .unwrap_err();
    assert!(refused.contains("must not contain @"), "{refused}");
    let still = fs::read_to_string(h.join("dedupe-force.jsonl")).unwrap();
    assert!(!still.contains('@'), "{still}");
    let missing_reason =
        k(h, &["dedupe", "--company", "Acme Synthetic", "--role", "Engineer", "--skip-dedupe"]).unwrap_err();
    assert!(missing_reason.contains("--skip-dedupe needs a reason"), "{missing_reason}");

    let ledger = empty_ledger(h);
    k(h, &["today", "--run", "run-pack", "--profile", &prof, "--postings", &posts, "--ledger", &ledger]).unwrap();
    let id = {
        let s: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(h.join("store/run-pack/survivors.json")).unwrap()).unwrap();
        s[0]["posting_id"].as_str().unwrap().to_string()
    };
    k(h, &["approve", "--run", "run-pack", "--id", &id]).unwrap();
    let err = k(h, &["pack", "--run", "run-pack"]).unwrap_err();
    assert!(err.contains("KANITHANJ_LEDGER"), "{err}");
}

#[test]
fn an_empty_ledger_file_is_a_clear_ledger() {
    let d = tempfile::tempdir().unwrap();
    let ledger = empty_ledger(d.path());
    let out =
        k(d.path(), &["dedupe", "--company", "Acme Synthetic", "--role", "Backend Engineer", "--ledger", &ledger])
            .unwrap();
    assert!(out.contains("dedupe clear"), "{out}");
}

#[test]
fn today_force_clears_only_the_named_pair() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (posts, prof) = posts(
        h,
        r#"[
          {"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-22"},
          {"url":"https://jobs.example.test/nw/1","title":"Backend Engineer","company":"Northwind","location":"Remote","posted":"2026-10-21"}
        ]"#,
    );
    let ledger = h.join("applied.jsonl");
    fs::write(
        &ledger,
        r#"{"company":"Acme","role":"Backend Engineer","link":"https://jobs.example.test/acme/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/nw/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
"#,
    )
    .unwrap();
    let ledger = ledger.to_str().unwrap();
    let err = k(
        h,
        &[
            "today",
            "--run",
            "run-half",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--ledger",
            ledger,
            "--force-company",
            "Acme",
        ],
    )
    .unwrap_err();
    assert!(err.contains("--force-role"), "{err}");
    let out = k(
        h,
        &[
            "today",
            "--run",
            "run-one",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--ledger",
            ledger,
            "--force-company",
            "Acme, Stockholm",
            "--force-role",
            "Backend Engineer",
            "--reason",
            "different team",
        ],
    )
    .unwrap();
    assert!(out.contains("Acme —"), "{out}");
    assert!(!out.lines().any(|l| l.contains("Northwind —")), "{out}");
    assert!(out.contains("dedupe block: Northwind / Backend Engineer"), "{out}");
    let recorded = fs::read_to_string(h.join("dedupe-force.jsonl")).unwrap();
    assert!(recorded.contains("different team"), "{recorded}");
    assert!(!recorded.contains("Northwind"), "{recorded}");
}

#[test]
fn blocked_rows_land_in_drops_and_an_all_blocked_today_exits_ok() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (posts, prof) = posts(
        h,
        r#"[{"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme Synthetic","location":"Stockholm","posted":"2026-10-20"}]"#,
    );
    let ledger = h.join("applied.jsonl");
    fs::write(
        &ledger,
        r#"{"company":"Acme Synthetic","role":"Backend Engineer","link":"https://jobs.example.test/acme/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
"#,
    )
    .unwrap();
    let out = k(
        h,
        &["today", "--run", "run-all", "--profile", &prof, "--postings", &posts, "--ledger", ledger.to_str().unwrap()],
    )
    .unwrap();
    assert!(out.contains("dedupe block: Acme Synthetic / Backend Engineer"), "{out}");
    assert!(!out.lines().any(|l| l.contains("Acme Synthetic —")), "{out}");
    let drops: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(h.join("store/run-all/drops.json")).unwrap()).unwrap();
    let row = drops.as_array().unwrap().iter().find(|d| d["reason"] == "dedupe").unwrap();
    assert!(row["detail"].as_str().unwrap().contains("status submitted"), "{row}");
    let evs = kanithanj_core::log::read_run(&h.join("runs/run-all.jsonl")).unwrap();
    let failed = evs.iter().find(|e| e["step"] == "pick" && e["status"] == "failed").unwrap();
    assert!(failed["data"]["drops"].to_string().contains("status submitted"), "{failed}");
}

#[test]
fn dedupe_runs_before_the_daily_cap() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (posts, prof) = posts(
        h,
        r#"[
          {"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme Synthetic","location":"Stockholm","posted":"2026-10-22"},
          {"url":"https://jobs.example.test/nw/1","title":"Platform Engineer","company":"Northwind","location":"Remote","posted":"2026-10-20"}
        ]"#,
    );
    let ledger = h.join("applied.jsonl");
    fs::write(
        &ledger,
        r#"{"company":"Acme Synthetic","role":"Backend Engineer","link":"https://jobs.example.test/acme/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
"#,
    )
    .unwrap();
    let out = k(
        h,
        &["today", "--run", "run-cap", "--profile", &prof, "--postings", &posts, "--ledger", ledger.to_str().unwrap()],
    )
    .unwrap();
    assert!(out.contains("Northwind —"), "{out}");
    assert!(!out.lines().any(|l| l.contains("Acme Synthetic —")), "{out}");
    assert!(out.contains("dedupe block: Acme Synthetic / Backend Engineer"), "{out}");
}

#[test]
fn applied_role_newer_does_not_take_the_firm_slot_from_a_different_role() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (posts, prof) = posts(
        h,
        r#"[
          {"url":"https://jobs.example.test/acme/backend","title":"Backend Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-22"},
          {"url":"https://jobs.example.test/acme/product","title":"Product Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-20"}
        ]"#,
    );
    let ledger = h.join("applied.jsonl");
    fs::write(
        &ledger,
        r#"{"company":"Acme","role":"Backend Engineer","link":"https://jobs.example.test/acme/old","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
"#,
    )
    .unwrap();
    let out = k(
        h,
        &["today", "--run", "run-firm", "--profile", &prof, "--postings", &posts, "--ledger", ledger.to_str().unwrap()],
    )
    .unwrap();
    assert!(out.contains("Product Engineer"), "{out}");
    assert!(!out.lines().any(|l| l.contains("— Backend Engineer")), "{out}");
    let drops: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(h.join("store/run-firm/drops.json")).unwrap()).unwrap();
    let rows = drops.as_array().unwrap();
    assert!(
        rows.iter().any(|row| row["reason"] == "dedupe" && row["detail"].as_str().unwrap().contains("Backend")),
        "{drops}"
    );
    assert!(rows.iter().all(|row| !row["detail"].as_str().unwrap_or("").contains("same-firm guard")), "{drops}");
}

#[test]
fn newer_repost_is_dropped_with_the_dedupe_reason_not_the_firm_guard() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (posts, prof) = posts(
        h,
        r#"[{"url":"https://jobs.example.test/acme/repost","title":"Backend Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-22"}]"#,
    );
    let ledger = h.join("applied.jsonl");
    fs::write(
        &ledger,
        r#"{"company":"Acme","role":"Backend Engineer","link":"https://jobs.example.test/acme/old","status":"submitted","submit_time":"2026-09-01T00:00:00Z"}
"#,
    )
    .unwrap();
    let hist = h.join("history.json");
    fs::write(&hist, r#"[{"firm":"Acme","title":"Data Engineer","outcome":"applied","at":"2026-10-01T00:00:00Z"}]"#)
        .unwrap();
    let out = k(
        h,
        &[
            "today",
            "--run",
            "run-repost",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--history",
            hist.to_str().unwrap(),
            "--ledger",
            ledger.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(!out.lines().any(|l| l.contains("— Backend Engineer")), "{out}");
    let drops: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(h.join("store/run-repost/drops.json")).unwrap()).unwrap();
    let row =
        drops.as_array().unwrap().iter().find(|d| d["detail"].as_str().unwrap_or("").contains("Backend")).unwrap();
    assert_eq!(row["reason"], "dedupe", "{row}");
    assert!(!row["detail"].as_str().unwrap().contains("same-firm guard"), "{row}");
}

#[test]
fn a_missing_ledger_file_and_a_broken_line_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let missing = h.join("missing-ledger.jsonl");
    let err =
        k(h, &["dedupe", "--company", "Acme", "--role", "Backend Engineer", "--ledger", missing.to_str().unwrap()])
            .unwrap_err();
    assert!(err.contains("missing-ledger.jsonl"), "{err}");
    let broken = h.join("broken.jsonl");
    fs::write(&broken, "{not json\n").unwrap();
    let err =
        k(h, &["dedupe", "--company", "Acme", "--role", "Backend Engineer", "--ledger", broken.to_str().unwrap()])
            .unwrap_err();
    assert!(err.contains("ledger line"), "{err}");
    let (posts, prof) = posts(
        h,
        r#"[{"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-20"}]"#,
    );
    let err = k(
        h,
        &[
            "today",
            "--run",
            "run-missing",
            "--profile",
            &prof,
            "--postings",
            &posts,
            "--ledger",
            missing.to_str().unwrap(),
        ],
    )
    .unwrap_err();
    assert!(err.contains("missing-ledger.jsonl"), "{err}");
}

#[test]
fn today_skip_dedupe_records_each_company_and_role() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path();
    let (postings, prof) = posts(
        h,
        r#"[
          {"url":"https://jobs.example.test/acme/1","title":"Backend Engineer","company":"Acme","location":"Stockholm","posted":"2026-10-22"},
          {"url":"https://jobs.example.test/nw/1","title":"Platform Engineer","company":"Northwind","location":"Remote","posted":"2026-10-21"}
        ]"#,
    );
    k(
        h,
        &[
            "today",
            "--run",
            "run-skip-rows",
            "--profile",
            &prof,
            "--postings",
            &postings,
            "--skip-dedupe",
            "--reason",
            "fixture has no ledger",
        ],
    )
    .unwrap();
    let recorded = fs::read_to_string(h.join("dedupe-force.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> =
        recorded.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(
        lines.iter().any(|l| l["company"] == "Acme" && l["role"] == "Backend Engineer" && l["skip_dedupe"] == true),
        "{recorded}"
    );
    assert!(lines.iter().any(|l| l["company"] == "Northwind" && l["role"] == "Platform Engineer"), "{recorded}");

    let empty = tempfile::tempdir().unwrap();
    let (none, empty_prof) = posts(empty.path(), "[]");
    k(
        empty.path(),
        &[
            "today",
            "--run",
            "run-skip-all",
            "--profile",
            &empty_prof,
            "--postings",
            &none,
            "--skip-dedupe",
            "--reason",
            "no rows today",
        ],
    )
    .unwrap();
    let recorded = fs::read_to_string(empty.path().join("dedupe-force.jsonl")).unwrap();
    let line: serde_json::Value = serde_json::from_str(recorded.lines().next().unwrap()).unwrap();
    assert_eq!(line["company"], "all");
    assert_eq!(line["role"], "all");
}
