//! Voiced Vim (session 7): grammar, addressing, mic, readback, reference snapshot, ordering against keys, log.
//! Synthetic data only; audio comes from text-to-speech (contract/fixtures/voice/gen.sh), never a real voice.
use kanithanj_app::api::call;
use kanithanj_app::voice::{clauses, said, strip, wake, Said};
use kanithanj_app::{bundled, store::Store, CHARTS};
use serde_json::{json, Value};
use std::path::Path;

fn fx() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures")
}
fn open(dir: &Path) -> Store {
    let charts = CHARTS.iter().map(|(id, _)| bundled(id)).collect::<Result<Vec<_>, _>>().unwrap();
    Store::open(&dir.join("k.db"), "laptop-1", charts).unwrap()
}
fn store(dir: &Path) -> Store {
    let mut s = open(dir);
    s.import_linkedin(&fx().join("profile/linkedin")).unwrap();
    s.import_github(&fx().join("profile/github-repos.json")).unwrap();
    s
}
fn status(s: &mut Store, id: &str) -> String {
    let p = call(s, "profile", &json!({})).unwrap();
    p["entities"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|e| e["claims"].as_array().unwrap())
        .find(|c| c["id"] == id)
        .unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}
fn focus(s: &mut Store) -> String {
    call(s, "view", &json!({})).unwrap()["focused"]["id"].as_str().unwrap_or("").to_string()
}
fn say(s: &mut Store, text: &str) -> Value {
    call(s, "voice", &json!({"text": text, "focused": true})).unwrap()
}

#[test]
fn grammar() {
    let k = |x: &str| Said::Keys(x.into());
    for (w, want) in [
        ("next", k("j")),
        ("down three", k("3j")),
        ("down 3", k("3j")),
        ("previous", k("k")),
        ("go up two", k("2k")),
        ("top", k("gg")),
        ("bottom", k("G")),
        ("open", k("<Enter>")),
        ("open third", k("3G<Enter>")),
        ("back", k("h")),
        ("today", k("gt")),
        ("check list", k("gq")),
        ("profile", k("gp")),
        ("search rust jobs", k("/rust jobs<Enter>")),
        ("what can i say", k("?")),
        ("why", k("w")),
        ("undo", k("u")),
        ("redo", k("<C-r>")),
        ("again", k(".")),
        ("refresh", k("R")),
        ("cancel", k("<Esc>")),
        ("verify that", Said::Verb("verify")),
        ("not true", Said::Verb("reject")),
        ("skip it", Said::Verb("reject")),
        ("reopen", Said::Verb("reopen")),
        ("yes", Said::Answer(true)),
        ("no", Said::Answer(false)),
        ("stop listening", Said::Mute),
    ] {
        assert_eq!(said(w), want, "{w}");
    }
    for w in ["unmute", "start listening", "submit it", "apply", "verify the other thing", "dance"] {
        assert!(matches!(said(w), Said::Refused(_)), "{w}");
    }
    assert_eq!(
        clauses("Today, next. Skip it, too junior, no wait, shortlist it, open pack"),
        ["today", "next", "skip it", "shortlist it", "open pack"]
    );
    assert_eq!(clauses("next and then verify that"), ["next", "verify that"]);
    assert_eq!(clauses("next, next"), ["next"], "same clause twice in one utterance counts once");
    assert_eq!(clauses("down two, scratch that, top"), ["top"]);
    assert_eq!(wake("Kanithanj, next."), (true, "next".into()));
    assert_eq!(wake("next kanithanj"), (false, "next kanithanj".into()));
    assert_eq!(
        strip(&[
            json!({"clause": "a", "rejected": "r"}),
            json!({"clause": "b", "applied": [{"readback": "R?"}]}),
            json!({"clause": "c", "applied": [{}]})
        ]),
        "✗ a: r  ·  ? b: R?  ·  ✓ c"
    );
}

#[test]
fn mic_starts_muted_closed_and_only_keys_unmute() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    assert_eq!(call(&mut s, "voice_start", &json!({})).unwrap_err(), "the mic is closed (muted)");
    assert!(call(&mut s, "voice", &json!({"text": "next", "focused": true})).unwrap_err().contains("closed"));
    assert!(
        call(&mut s, "voice_audio", &json!({"path": "/nope.wav"})).unwrap_err().contains("closed"),
        "muted: not even transcribed"
    );
    assert_eq!(call(&mut s, "voice_log", &json!({})).unwrap(), json!([]), "muted: nothing logged");
    let r = call(&mut s, "keys", &json!({"keys": ":listen<Enter>"})).unwrap();
    eprintln!("{}", r["applied"]);
    assert_eq!(s.voice_state().unwrap()["mic"], "listening");
    let r = say(&mut s, "stop listening, next");
    assert_eq!(r["steps"][1]["rejected"], "the mic closed before this");
    assert_eq!(s.voice_state().unwrap()["mic"], "muted");
    assert_eq!(s.set_mic("listening", "voice").unwrap_err(), "unmuting is key only (:listen)");
    call(&mut s, "command", &json!({"text": ":ptt"})).unwrap();
    assert_eq!(s.voice_state().unwrap()["mic"], "ptt");
}

