//! CCM command layer: grammar, one op call per command, undo/redo through action_log (synthetic data only).
use kanithanj_app::api::call;
use kanithanj_app::ccm::{parse_ex, parse_one, tokens, Ctx, Item, Step, View};
use kanithanj_app::{bundled, store::Store, CHARTS};
use serde_json::{json, Value};
use std::path::Path;

fn fx() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures")
}
fn store(dir: &Path) -> Store {
    let charts = CHARTS.iter().map(|(id, _)| bundled(id)).collect::<Result<Vec<_>, _>>().unwrap();
    let mut s = Store::open(&dir.join("k.db"), "laptop-1", charts).unwrap();
    s.import_linkedin(&fx().join("profile/linkedin")).unwrap();
    s.import_github(&fx().join("profile/github-repos.json")).unwrap();
    s
}
fn item(kind: &'static str, id: &str) -> Item {
    Item { kind, id: id.into(), label: id.into(), status: None, url: Some("https://x.test/1".into()), row: Value::Null }
}
fn one(keys: &str, v: &View, f: Option<&Item>) -> (Step, usize) {
    parse_one(&tokens(keys), &Ctx { view: v, focused: f, len: 3 })
}
fn op(keys: &str, v: &View, f: Option<&Item>) -> (String, Value) {
    match one(keys, v, f).0 {
        Step::Call { op, args, .. } => (op.into(), args),
        s => panic!("{keys}: {s:?}"),
    }
}

#[test]
fn tokens_split_named_keys() {
    assert_eq!(tokens("5j<Enter>g<C-r><lt>x"), ["5", "j", "<Enter>", "g", "<C-r>", "<", "x"]);
    assert_eq!(tokens("a<b"), ["a", "<", "b"], "a lone < is a char");
    assert_eq!(tokens("< x>"), ["<", " ", "x", ">"]);
}

#[test]
fn grammar_maps_each_command_to_one_op() {
    let v = View::default();
    let c = item("claim", "skill:rust:declared");
    let p = item("posting", "3");
    assert_eq!(op("j", &v, None), ("nav".into(), json!({"motion": "down", "count": 1})));
    assert_eq!(op("12j", &v, None), ("nav".into(), json!({"motion": "down", "count": 12})));
    assert_eq!(op("<Up>", &v, None), ("nav".into(), json!({"motion": "up", "count": 1})));
    assert_eq!(op("G", &v, None), ("nav".into(), json!({"motion": "bottom"})));
    assert_eq!(op("4G", &v, None), ("nav".into(), json!({"motion": "line", "line": 4})));
    assert_eq!(op("gg", &v, None), ("nav".into(), json!({"motion": "top"})));
    assert_eq!(op("2gg", &v, None), ("nav".into(), json!({"motion": "line", "line": 2})));
    for (k, s) in [("gt", "today"), ("gq", "queue"), ("gp", "profile")] {
        assert_eq!(op(k, &v, None), ("nav".into(), json!({"screen": s})));
    }
    assert_eq!(op("y", &v, Some(&c)), ("claim_verify".into(), json!({"id": "skill:rust:declared"})));
    assert_eq!(op("n", &v, Some(&c)), ("claim_reject".into(), json!({"id": "skill:rust:declared"})));
    assert_eq!(op("o", &v, Some(&c)), ("claim_reopen".into(), json!({"id": "skill:rust:declared"})));
    assert_eq!(op("o", &v, Some(&p)), ("nav".into(), json!({"url": true})));
    assert_eq!(op("e", &v, Some(&c)), ("nav".into(), json!({"mode": "cmdline", "text": "fix skill:rust:declared "})));
    assert_eq!(op("<Enter>", &v, Some(&p)), ("nav".into(), json!({"open": true})));
    assert_eq!(op("l", &v, Some(&p)).0, "nav");
    assert_eq!(op("w", &v, Some(&p)), ("nav".into(), json!({"why": true})));
    assert_eq!(op("h", &v, None), ("nav".into(), json!({"back": true})));
    let open = View { open: true, why: true, ..View::default() };
    assert_eq!(op("<Esc>", &open, None), ("nav".into(), json!({"open": false})));
    assert_eq!(op("w", &open, Some(&p)), ("nav".into(), json!({"why": false})));
    assert_eq!(op("u", &v, None), ("undo".into(), json!({})));
    assert_eq!(op("<C-r>", &v, None), ("redo".into(), json!({})));
    assert_eq!(op("R", &v, None), ("today".into(), json!({})));
    assert_eq!(op("/", &v, None), ("nav".into(), json!({"mode": "search"})));
    assert_eq!(op(":", &v, None), ("nav".into(), json!({"mode": "cmdline"})));
    assert_eq!(op("?", &v, None), ("nav".into(), json!({"help": true})));
    assert_eq!(one(".", &v, None).0, Step::Repeat);
    assert_eq!(one("5j", &v, None).1, 2, "count + motion use two tokens");
    assert_eq!(one("gq", &v, None).1, 2);
}

