//! Voiced Vim (session 7, plan-final §9): spoken words become the same command strings the CCM grammar runs.
//! Speech-to-text is local (`stt.rs`, whisper.cpp on the device); audio and transcripts never leave it.
//!
//! Pipeline for one utterance: addressing (mic open; window focused or the wake word) -> split into clauses ->
//! corrections ("no wait", "actually", "scratch that") drop the clause before -> each clause to one CCM command
//! -> references ("that", "it", "this") resolve to the focus when speech started, or to the focus after a move
//! spoken earlier in the same utterance -> checked against the state after any keys pressed meanwhile (stale or
//! already-done targets are rejected with the reason) -> run through `keys_as(.., "voice")`, so tier 2 commands
//! (verify, reject, reopen, fix) wait for a readback. Every heard utterance is logged with its parse, ops and
//! results. While muted the mic is closed: nothing is transcribed, run or logged. Unmuting is key-only.
use crate::store::{e, now, Store};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

pub const WAKE: &str = "kanithanj";
const CORRECTIONS: [&str; 5] = ["no wait", "scratch that", "actually", "wait", "no,"];

fn number(w: &str) -> Option<usize> {
    let words = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let ords =
        ["zeroth", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
    w.parse().ok().or_else(|| words.iter().position(|x| *x == w)).or_else(|| ords.iter().position(|x| *x == w)).or(
        match w {
            "to" | "too" => Some(2),
            "for" => Some(4),
            _ => None,
        },
    )
}

/// Lowercase, keep letters, digits, spaces and clause commas; turn "then" / "and then" / full stops into commas.
pub fn normalize(text: &str) -> String {
    let mut s: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '.' | ';' | '!' | '?' => ',',
            c if c.is_alphanumeric() || c == ',' || c == ' ' || c == '-' || c == ':' || c == '\'' => c,
            _ => ' ',
        })
        .collect();
    for w in [" and then ", " then ", " and "] {
        s = s.replace(w, ", ");
    }
    s.split(',')
        .map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Strip the wake word; true when it was there.
pub fn wake(text: &str) -> (bool, String) {
    let n = normalize(text);
    let t = n.trim_start_matches(", ");
    for w in [WAKE, "kanitanj", "kanitan", "kanithan", "kenithanj", "kenithan", "kanithanch"] {
        if let Some(rest) = t.strip_prefix(w) {
            return (true, rest.trim_start_matches([',', ' ']).to_string());
        }
    }
    (false, t.to_string())
}

/// Split into clauses; a correction word drops the clause before it (plan §9 step 1).
pub fn clauses(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in normalize(text).split(", ").map(str::trim).filter(|c| !c.is_empty()) {
        let mut c = c.to_string();
        let mut corrected = false;
        for w in CORRECTIONS {
            let w = w.trim_end_matches(',');
            if c == w || c.starts_with(&format!("{w} ")) {
                c = c[w.len()..].trim().to_string();
                corrected = true;
            }
        }
        if corrected {
            out.pop();
        }
        if !c.is_empty() {
            out.push(c);
        }
    }
    // STT often hears a pause as a comma: "down, three" / "search, rust" are one command.
    let mut merged: Vec<String> = vec![];
    for c in out {
        let joins = merged.last().is_some_and(|p| {
            (c.split_whitespace().count() == 1
                && number(&c).is_some()
                && matches!(p.as_str(), "down" | "up" | "next" | "previous" | "go up" | "open"))
                || p == "search"
        });
        if joins {
            let p = merged.pop().unwrap();
            merged.push(format!("{p} {c}"));
        } else {
            merged.push(c);
        }
    }
    let mut out = merged;
    // Within one utterance, the same clause twice in a row counts once.
    out.dedup();
    out
}

/// One spoken command.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// CCM keys, run as they are (moves, screens, open, search, undo ...).
    Keys(String),
    /// A verb on the referenced claim: "verify that", "reject", "reopen it".
    Verb(&'static str),
    /// yes / no while a readback waits (otherwise "yes" verifies, "no" rejects).
    Answer(bool),
    /// "stop listening" / "mute".
    Mute,
    Refused(String),
}