#[test]
fn starts_muted_after_a_crash() {
    let d = tempfile::tempdir().unwrap();
    {
        let mut s = store(d.path());
        call(&mut s, "mic", &json!({"state": "listening"})).unwrap();
        std::mem::forget(s); // no clean close: a crash
    }
    let mut s = open(d.path());
    assert!(!s.was_clean());
    let v = s.voice_state().unwrap();
    assert_eq!(v["mic"], "muted");
    assert!(v["note"].as_str().unwrap().contains("unclean"));
    call(&mut s, "mic", &json!({"state": "listening"})).unwrap();
    assert_eq!(s.voice_state().unwrap()["mic"], "listening");
    assert!(s.voice_state().unwrap()["note"].is_null());
}

#[test]
fn addressing_needs_focus_or_the_wake_word() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    call(&mut s, "mic", &json!({"state": "listening"})).unwrap();
    call(&mut s, "keys", &json!({"keys": "gq"})).unwrap();
    let r = call(&mut s, "voice", &json!({"text": "next"})).unwrap();
    assert_eq!((r["addressed"].clone(), r["steps"].clone()), (json!(false), json!([])));
    assert_eq!(call(&mut s, "view", &json!({})).unwrap()["view"]["cursor"], 0);
    let r = call(&mut s, "voice", &json!({"text": "Kanithanj, next"})).unwrap();
    assert_eq!(r["addressed"], true);
    assert_eq!(call(&mut s, "view", &json!({})).unwrap()["view"]["cursor"], 1);
    let log = call(&mut s, "voice_log", &json!({})).unwrap();
    assert_eq!(log.as_array().unwrap().len(), 2, "ignored utterances are logged too");
    assert_eq!(log[0]["steps"][0]["command"], "j");
    assert_eq!(log[0]["steps"][0]["applied"][0]["op"], "nav");
    assert_eq!(log[1]["addressed"], false);
}

#[test]
fn reject_reads_back_for_keys_and_voice() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    call(&mut s, "keys", &json!({"keys": "gq"})).unwrap();
    let id = focus(&mut s);
    // keys: n asks; n (or Esc) cancels; n then y rejects
    let r = call(&mut s, "keys", &json!({"keys": "n"})).unwrap();
    assert!(r["screen"]["view"]["readback"]["prompt"].as_str().unwrap().starts_with(&format!("Reject {id}?")));
    assert_eq!(status(&mut s, &id), "check");
    call(&mut s, "keys", &json!({"keys": "n"})).unwrap();
    assert_eq!(status(&mut s, &id), "check");
    assert!(call(&mut s, "view", &json!({})).unwrap()["view"]["readback"].is_null());
    call(&mut s, "keys", &json!({"keys": "n<Esc>"})).unwrap();
    assert_eq!(status(&mut s, &id), "check");
    // any other key cancels and still runs
    call(&mut s, "keys", &json!({"keys": "nj"})).unwrap();
    assert_eq!((status(&mut s, &id), focus(&mut s) != id), ("check".into(), true));
    call(&mut s, "keys", &json!({"keys": "kn"})).unwrap();
    // the readback survives a restart and is not applied by it
    drop(s);
    let mut s = open(d.path());
    assert!(!call(&mut s, "view", &json!({})).unwrap()["view"]["readback"].is_null());
    assert_eq!(status(&mut s, &id), "check");
    call(&mut s, "keys", &json!({"keys": "<Enter>"})).unwrap();
    assert_eq!(status(&mut s, &id), "rejected");
    // y (verify) by key is tier 1: immediate, undoable
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let id2 = focus(&mut s);
    call(&mut s, "keys", &json!({"keys": "y"})).unwrap();
    assert_eq!(status(&mut s, &id2), "verified");
    // voice: verify reads back; "no" cancels; "yes" confirms
    call(&mut s, "mic", &json!({"state": "listening"})).unwrap();
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let id3 = focus(&mut s);
    let r = say(&mut s, "verify that");
    assert_eq!(r["steps"][0]["command"], format!(":verify {id3}"));
    assert_eq!(status(&mut s, &id3), "check");
    say(&mut s, "no");
    assert_eq!(status(&mut s, &id3), "check", "no cancels the readback, it does not reject");
    say(&mut s, "not true");
    say(&mut s, "yes");
    assert_eq!(status(&mut s, &id3), "rejected");
    // direct op calls (MCP, CLI) stay immediate
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let id4 = focus(&mut s);
    call(&mut s, "claim_reject", &json!({"id": id4})).unwrap();
    assert_eq!(status(&mut s, &id4), "rejected");
}