#[test]
fn grammar_waits_and_refuses() {
    let v = View::default();
    let c = item("claim", "x");
    let p = item("posting", "3");
    for k in ["", "5", "g", "12"] {
        assert_eq!(one(k, &v, None), (Step::Need, 0), "{k:?} waits for more keys");
    }
    let bad = |k: &str, f: Option<&Item>| match one(k, &v, f).0 {
        Step::Bad { reason, .. } => reason,
        s => panic!("{k}: {s:?}"),
    };
    assert_eq!(bad("3y", Some(&c)), "counts work only on moves");
    assert_eq!(bad("3gt", None), "counts work only on moves");
    assert!(bad("gx", None).contains("unknown g command"));
    assert!(bad("y", Some(&p)).contains("nothing on this card needs your yes"));
    assert!(bad("y", None).contains("no claim"));
    assert!(bad("n", Some(&p)).contains("no claim"));
    assert!(bad("o", None).contains("no item"));
    assert!(bad("<Enter>", None).contains("no item"));
    assert!(bad("w", Some(&c)).contains("no posting"));
    assert!(bad("e", Some(&p)).contains("no claim"));
    assert!(bad("Z", None).contains("not a command"));
    assert_eq!(
        one("0", &v, None).0,
        Step::Bad { keys: "0".into(), reason: "0 is not a command".into() },
        "0 is not a count"
    );
}

#[test]
fn text_modes() {
    let s = View { mode: "search".into(), pending: "ru".into(), ..View::default() };
    let t = |k: &str, v: &View| one(k, v, None).0;
    assert_eq!(t("s", &s), Step::Text("rus".into()));
    assert_eq!(t("<BS>", &s), Step::Text("r".into()));
    assert_eq!(t("<Space>", &s), Step::Text("ru ".into()));
    assert!(
        matches!(t("<Enter>", &s), Step::Call { op: "nav", ref args, .. } if args == &json!({"query": "ru", "mode": "normal"}))
    );
    assert!(
        matches!(t("<Esc>", &s), Step::Call { op: "nav", ref args, .. } if args == &json!({"query": "", "mode": "normal"}))
    );
    assert!(matches!(t("<Tab>", &s), Step::Bad { .. }));
    let c = View { mode: "cmdline".into(), pending: "verify a:b".into(), ..View::default() };
    assert!(
        matches!(t("<Enter>", &c), Step::Call { op: "claim_verify", ref args, .. } if args == &json!({"id": "a:b"}))
    );
    assert!(matches!(t("<Esc>", &c), Step::Call { op: "nav", ref args, .. } if args == &json!({"mode": "normal"})));
    let c2 = View { mode: "cmdline".into(), pending: "nope".into(), ..View::default() };
    assert!(matches!(t("<Enter>", &c2), Step::Bad { ref reason, .. } if reason == ":nope is not a command"));
}