pub fn said(clause: &str) -> Said {
    let w: Vec<&str> = clause.split_whitespace().collect();
    let rest = |i: usize| w.get(i..).map(|r| r.join(" ")).unwrap_or_default();
    let count = |i: usize| w.get(i).and_then(|x| number(x));
    let refs = ["", "that", "this", "it", "this one", "that one", "it please"];
    let target_ok = |i: usize| refs.contains(&rest(i).as_str());
    match w.as_slice() {
        [] => Said::Refused("nothing said".into()),
        ["next" | "down", ..] => Said::Keys(match count(1) {
            Some(n) if n > 1 => format!("{n}j"),
            _ => "j".into(),
        }),
        ["previous" | "up" | "back" | "go", "up", ..] if w[0] != "back" || w.len() > 1 => Said::Keys(match count(2) {
            Some(n) if n > 1 => format!("{n}k"),
            _ => "k".into(),
        }),
        ["previous" | "up", ..] => Said::Keys(match count(1) {
            Some(n) if n > 1 => format!("{n}k"),
            _ => "k".into(),
        }),
        ["top" | "first"] => Said::Keys("gg".into()),
        ["bottom" | "last"] => Said::Keys("G".into()),
        ["open"] | ["open", "it" | "that" | "this"] => Said::Keys("<Enter>".into()),
        ["open", "pack"] => Said::Refused("packs arrive with the pack screen".into()),
        ["open", "apply" | "posting" | "link"] => Said::Keys("o".into()),
        ["open", n] if number(n).is_some() => Said::Keys(format!("{}G<Enter>", number(n).unwrap().max(1))),
        ["back" | "close"] => Said::Keys("h".into()),
        ["why", ..] => Said::Keys("w".into()),
        ["today"] | ["go", "to", "today"] => Said::Keys("gt".into()),
        ["queue"] | ["check", "list"] | ["go", "to", "queue"] => Said::Keys("gq".into()),
        ["profile"] | ["go", "to", "profile"] => Said::Keys("gp".into()),
        ["search", ..] if w.len() > 1 => Said::Keys(format!("/{}<Enter>", rest(1))),
        ["clear", "search"] => Said::Keys("/<Esc>".into()),
        ["help"] | ["what", "can", "i", "say"] => Said::Keys("?".into()),
        ["undo", ..] => Said::Keys("u".into()),
        ["redo"] => Said::Keys("<C-r>".into()),
        ["again"] | ["repeat"] => Said::Keys(".".into()),
        ["refresh"] => Said::Keys("R".into()),
        ["cancel"] => Said::Keys("<Esc>".into()),
        ["yes"] | ["yeah"] | ["confirm"] => Said::Answer(true),
        ["no"] | ["nope"] => Said::Answer(false),
        ["verify", ..] | ["true", ..] | ["shortlist", ..] if target_ok(1) => Said::Verb("verify"),
        ["reject", ..] | ["skip", ..] if target_ok(1) => Said::Verb("reject"),
        ["not", "true", ..] if target_ok(2) => Said::Verb("reject"),
        ["reopen", ..] if target_ok(1) => Said::Verb("reopen"),
        ["fix", ..] => Said::Refused("fixing a value by voice arrives with dictation; press e".into()),
        ["stop", "listening"] | ["mute"] => Said::Mute,
        ["listen"] | ["start", "listening"] | ["unmute"] => Said::Refused("unmuting is key only (:listen)".into()),
        ["submit", ..] | ["apply", ..] | ["i", "submitted", ..] => {
            Said::Refused("nothing is ever submitted by voice".into())
        }
        _ => Said::Refused(format!("“{clause}” is not a command")),
    }
}

/// Voice vocabulary for biasing local speech-to-text.
pub const VOCAB: &str = "kanithanj, next, previous, down, up, top, bottom, open, back, why, today, queue, profile, search, help, undo, redo, again, refresh, cancel, yes, no, verify, reject, not true, reopen, stop listening, no wait, scratch that";

impl Store {
    pub fn voice_state(&self) -> Result<Value, String> {
        let s: Option<String> = self
            .conn
            .query_row("SELECT value FROM view_state WHERE id='voice'", [], |r| r.get(0))
            .optional()
            .map_err(e)?;
        let v: Value = s
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(json!({"mic": "muted", "lang": "en", "utterances": 0}));
        Ok(v)
    }

    fn save_voice(&mut self, v: &Value) -> Result<(), String> {
        self.conn
            .execute("INSERT INTO view_state(id,value,updated_at) VALUES('voice',?1,?2) ON CONFLICT(id) DO UPDATE SET value=?1, updated_at=?2", rusqlite::params![v.to_string(), now()])
            .map_err(e)?;
        Ok(())
    }