#[test]
fn references_are_fixed_when_speech_starts_and_keys_win() {
    let d = tempfile::tempdir().unwrap();
    let mut s = store(d.path());
    call(&mut s, "mic", &json!({"state": "listening"})).unwrap();
    call(&mut s, "keys", &json!({"keys": "gq"})).unwrap();
    let first = focus(&mut s);
    // speech starts on the first claim; a key moves the cursor meanwhile; "verify that" still means the first
    call(&mut s, "voice_start", &json!({})).unwrap();
    call(&mut s, "keys", &json!({"keys": "j"})).unwrap();
    let r = say(&mut s, "verify that, yes");
    assert_eq!(r["steps"][0]["command"], format!(":verify {first}"));
    assert_eq!(status(&mut s, &first), "verified");
    // a move spoken earlier in the utterance re-targets "it"
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let start = focus(&mut s);
    call(&mut s, "voice_start", &json!({})).unwrap();
    let r = say(&mut s, "next, verify it");
    assert_ne!(r["steps"][1]["command"], format!(":verify {start}"));
    say(&mut s, "cancel");
    // the same verb done by a key press while speaking counts once
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let t = focus(&mut s);
    call(&mut s, "voice_start", &json!({})).unwrap();
    call(&mut s, "keys", &json!({"keys": "y"})).unwrap();
    let r = say(&mut s, "verify that");
    assert!(r["steps"][0]["rejected"].as_str().unwrap().contains("already done by a key press"), "{r}");
    // a target changed by keys meanwhile is rejected with the reason
    call(&mut s, "keys", &json!({"keys": "gg"})).unwrap();
    let t2 = focus(&mut s);
    call(&mut s, "voice_start", &json!({})).unwrap();
    call(&mut s, "claim_verify", &json!({"id": t2})).unwrap();
    let r = say(&mut s, "reject that");
    assert!(r["steps"][0]["rejected"].as_str().unwrap().contains("is verified now"), "{r}");
    assert_eq!(status(&mut s, &t), "verified");
    // non-claims are refused with a reason; submitting is never possible
    call(&mut s, "keys", &json!({"keys": "gt"})).unwrap();
    let r = say(&mut s, "submit it");
    assert!(r["steps"][0]["rejected"].as_str().unwrap_or("").contains("ever submitted"), "{}", r["steps"]);
}

/// Local STT accuracy on the synthetic TTS clips. Runs when whisper.cpp is configured
/// (KANITHANJ_WHISPER_BIN, KANITHANJ_WHISPER_MODEL) and KANITHANJ_VOICE_FIXTURES points at gen.sh output.
#[test]
fn synthetic_audio_through_local_stt() {
    let (Ok(dir), true) = (std::env::var("KANITHANJ_VOICE_FIXTURES"), kanithanj_app::stt::configured()) else {
        eprintln!("skipped: local whisper.cpp or fixtures not configured");
        return;
    };
    let m: Value = serde_json::from_str(&std::fs::read_to_string(fx().join("voice/manifest.json")).unwrap()).unwrap();
    let (mut ok, mut n) = (0, 0);
    for voice in std::fs::read_dir(&dir).unwrap().flatten() {
        let (ok0, n0) = (ok, n);
        for c in m["clips"].as_array().unwrap() {
            let wav = voice.path().join(format!("{}.wav", c["id"].as_str().unwrap()));
            let heard = kanithanj_app::stt::transcribe(&wav, "en").unwrap();
            let (woke, body) = wake(&heard);
            let got: Vec<Said> = clauses(&body).iter().map(|x| said(x)).collect();
            let want: Vec<Said> = c["clauses"].as_array().unwrap().iter().map(|x| said(x.as_str().unwrap())).collect();
            let hit = got == want && woke == c["wake"].as_bool().unwrap_or(false);
            n += 1;
            ok += hit as i32;
            if !hit {
                eprintln!("miss {:?}/{}: heard {heard:?}", voice.file_name(), c["id"]);
            }
        }
        let name = voice.file_name().to_string_lossy().to_string();
        eprintln!("local STT {name}: {}/{} clips parsed to the intended commands", ok - ok0, n - n0);
        // Neural TTS voices stand in for real speech; robotic espeak is reported, not held to the bar.
        if name != "espeak" {
            assert!((ok - ok0) * 100 >= (n - n0) * 90, "{name}: {}/{}", ok - ok0, n - n0);
        }
    }
    eprintln!("local STT total: {ok}/{n}");
    assert!(n > 0);
}