#[test]
fn ex_commands() {
    let v = View::default();
    let c = item("claim", "skill:rust:declared");
    let ctx = Ctx { view: &v, focused: Some(&c), len: 1 };
    let none = Ctx { view: &v, focused: None, len: 0 };
    let ok = |t: &str, x: &Ctx| parse_ex(t, x).unwrap();
    assert_eq!(ok("today 2026-10-23", &none), ("today", json!({"date": "2026-10-23"})));
    assert_eq!(ok("today", &none), ("today", json!({})));
    assert_eq!(ok("refresh", &none), ("today", json!({})));
    assert_eq!(ok("verify", &ctx), ("claim_verify", json!({"id": "skill:rust:declared"})));
    assert_eq!(ok("reject a", &none), ("claim_reject", json!({"id": "a"})));
    assert_eq!(ok("reopen a", &none), ("claim_reopen", json!({"id": "a"})));
    assert_eq!(ok("fix a two words", &none), ("claim_fix", json!({"id": "a", "value": "two words"})));
    assert_eq!(ok("match 4", &none), ("match", json!({"posting_id": 4})));
    assert_eq!(ok("undo", &none).0, "undo");
    assert_eq!(ok("u", &none).0, "undo");
    assert_eq!(ok("redo", &none).0, "redo");
    for x in ["filters", "postings", "profile", "export", "view"] {
        assert_eq!(ok(x, &none), (x, json!({})));
    }
    assert_eq!(ok("goto queue", &none), ("nav", json!({"screen": "queue"})));
    assert_eq!(ok("g profile", &none), ("nav", json!({"screen": "profile"})));
    for (t, err) in [
        ("", "empty command"),
        ("verify", "no claim under the cursor; give an id"),
        ("fix a", "usage: :fix <id> <value>"),
        ("fix", "usage: :fix <id> <value>"),
        ("match x", "usage: :match <posting-id>"),
        ("goto mars", "usage: :goto today|queue|profile"),
        ("submit", ":submit is not a command"),
    ] {
        assert_eq!(parse_ex(t, &none).unwrap_err(), err, "{t}");
    }
}

fn keys(s: &mut Store, k: &str) -> Value {
    call(s, "keys", &json!({"keys": k})).unwrap()
}
fn status(s: &Store, id: &str) -> String {
    let p = s.profile_view().unwrap();
    p["entities"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|e| e["claims"].as_array().unwrap().clone())
        .find(|c| c["id"] == id)
        .unwrap()["status"]
        .as_str()
        .unwrap()
        .into()
}

#[test]
fn keys_run_undo_redo_and_repeat() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let r = keys(&mut s, "gq");
    let first = r["screen"]["focused"]["id"].as_str().unwrap().to_string();
    let r = keys(&mut s, "y");
    assert_eq!(r["applied"][0]["op"], "claim_verify");
    assert_eq!(status(&s, &first), "verified");
    // The queue only lists check claims, so the next one is now under the cursor; `.` repeats y on it.
    let second = r["screen"]["focused"]["id"].as_str().unwrap().to_string();
    keys(&mut s, ".");
    assert_eq!(status(&s, &second), "verified");
    // u, u: both undone (newest first); Ctrl-r redoes the most recently undone.
    keys(&mut s, "uu");
    assert_eq!((status(&s, &first), status(&s, &second)), ("check".into(), "check".into()));
    keys(&mut s, "<C-r>");
    assert_eq!((status(&s, &first), status(&s, &second)), ("verified".into(), "check".into()));
    // A new change clears redo.
    call(&mut s, "claim_verify", &json!({"id": "skill:xstate:declared"})).unwrap();
    assert_eq!(call(&mut s, "redo", &json!({})).unwrap_err(), "nothing to redo");
    // Undo works on changes made through plain op calls too (every interface goes through call).
    call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(status(&s, "skill:xstate:declared"), "check");
    // Final states refuse undo with the reason, and stay final.
    call(&mut s, "claim_reject", &json!({"id": "skill:accessibility:declared"})).unwrap();
    let e = call(&mut s, "undo", &json!({})).unwrap_err();
    assert_eq!(e, "can't undo: skill:accessibility:declared is rejected, which is final");
    assert_eq!(status(&s, "skill:accessibility:declared"), "rejected");
    // Pending keys survive between calls (and restarts: they live in the store).
    let r = keys(&mut s, "2");
    assert_eq!(r["screen"]["view"]["pending"], "2");
    let r = keys(&mut s, "j");
    assert_eq!(
        (r["screen"]["view"]["pending"].as_str(), r["applied"][0]["args"]["count"].as_u64()),
        (Some(""), Some(2))
    );
    let r = keys(&mut s, "3y");
    assert_eq!(r["applied"][0]["error"], "counts work only on moves");
    assert_eq!(r["screen"]["view"]["message"], "counts work only on moves");
}