    /// Mic state: muted (closed), ptt (push-to-talk) or listening. Voice may only mute.
    pub fn set_mic(&mut self, state: &str, source: &str) -> Result<Value, String> {
        if !["muted", "ptt", "listening"].contains(&state) {
            return Err(format!("unknown mic state {state}"));
        }
        if source == "voice" && state != "muted" {
            return Err("unmuting is key only (:listen)".into());
        }
        let mut v = self.voice_state()?;
        v["mic"] = json!(state);
        v.as_object_mut().map(|o| o.remove("note"));
        self.save_voice(&v)?;
        Ok(json!({"mic": state}))
    }

    /// Speech started: fix the references (focus) and remember where the action log was, so keys pressed while
    /// speaking apply at once and the utterance is checked against the state after them.
    pub fn voice_start(&mut self) -> Result<Value, String> {
        let mut vs = self.voice_state()?;
        if vs["mic"] == "muted" {
            return Err("the mic is closed (muted)".into());
        }
        let v = self.view_state()?;
        let items = self.items(&v)?;
        let seq: i64 =
            self.conn.query_row("SELECT coalesce(max(seq),0) FROM action_log", [], |r| r.get(0)).map_err(e)?;
        let n = vs["utterances"].as_i64().unwrap_or(0) + 1;
        let focus = items.get(v.cursor).map(|i| json!({"kind": i.kind, "id": i.id, "screen": v.screen}));
        vs["utterances"] = json!(n);
        vs["start"] = json!({"id": n, "focus": focus, "log_seq": seq});
        self.save_voice(&vs)?;
        Ok(json!({"utterance": n, "focus": focus}))
    }

    pub fn claim_status(&self, id: &str) -> Result<Option<String>, String> {
        self.conn.query_row("SELECT status FROM claim WHERE id=?1", [id], |r| r.get(0)).optional().map_err(e)
    }

    /// A final transcript. `focused`: the app window has focus (else the wake word is needed).
    pub fn voice(&mut self, text: &str, focused: bool, source: &str) -> Result<Value, String> {
        let vs = self.voice_state()?;
        if vs["mic"] == "muted" {
            // Mic fully closed: nothing heard, nothing run, nothing logged.
            return Err("the mic is closed (muted): nothing heard, nothing logged".into());
        }
        let (woke, body) = wake(text);
        let addressed = focused || woke;
        let start = vs["start"].clone();
        let start_focus = start["focus"].clone();
        let mut steps = vec![];
        if addressed {
            let mut moved = false;
            for c in clauses(&body) {
                if self.voice_state()?["mic"] == "muted" {
                    // "stop listening" closes the mic at once; the rest of the utterance is dropped unheard.
                    steps.push(json!({"clause": c, "rejected": "the mic closed before this"}));
                    continue;
                }
                let s = said(&c);
                let step = self.voice_clause(&c, &s, &start, &mut moved)?;
                steps.push(step);
            }
        }
        // The start snapshot is used once.
        let mut vs2 = self.voice_state()?;
        vs2.as_object_mut().map(|o| o.remove("start"));
        self.save_voice(&vs2)?;
        let id = {
            self.conn
                .execute("INSERT INTO voice_log(at, utterance, addressed, start_focus, steps, source) VALUES(?1,?2,?3,?4,?5,?6)",
                    rusqlite::params![now(), text, addressed as i64, start_focus.to_string(), Value::Array(steps.clone()).to_string(), source])
                .map_err(e)?;
            self.conn.last_insert_rowid()
        };
        let card = if addressed {
            None
        } else {
            Some("not addressed: window not focused and no wake word; logged, not acted on")
        };
        let mut v = self.view_state()?;
        v.message = Some(card.map(str::to_string).unwrap_or_else(|| strip(&steps)));
        self.save_view(&v)?;
        Ok(json!({"log_id": id, "utterance": text, "addressed": addressed, "steps": steps, "screen": self.render()?}))
    }