#[test]
fn today_undo_restores_the_previous_list() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    s.ingest_posting(&kanithanj_app::postings::Incoming {
        url: "https://jobs.ashbyhq.com/x/1",
        source: "ats:ashby",
        company: "Synthwave",
        title: "Senior Frontend Engineer",
        location: "Stockholm",
        description: "What you need:\n- TypeScript",
    })
    .unwrap();
    assert!(s.last_today().unwrap().is_none());
    call(&mut s, "command", &json!({"text": ":today 2026-10-23"})).unwrap();
    let a = s.last_today().unwrap().unwrap();
    assert_eq!(a["rows"].as_array().unwrap().len(), 1);
    call(&mut s, "today", &json!({"date": "2026-10-23", "filters": {"regions": ["US"]}})).unwrap();
    assert_eq!(s.last_today().unwrap().unwrap()["rows"].as_array().unwrap().len(), 0);
    call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(s.last_today().unwrap().unwrap(), a, "previous list shown again");
    call(&mut s, "undo", &json!({})).unwrap();
    assert!(s.last_today().unwrap().unwrap().is_null(), "back to no list");
    call(&mut s, "redo", &json!({})).unwrap();
    assert_eq!(s.last_today().unwrap().unwrap(), a);
    assert_eq!(call(&mut s, "undo", &json!({})).unwrap()["undone"]["op"], "today");
}

#[test]
fn view_navigation() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let r = keys(&mut s, "gpG");
    let n = r["screen"]["count"].as_u64().unwrap() as usize;
    assert_eq!(r["screen"]["view"]["cursor"], n - 1);
    assert_eq!(keys(&mut s, "99j")["screen"]["view"]["cursor"], n - 1, "clamped");
    assert_eq!(keys(&mut s, "3gg")["screen"]["view"]["cursor"], 2);
    assert_eq!(keys(&mut s, "2k")["screen"]["view"]["cursor"], 0);
    let r = keys(&mut s, "<Enter>");
    assert_eq!(r["screen"]["view"]["open"], true);
    assert!(r["screen"]["detail"]["id"].is_string());
    let r = keys(&mut s, "hh");
    assert_eq!(
        (r["screen"]["view"]["open"].as_bool(), r["screen"]["view"]["screen"].as_str()),
        (Some(false), Some("today"))
    );
    let r = keys(&mut s, "gq/rust<Enter>");
    assert_eq!(r["screen"]["count"], 2, "skill and project language");
    assert_eq!(keys(&mut s, "/<Esc>")["screen"]["view"]["query"], "");
    let r = keys(&mut s, "e");
    assert_eq!(r["screen"]["view"]["mode"], "cmdline");
    let id = r["screen"]["focused"]["id"].as_str().unwrap().to_string();
    let r = keys(&mut s, "New value<Enter>");
    assert_eq!(r["applied"][0]["op"], "claim_fix");
    assert_eq!(r["applied"][0]["args"], json!({"id": id, "value": "New value"}));
    assert_eq!(r["screen"]["view"]["mode"], "normal");
    assert!(keys(&mut s, "?")["screen"]["view"]["message"].as_str().unwrap().contains("u undo"));
    assert_eq!(call(&mut s, "nav", &json!({"screen": "mars"})).unwrap_err(), "unknown screen mars");
    assert_eq!(call(&mut s, "nav", &json!({"url": true})).unwrap_err(), "no posting URL under the cursor");
    let parsed = call(&mut s, "parse", &json!({"keys": "5jy:"})).unwrap();
    assert_eq!(parsed[0]["op"], "nav");
    assert_eq!(parsed[1]["op"], "claim_verify");
}

#[test]
fn hostile_keys_never_panic() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    call(&mut s, "nav", &json!({"screen": "queue"})).unwrap();
    for k in [
        "jj99999999999999999999999999j",
        "j",
        "18446744073709551615j",
        "<",
        "<>",
        "<<Enter>",
        "<C-r",
        "å<Esc>ü",
        ":",
        ":<Enter>",
        ":fix<Enter>",
        ":match x<Enter>",
        "/åäö<BS><BS><BS><BS><Enter>",
        "....",
        "g",
        "5g",
        "9999G",
        "<Down><Up><lt>",
        "u<C-r>u<C-r>",
    ] {
        let r = call(&mut s, "keys", &json!({"keys": k}));
        assert!(r.is_ok(), "{k:?}: {r:?}");
    }
    let v = call(&mut s, "view", &json!({})).unwrap();
    assert!(v["view"]["cursor"].as_u64().unwrap() < v["count"].as_u64().unwrap().max(1));
    assert!(call(&mut s, "nav", &json!({"motion": "down", "count": u64::MAX})).is_ok());
}

#[test]
fn redo_and_undo_never_revive_a_claim_finalised_outside_the_log() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let id = "skill:rust:declared";
    call(&mut s, "claim_verify", &json!({"id": id})).unwrap();
    call(&mut s, "undo", &json!({})).unwrap();
    // Rejected through the confirm screen's direct path, which doesn't touch action_log.
    assert_eq!(s.claim_event(id, "REJECT").unwrap().as_deref(), Some("rejected"));
    assert!(call(&mut s, "redo", &json!({})).is_err());
    let st = |s: &Store| {
        s.profile_view().unwrap()["entities"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|e| e["claims"].as_array().unwrap().clone())
            .find(|c| c["id"] == id)
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(st(&s), "rejected");
    assert!(call(&mut s, "undo", &json!({})).is_err() || st(&s) == "rejected");
    assert_eq!(st(&s), "rejected");
}

#[test]
fn y_on_a_today_card_confirms_the_next_found_skill() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    s.ingest_posting(&kanithanj_app::postings::Incoming {
        url: "https://jobs.ashbyhq.com/x/2",
        source: "ats:ashby",
        company: "Synthwave",
        title: "Senior Product Engineer (TS/Vue)",
        location: "Stockholm",
        description: "What you need:\n- TypeScript and Node.js\n- Vue",
    })
    .unwrap();
    call(&mut s, "today", &json!({"date": "2026-10-23"})).unwrap();
    let r = keys(&mut s, "<Enter>");
    let m = &r["screen"]["detail"]["match"];
    assert_eq!(m["missing"], json!(["Node.js", "Vue"]), "found-unconfirmed TypeScript is not missing");
    assert_eq!(m["items"][0]["covers"][0]["state"], "unconfirmed");
    assert_eq!(m["items"][0]["status"], "missing", "Node.js is not found");
    let claim = m["unconfirmed"][0]["claim"].as_str().unwrap().to_string();
    assert_eq!(m["unconfirmed"][0]["skill"], "TypeScript");
    let score0 = r["screen"]["detail"]["score"].as_i64().unwrap();
    // y: your yes to TypeScript, on the card; the card is re-explained at once and the skill now scores
    let r = keys(&mut s, "y");
    assert_eq!(r["applied"][0]["op"], "claim_verify");
    assert_eq!(r["applied"][0]["args"]["id"], claim.as_str());
    assert_eq!(status(&s, &claim), "verified");
    let m = &r["screen"]["detail"]["match"];
    assert_eq!(m["items"][0]["covers"][0]["state"], "confirmed");
    assert_eq!(m["items"][0]["status"], "partial");
    assert!(r["screen"]["detail"]["score"].as_i64().unwrap() > score0, "confirmed skill moves the score");
    // u undoes the yes, and the card shows it waiting again
    let r = keys(&mut s, "u");
    assert_eq!(status(&s, &claim), "check");
    assert_eq!(r["screen"]["detail"]["match"]["items"][0]["covers"][0]["state"], "unconfirmed");
    assert_eq!(r["screen"]["detail"]["score"].as_i64().unwrap(), score0);
    // Nothing left to confirm on a card: y says so and changes nothing
    s.ingest_posting(&kanithanj_app::postings::Incoming {
        url: "https://jobs.ashbyhq.com/x/3",
        source: "ats:ashby",
        company: "Orbitkit",
        title: "Senior Frontend Engineer",
        location: "Stockholm",
        description: "What you need:\n- Kotlin",
    })
    .unwrap();
    call(&mut s, "today", &json!({"date": "2026-10-23"})).unwrap();
    let r = keys(&mut s, "G");
    assert_eq!(r["screen"]["focused"]["row"]["company"], "Orbitkit");
    let r = keys(&mut s, "y");
    assert_eq!(r["applied"][0]["error"], "nothing on this card needs your yes");
}