    fn voice_clause(&mut self, clause: &str, s: &Said, start: &Value, moved: &mut bool) -> Result<Value, String> {
        let pending_readback = self.view_state()?.readback.is_some();
        let (command, why_not): (Option<String>, Option<String>) = match s {
            Said::Refused(r) => (None, Some(r.clone())),
            Said::Mute => {
                self.set_mic("muted", "voice")?;
                return Ok(json!({"clause": clause, "command": ":mute", "op": "mic", "result": {"mic": "muted"}}));
            }
            Said::Answer(yes) if pending_readback => (Some(if *yes { "y" } else { "n" }.into()), None),
            Said::Answer(true) => self.voice_verb("verify", start, *moved)?,
            Said::Answer(false) => self.voice_verb("reject", start, *moved)?,
            Said::Keys(k) => {
                if k.contains('j') || k.contains('k') || k.contains('G') || k.starts_with('g') || k.starts_with('/') {
                    *moved = true;
                }
                (Some(k.clone()), None)
            }
            Said::Verb(v) => self.voice_verb(v, start, *moved)?,
        };
        let Some(cmd) = command else {
            return Ok(json!({"clause": clause, "rejected": why_not}));
        };
        let out = self.command_as(&cmd, "voice")?;
        Ok(json!({"clause": clause, "command": cmd, "applied": out["applied"]}))
    }

    /// Resolve "verify that" to an explicit `:verify <id>`: the focus when speech started, or after a move spoken
    /// earlier in this utterance; then check it against the state now (after any keys pressed meanwhile).
    fn voice_verb(
        &mut self,
        verb: &str,
        start: &Value,
        moved: bool,
    ) -> Result<(Option<String>, Option<String>), String> {
        let v = self.view_state()?;
        let items = self.items(&v)?;
        let target = if moved || start["focus"].is_null() {
            items.get(v.cursor).map(|i| (i.kind.to_string(), i.id.clone()))
        } else {
            Some((
                start["focus"]["kind"].as_str().unwrap_or("").to_string(),
                start["focus"]["id"].as_str().unwrap_or("").to_string(),
            ))
        };
        let Some((kind, id)) = target else { return Ok((None, Some("nothing under the cursor".into()))) };
        if kind != "claim" {
            return Ok((
                None,
                Some(if verb == "verify" {
                    "shortlisting arrives with triage; verify works on claims".into()
                } else {
                    format!("{verb} works on claims")
                }),
            ));
        }
        let (want, op) = match verb {
            "verify" => ("check", "claim_verify"),
            "reject" => ("check", "claim_reject"),
            _ => ("verified", "claim_reopen"),
        };
        // Done by a key press while speaking? Then the voice copy counts once.
        let since = start["log_seq"].as_i64().unwrap_or(i64::MAX);
        let dup: i64 = self
            .conn
            .query_row(
                "SELECT count(*) FROM action_log WHERE instance='core' AND seq>?1 AND json_extract(action,'$.op')=?2 AND json_extract(action,'$.args.id')=?3",
                rusqlite::params![since, op, id],
                |r| r.get(0),
            )
            .map_err(e)?;
        if dup > 0 {
            return Ok((None, Some(format!("already done by a key press while you spoke ({op} {id})"))));
        }
        match self.claim_status(&id)? {
            None => Ok((None, Some(format!("{id} no longer exists")))),
            Some(st) if st != want => Ok((None, Some(format!("{id} is {st} now, so {verb} no longer applies")))),
            Some(_) => Ok((Some(format!(":{verb} {id}")), None)),
        }
    }

    pub fn voice_log(&self, limit: i64) -> Result<Value, String> {
        let mut st = self.conn.prepare("SELECT id, at, utterance, addressed, start_focus, steps, source FROM voice_log ORDER BY id DESC LIMIT ?1").map_err(e)?;
        let rows = st
            .query_map([limit], |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "at": r.get::<_, String>(1)?, "utterance": r.get::<_, String>(2)?, "addressed": r.get::<_, i64>(3)? == 1,
                    "start_focus": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(Value::Null),
                    "steps": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(Value::Null), "source": r.get::<_, String>(6)?}))
            })
            .map_err(e)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(e)?;
        Ok(Value::Array(rows))
    }
}

/// The action-strip line for an utterance: ✓ applied, ? asked (readback), ✗ rejected with the reason.
pub fn strip(steps: &[Value]) -> String {
    steps
        .iter()
        .map(|s| {
            let c = s["clause"].as_str().unwrap_or("");
            if let Some(r) = s["rejected"].as_str() {
                return format!("✗ {c}: {r}");
            }
            let a = s["applied"].as_array().cloned().unwrap_or_default();
            if let Some(rb) = a.iter().find_map(|x| x["readback"].as_str()) {
                return format!("? {c}: {rb}");
            }
            if let Some(err) = a.iter().find_map(|x| x["error"].as_str()) {
                return format!("✗ {c}: {err}");
            }
            format!("✓ {c}")
        })
        .collect::<Vec<_>>()
        .join("  ·  ")
}