/// Tap clients read `notice` and `readback.question`: plain words, the fact by its value, and an honest undo flag.
#[test]
fn notice_and_question_are_plain_and_never_promise_an_undo_that_cannot_happen() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let r = keys(&mut s, "gq");
    let (id, value) = {
        let it = &r["screen"]["items"][0];
        (it["id"].as_str().unwrap().to_string(), it["row"]["value"].as_str().unwrap().to_string())
    };
    // verify: undoable, and both the message and the notice say so
    let v = keys(&mut s, "y")["screen"]["view"].clone();
    assert_eq!(v["notice"], json!({"text": format!("Confirmed “{value}”."), "undo": true}));
    assert!(v["message"].as_str().unwrap().ends_with("· u undoes"));
    let v = keys(&mut s, "u")["screen"]["view"].clone();
    assert_eq!(v["notice"], json!({"text": "Undone.", "undo": false}));
    assert!(v["message"].as_str().unwrap().ends_with("· Ctrl-r redoes"));
    assert_eq!(keys(&mut s, "<C-r>")["screen"]["view"]["notice"]["undo"], true);
    keys(&mut s, "u");
    // reject asks first, by value, with no key names and no id
    let v = keys(&mut s, "n")["screen"]["view"].clone();
    let q = v["readback"]["question"].as_str().unwrap();
    assert_eq!(q, format!("Mark “{value}” as not true? This is final. It cannot be undone."));
    assert!(!q.contains(&id) || value.contains(&id));
    assert!(v["notice"].is_null(), "a question is not an outcome");
    assert!(
        v["readback"]["prompt"].as_str().unwrap().starts_with(&format!("Reject {id}?")),
        "key clients keep their prompt"
    );
    // no: nothing changed, and it says so
    let v = keys(&mut s, "n")["screen"]["view"].clone();
    assert_eq!(v["notice"], json!({"text": "Nothing was changed.", "undo": false}));
    assert_eq!(status(&s, &id), "check");
    // yes: final. Neither text offers an undo.
    keys(&mut s, "n");
    let v = keys(&mut s, "y")["screen"]["view"].clone();
    assert_eq!(status(&s, &id), "rejected");
    assert_eq!(v["notice"], json!({"text": format!("Marked “{value}” as not true. This is final."), "undo": false}));
    let m = v["message"].as_str().unwrap();
    assert!(m.ends_with("· final, cannot be undone") && !m.contains("u undoes"), "{m}");
    // an undo that cannot happen says why, with undo false
    let v = keys(&mut s, "u")["screen"]["view"].clone();
    assert_eq!(v["notice"]["undo"], false);
    assert!(v["notice"]["text"].as_str().unwrap().starts_with("can't undo"));
    // fix: the question names the old and the new wording; moving clears the notice
    let r = keys(&mut s, "gq");
    let (id2, old) = {
        let it = &r["screen"]["items"][0];
        (it["id"].as_str().unwrap().to_string(), it["row"]["value"].as_str().unwrap().to_string())
    };
    let v = call(&mut s, "command", &json!({"text": format!(":fix {id2} Better words")})).unwrap()["screen"]["view"]
        .clone();
    assert_eq!(
        v["readback"]["question"],
        format!("Change “{old}” to “Better words”? The old wording is kept as replaced. This is final. It cannot be undone.")
    );
    let v = keys(&mut s, "y")["screen"]["view"].clone();
    assert_eq!(
        v["notice"],
        json!({"text": "Saved “Better words”. The old wording is kept as replaced. This is final.", "undo": false})
    );
    assert!(keys(&mut s, "j")["screen"]["view"]["notice"].is_null());
    // a key that is not a command: the reason, in both
    let v = keys(&mut s, "Z")["screen"]["view"].clone();
    assert_eq!(v["notice"], json!({"text": "Z is not a command", "undo": false}));
}

/// One skill, every copy: `:verify-skill Rust` confirms each waiting copy (a project's language, a declared skill),
/// says so in plain words, and one undo reopens exactly those copies; redo confirms them again.
#[test]
fn verify_skill_confirms_every_copy_and_undoes_as_one() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let copies = s.skill_claims("rust", "check").unwrap();
    assert!(copies.len() >= 2, "the fixture has Rust from more than one source: {copies:?}");
    let r = s.command(":verify-skill Rust").unwrap();
    assert_eq!(r["applied"][0]["op"], "skill_verify");
    assert_eq!(r["screen"]["view"]["notice"]["text"], format!("Confirmed Rust ({} places).", copies.len()));
    assert_eq!(r["screen"]["view"]["notice"]["undo"], true);
    for id in &copies {
        assert_eq!(status(&s, id), "verified", "{id}");
    }
    assert!(s.skill_claims("RUST", "check").unwrap().is_empty(), "case does not split a skill");
    keys(&mut s, "u");
    for id in &copies {
        assert_eq!(status(&s, id), "check", "undo reopens {id}");
    }
    keys(&mut s, "<C-r>");
    for id in &copies {
        assert_eq!(status(&s, id), "verified", "redo confirms {id}");
    }
    // Nothing left waiting: a plain-word error, nothing changed.
    let r = s.command(":verify-skill Rust").unwrap();
    assert_eq!(r["screen"]["view"]["notice"]["text"], "nothing about Rust is waiting for your yes");
    // A name with spaces is one skill; an empty name is not a command.
    let r = s.command(":verify-skill Design systems").unwrap();
    assert_eq!(r["screen"]["view"]["notice"]["text"], "nothing about Design systems is waiting for your yes");
    assert!(s.command(":verify-skill").unwrap()["screen"]["view"]["notice"]["text"].as_str().is_some());
}

/// A role is one fact to answer: `:verify-role <subject>` confirms its waiting company, title and dates together;
/// one undo reopens exactly those.
#[test]
fn verify_role_confirms_the_role_together_and_undoes_as_one() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let subject = "role:bluefjord-ab:senior-software-engineer:2020-07";
    let waiting = s.subject_claims(subject, "check").unwrap();
    assert!(waiting.len() >= 2, "{waiting:?}");
    let r = s.command(&format!(":verify-role {subject}")).unwrap();
    assert_eq!(r["applied"][0]["op"], "role_verify");
    assert_eq!(r["screen"]["view"]["notice"]["text"], format!("Confirmed the role ({} facts).", waiting.len()));
    assert!(s.subject_claims(subject, "check").unwrap().is_empty());
    keys(&mut s, "u");
    assert_eq!(s.subject_claims(subject, "check").unwrap(), waiting, "undo reopens exactly those");
    let r = s.command(":verify-role skill:rust:declared").unwrap();
    assert_eq!(r["screen"]["view"]["notice"]["text"], "skill:rust:declared is not a role");
}

/// One yes for a list: `:verify-all` confirms each listed fact still waiting, skips the rest, and one undo reopens
/// exactly the ones it confirmed.
#[test]
fn verify_all_confirms_a_read_list_as_one_act() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let waiting = s.skill_claims("rust", "check").unwrap();
    let r = s.command(&format!(":verify-all {} {} no:such:claim", waiting[0], waiting[1])).unwrap();
    assert_eq!(r["applied"][0]["op"], "claims_verify");
    assert_eq!(r["applied"][0]["result"]["skipped"], 1);
    assert_eq!(r["screen"]["view"]["notice"]["text"], "Confirmed 2 facts. Your scores count them now.");
    assert!(s.skill_claims("rust", "check").unwrap().is_empty());
    let r = s.command(&format!(":verify-all {}", waiting[0])).unwrap();
    assert_eq!(r["screen"]["view"]["notice"]["text"], "none of those facts is waiting for your yes");
    keys(&mut s, "u");
    assert_eq!(s.skill_claims("rust", "check").unwrap(), waiting, "undo reopens exactly those two");
}

/// Leave the claim row waiting, but move its chart where VERIFY is refused.
fn refuse_verify(s: &mut Store, id: &str) {
    let step = s.send(&format!("claim:{id}"), "REJECT", json!({}), &mut |_| true).unwrap();
    assert!(step.is_some(), "{id}: chart should leave the state that accepts VERIFY");
    assert_eq!(status(s, id), "check", "{id}: the row stays waiting so the batch still asks");
}

/// A later claim that cannot take VERIFY must roll the whole batch back, with no action_log row.
#[test]
fn mid_list_verify_refusal_rolls_the_batch_back() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let copies = s.skill_claims("rust", "check").unwrap();
    assert!(copies.len() >= 2, "{copies:?}");
    let refused = copies.last().unwrap().clone();
    refuse_verify(&mut s, &refused);
    let err = call(&mut s, "skill_verify", &json!({"skill": "Rust"})).unwrap_err();
    assert!(err.contains(&refused), "{err}");
    for id in &copies {
        assert_eq!(status(&s, id), "check", "skill_verify left {id} verified after {refused} refused");
    }
    assert_eq!(call(&mut s, "undo", &json!({})).unwrap_err(), "nothing to undo");

    let subject = "role:bluefjord-ab:senior-software-engineer:2020-07";
    let facts = s.subject_claims(subject, "check").unwrap();
    assert!(facts.len() >= 2, "{facts:?}");
    let refused = facts.last().unwrap().clone();
    refuse_verify(&mut s, &refused);
    let err = call(&mut s, "role_verify", &json!({"subject": subject})).unwrap_err();
    assert!(err.contains(&refused), "{err}");
    for id in &facts {
        assert_eq!(status(&s, id), "check", "role_verify left {id} verified after {refused} refused");
    }
    assert_eq!(call(&mut s, "undo", &json!({})).unwrap_err(), "nothing to undo");

    let waiting = s.skill_claims("typescript", "check").unwrap();
    assert!(!waiting.is_empty(), "{waiting:?}");
    let graphql = s.skill_claims("graphql", "check").unwrap();
    assert!(!graphql.is_empty(), "{graphql:?}");
    let refused = graphql[0].clone();
    refuse_verify(&mut s, &refused);
    let err = call(&mut s, "claims_verify", &json!({"ids": [waiting[0], "no:such:claim", refused]})).unwrap_err();
    assert!(err.contains(&refused), "{err}");
    assert_eq!(status(&s, &waiting[0]), "check", "claims_verify kept the earlier confirm");
    assert_eq!(status(&s, &refused), "check");
    assert_eq!(call(&mut s, "undo", &json!({})).unwrap_err(), "nothing to undo");
}

/// Reopen names only claims that moved. Undo of one successful batch restores exactly those.
#[test]
fn reopen_reports_only_claims_that_moved() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    let rust = s.skill_claims("rust", "check").unwrap();
    assert!(rust.len() >= 2, "{rust:?}");
    let (a, b) = (rust[0].clone(), rust[1].clone());
    let kept = s.skill_claims("typescript", "check").unwrap()[0].clone();
    let still = s.skill_claims("graphql", "check").unwrap()[0].clone();

    call(&mut s, "claim_verify", &json!({"id": &kept})).unwrap();
    let verified = call(&mut s, "claims_verify", &json!({"ids": [&a, "no:such:claim", &b]})).unwrap();
    assert_eq!(verified["ids"], json!([a, b]));
    assert_eq!(verified["skipped"], 1);
    call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(status(&s, &a), "check");
    assert_eq!(status(&s, &b), "check");
    assert_eq!(status(&s, &kept), "verified", "undo restores only the claims that batch changed");
    call(&mut s, "redo", &json!({})).unwrap();
    assert_eq!(status(&s, &a), "verified");
    assert_eq!(status(&s, &b), "verified");
    assert_eq!(status(&s, &kept), "verified");

    let reopened = call(&mut s, "claims_reopen", &json!({"ids": [&a, &still, &b]})).unwrap();
    assert_eq!(reopened["ids"], json!([a, b]), "already-checked claims are not reported as reopened");
    assert_eq!(status(&s, &a), "check");
    assert_eq!(status(&s, &b), "check");
    assert_eq!(status(&s, &still), "check");
    assert_eq!(status(&s, &kept), "verified");
    let err = call(&mut s, "claims_reopen", &json!({"ids": [&still]})).unwrap_err();
    assert_eq!(err, "none of those facts can be reopened");
    call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(status(&s, &a), "verified", "undo re-verifies only the claims the reopen moved");
    assert_eq!(status(&s, &b), "verified");
    assert_eq!(status(&s, &still), "check");
    assert_eq!(status(&s, &kept), "verified");

    let err = call(&mut s, "claims_reopen", &json!({"ids": [&a, "no:such:claim"]})).unwrap_err();
    assert!(err.contains("no:such:claim"), "{err}");
    assert_eq!(status(&s, &a), "verified", "a missing id rolls back the claims that had already reopened");
    let undone = call(&mut s, "undo", &json!({})).unwrap();
    assert_eq!(undone["undone"]["op"], "claims_verify");
}
