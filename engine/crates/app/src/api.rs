//! The core's one operation table (session 5). The CLI (`kanithanj-state <db> call`), the MCP server and the ACP
//! agent all dispatch through `call`, so the same input gives the same result on every interface.
//! Every operation is labelled read, stateful or destructive. No operation submits an application, and none
//! deletes anything: rejected and superseded claims, closed postings and old Today lists are all kept.
use crate::store::Store;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Reads only.
    Read,
    /// Writes state that can be undone or is append-only.
    Stateful,
    /// Writes state that cannot be undone through any interface (the claim chart's final states).
    Destructive,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Read => "read",
            Effect::Stateful => "stateful",
            Effect::Destructive => "destructive",
        }
    }
}

pub struct Op {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub effect: Effect,
    pub idempotent: bool,
    /// JSON Schema for the arguments object.
    pub input: fn() -> Value,
}

fn none() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}
fn skill_name() -> Value {
    json!({"type": "object", "required": ["skill"], "additionalProperties": false,
        "properties": {"skill": {"type": "string", "description": "skill name as it appears in the facts, e.g. Node.js"}}})
}
fn role_subject() -> Value {
    json!({"type": "object", "required": ["subject"], "additionalProperties": false,
        "properties": {"subject": {"type": "string", "description": "role subject, e.g. role:acme:engineer:2020-01"}}})
}
fn consent_args() -> Value {
    json!({"type": "object", "additionalProperties": false,
        "properties": {"session": {"type": "string", "description": "the running app's id; consent given with start lasts for it only"}}})
}
fn consent_set_args() -> Value {
    json!({"type": "object", "required": ["mode"], "additionalProperties": false,
        "properties": {"mode": {"type": "string", "enum": ["start", "stop", "enable", "disable"]},
            "session": {"type": "string", "description": "the running app's id (needed for start)"}}})
}
fn activity_args() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {"n": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50}}})
}
fn claim_ids() -> Value {
    json!({"type": "object", "required": ["ids"], "additionalProperties": false,
        "properties": {"ids": {"type": "array", "items": {"type": "string"}, "description": "claim ids"}}})
}
fn claim_id() -> Value {
    json!({"type": "object", "required": ["id"], "additionalProperties": false,
        "properties": {"id": {"type": "string", "description": "claim id, as listed by profile"}}})
}
fn claim_fix() -> Value {
    json!({"type": "object", "required": ["id", "value"], "additionalProperties": false,
        "properties": {"id": {"type": "string"}, "value": {"type": "string", "description": "the corrected value"}}})
}
fn posting_id() -> Value {
    json!({"type": "object", "required": ["posting_id"], "additionalProperties": false,
        "properties": {"posting_id": {"type": "integer"}}})
}
fn today_args() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {
        "date": {"type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "as-of day (default: today, UTC)"},
        "filters": {"type": "object", "description": "Today filters; see the filters operation for defaults"},
        "n": {"type": "integer", "minimum": 1, "maximum": 200, "default": 20}}})
}
fn search_args() -> Value {
    json!({"type": "object", "required": ["inputs"], "additionalProperties": false, "properties": {
        "inputs": {"type": "object", "description": "{pipeline_postings?, pipeline_traces?, jobs? (local paths), packs[], checks[], past[]}"},
        "filters": {"type": "object", "description": "{q, region[], workplace[], role[], seniority[], maxAge, keepUndated, minFit, showPast}"},
        "date": {"type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$"},
        "limit": {"type": "integer", "minimum": 1, "default": 120}}})
}

fn keys_args() -> Value {
    json!({"type": "object", "required": ["keys"], "additionalProperties": false,
        "properties": {"keys": {"type": "string", "description": "key sequence, e.g. 5j, gq, y, <Enter>, <Esc>, <C-r>"}}})
}
fn command_args() -> Value {
    json!({"type": "object", "required": ["text"], "additionalProperties": false,
        "properties": {"text": {"type": "string", "description": ":ex command (e.g. :verify <id>, :today 2026-10-23) or keys"}}})
}
fn nav_args() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {
        "motion": {"enum": ["down", "up", "top", "bottom", "line"]}, "count": {"type": "integer", "minimum": 1},
        "line": {"type": "integer", "minimum": 1}, "screen": {"enum": ["today", "queue", "profile"]},
        "back": {"type": "boolean"}, "open": {"type": "boolean"}, "why": {"type": "boolean"}, "url": {"type": "boolean"},
        "mode": {"enum": ["normal", "search", "cmdline"]}, "text": {"type": "string"}, "query": {"type": "string"}, "help": {"type": "boolean"}}})
}

fn mic_args() -> Value {
    json!({"type": "object", "required": ["state"], "additionalProperties": false,
        "properties": {"state": {"enum": ["muted", "ptt", "listening"]}}})
}
fn voice_args() -> Value {
    json!({"type": "object", "required": ["text"], "additionalProperties": false, "properties": {
        "text": {"type": "string", "description": "final transcript from local speech-to-text"},
        "focused": {"type": "boolean", "description": "the app window has focus; otherwise the wake word is needed", "default": false}}})
}
fn voice_audio_args() -> Value {
    json!({"type": "object", "required": ["path"], "additionalProperties": false, "properties": {
        "path": {"type": "string", "description": "local 16 kHz mono WAV; transcribed on this device by whisper.cpp"},
        "focused": {"type": "boolean", "default": false}}})
}
fn pack_key() -> Value {
    json!({"type": "object", "required": ["key"], "additionalProperties": false,
        "properties": {"key": {"type": "string", "description": "pack key, as listed by packs"}}})
}
fn pack_save_args() -> Value {
    json!({"type": "object", "required": ["key", "company", "title", "apply_url", "cv_path", "answers", "liveness"],
        "additionalProperties": false, "properties": {
        "key": {"type": "string"}, "company": {"type": "string"}, "title": {"type": "string"},
        "apply_url": {"type": "string", "description": "https URL of the application form"},
        "cv_path": {"type": "string", "description": "local CV file; hashed, never copied into the store"},
        "answers": {"type": "array", "minItems": 1, "items": {"type": "object", "required": ["field", "value", "source"],
            "properties": {"field": {"type": "string"}, "value": {"type": "string"}, "source": {"type": "string"}}}},
        "liveness": {"type": "object", "required": ["status", "evidence", "checked_at"], "description": "posting check result",
            "properties": {"status": {"enum": ["open", "closed", "unknown"]}, "evidence": {"type": "string"}, "checked_at": {"type": "string"}}}}})
}
fn rules_args() -> Value {
    json!({"type": "object", "required": ["rules"], "additionalProperties": false, "properties": {"rules": {"type": "object",
        "description": "{blocked_numbers: [digits], pairs: [{all: [terms], require: term, reason}]}; local only"}}})
}
fn limit_args() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {"limit": {"type": "integer", "minimum": 1, "default": 20}}})
}

pub const OPS: &[Op] = &[
    Op { name: "profile", title: "Profile graph", description: "Every entity and claim with its status (check, verified, rejected, superseded), tier and evidence. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "export", title: "Verified profile", description: "Only verified claims, grouped into roles, skills and projects. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "claim_verify", title: "Verify a claim", description: "STATEFUL: marks a claim verified (needs evidence). Undo with claim_reopen.", effect: Effect::Stateful, idempotent: false, input: claim_id },
    Op { name: "skill_verify", title: "Confirm a skill", description: "STATEFUL: verifies every copy of one skill still waiting (from each project, CV or profile), one claim at a time through its chart. Undo reopens exactly those.", effect: Effect::Stateful, idempotent: false, input: skill_name },
    Op { name: "role_verify", title: "Confirm a role", description: "STATEFUL: verifies the waiting facts of one role (company, title, dates) together, each through its chart. Undo reopens exactly those.", effect: Effect::Stateful, idempotent: false, input: role_subject },
    Op { name: "consent", title: "What the app may do on its own", description: "Where consent stands: off (only what he taps), session (on until stop or the next start), trusted (every start until the next version). Read only.", effect: Effect::Read, idempotent: true, input: consent_args },
    Op { name: "consent_set", title: "Start, stop, enable or disable background work", description: "STATEFUL: start (this session only), stop, enable (until the next version), disable. Only he decides; work he taps always runs. Kept in the consent history, not the undo log.", effect: Effect::Stateful, idempotent: true, input: consent_set_args },
    Op { name: "activity", title: "What changed", description: "The newest changes first: his changes with undo state, every fact's status change, and consent changes. Read only.", effect: Effect::Read, idempotent: true, input: activity_args },
    Op { name: "claims_verify", title: "Confirm many facts", description: "STATEFUL: verifies each given claim that is still waiting (one yes for a list he read), each through its chart. One logged action: undo reopens exactly those.", effect: Effect::Stateful, idempotent: false, input: claim_ids },
    Op { name: "claims_reopen", title: "Reopen claims", description: "STATEFUL: moves each given verified claim back to check (the inverse of skill_verify).", effect: Effect::Stateful, idempotent: false, input: claim_ids },
    Op { name: "claim_reopen", title: "Reopen a claim", description: "STATEFUL: moves a verified claim back to check.", effect: Effect::Stateful, idempotent: false, input: claim_id },
    Op { name: "claim_reject", title: "Reject a claim", description: "DESTRUCTIVE: rejects a claim. Rejected is final and cannot be undone; the claim is kept, never deleted.", effect: Effect::Destructive, idempotent: false, input: claim_id },
    Op { name: "claim_fix", title: "Fix a claim", description: "DESTRUCTIVE: adds your corrected value as a new verified claim and supersedes the old one (final; kept, never deleted).", effect: Effect::Destructive, idempotent: false, input: claim_fix },
    Op { name: "postings", title: "Postings", description: "Stored postings with parse results, URLs and link checks. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "match", title: "Explain a match", description: "Every requirement of one posting, the verified claim that covers it, and what is missing. Read only.", effect: Effect::Read, idempotent: true, input: posting_id },
    Op { name: "today", title: "Build Today", description: "STATEFUL: filters, scores and ranks open postings, and saves the list exactly as shown (append-only). Never applies.", effect: Effect::Stateful, idempotent: false, input: today_args },
    Op { name: "today_last", title: "Last Today list", description: "The last Today list exactly as it was shown, or null. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "filters", title: "Default filters", description: "The default Today filters. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "view", title: "Current view", description: "The screen a thin client draws: view state (screen, cursor, mode, pending keys), its rows and the focused one. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "parse", title: "Parse keys", description: "Dry run of the CCM grammar: which operation call each command in a key sequence maps to, from the current view. Nothing runs. Read only.", effect: Effect::Read, idempotent: true, input: keys_args },
    Op { name: "nav", title: "Move / navigate", description: "STATEFUL (view only): cursor moves, screens, open/back, why, modes and search. Never opens a URL itself.", effect: Effect::Stateful, idempotent: false, input: nav_args },
    Op { name: "keys", title: "Send keys", description: "DESTRUCTIVE (can dispatch claim_reject / claim_fix): runs a key sequence through the CCM grammar; every complete command is one operation call, logged for undo. Returns the screen.", effect: Effect::Destructive, idempotent: false, input: keys_args },
    Op { name: "command", title: "Run a command string", description: "DESTRUCTIVE (can dispatch claim_reject / claim_fix): runs a :command or a key sequence through the CCM grammar. Returns the screen.", effect: Effect::Destructive, idempotent: false, input: command_args },
    Op { name: "undo", title: "Undo", description: "STATEFUL: undoes the newest logged change (action_log). Final states (rejected, superseded) refuse with the reason.", effect: Effect::Stateful, idempotent: false, input: none },
    Op { name: "redo", title: "Redo", description: "STATEFUL: redoes the most recently undone change. Any new change clears redo.", effect: Effect::Stateful, idempotent: false, input: none },
    Op { name: "mic", title: "Mic state", description: "STATEFUL: muted (mic fully closed: nothing heard or logged), ptt or listening. Starts muted after a crash.", effect: Effect::Stateful, idempotent: true, input: mic_args },
    Op { name: "voice_start", title: "Speech started", description: "STATEFUL: fixes references (the focus) at the moment speech starts; keys pressed meanwhile still apply at once.", effect: Effect::Stateful, idempotent: false, input: none },
    Op { name: "voice", title: "Run an utterance", description: "DESTRUCTIVE (via readback only): runs a final transcript through the voiced-Vim grammar as CCM commands. Verify, reject, reopen and fix wait for a yes. Logged.", effect: Effect::Destructive, idempotent: false, input: voice_args },
    Op { name: "voice_audio", title: "Run a recording", description: "DESTRUCTIVE (via readback only): transcribes a local WAV on this device (whisper.cpp, never the cloud), then runs it like voice.", effect: Effect::Destructive, idempotent: false, input: voice_audio_args },
    Op { name: "voice_log", title: "Voice log", description: "Recent utterances with their clauses, commands, ops and results. Read only.", effect: Effect::Read, idempotent: true, input: limit_args },
    Op { name: "pack_save", title: "Save a pack", description: "STATEFUL (append-only): saves a new pack version (CV hash, sourced answers, apply URL, liveness) and records the outcome 'ready, awaiting user submit'. Refuses a posting that is not open, an answer without a source, a blocked phone number, or a value that breaks a local term-pair rule (e.g. an earlier title named without the later one). Never submits.", effect: Effect::Stateful, idempotent: false, input: pack_save_args },
    Op { name: "pack_rules", title: "Set answer rules", description: "STATEFUL: replaces the local rules every pack answer is checked against (blocked phone numbers, terms that must appear together). Stored on this device only; returns counts, never the values.", effect: Effect::Stateful, idempotent: true, input: rules_args },
    Op { name: "packs", title: "Packs", description: "Every pack (newest version) with its apply URL, posting status and outcome. Read only.", effect: Effect::Read, idempotent: true, input: none },
    Op { name: "pack", title: "Open a pack", description: "One pack: paste-ready answers with sources, CV path and hash (cv_changed if the file moved on), apply URL, liveness and outcome. Read only.", effect: Effect::Read, idempotent: true, input: pack_key },
    Op { name: "search", title: "Search the job index", description: "Builds the live search index from local files and lists (pipeline, job index, packs, checks, past), then filters and ranks it. Read only.", effect: Effect::Read, idempotent: true, input: search_args },
];

pub fn op(name: &str) -> Option<&'static Op> {
    OPS.iter().find(|o| o.name == name)
}

fn s<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a[k].as_str().ok_or_else(|| format!("{k}: string required"))
}

fn utc_day() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

fn claim(st: &mut Store, a: &Value, ev: &str) -> Result<Value, String> {
    let id = s(a, "id")?;
    match st.claim_event(id, ev).map_err(|e| if e.contains("no rows") { format!("no claim {id}") } else { e })? {
        Some(status) => Ok(json!({"id": id, "status": status})),
        None => Err(format!("{ev} not allowed for {id}")),
    }
}

/// Run one operation. `args` is an object (null counts as {}). Changes to claims and Today are written to
/// action_log with their inverse, so `undo` / `redo` work the same from every interface.
pub fn call(st: &mut Store, name: &str, args: &Value) -> Result<Value, String> {
    let before = if name == "today" { st.last_today_id()? } else { None };
    let v = exec(st, name, args)?;
    let id = || json!({"id": v["id"]});
    let inverse = match name {
        "claim_verify" => Some(json!({"op": "claim_reopen", "args": id()})),
        "claim_reopen" => Some(json!({"op": "claim_verify", "args": id()})),
        "skill_verify" | "role_verify" | "claims_verify" => {
            Some(json!({"op": "claims_reopen", "args": {"ids": v["ids"]}}))
        }
        "claims_reopen" => Some(json!({"op": "claims_verify", "args": {"ids": v["ids"]}})),
        "claim_reject" => {
            Some(json!({"final": format!("{} is rejected, which is final", v["id"].as_str().unwrap_or(""))}))
        }
        "claim_fix" => Some(
            json!({"final": format!("{} is superseded by {}, which is final", v["id"].as_str().unwrap_or(""), v["new_id"].as_str().unwrap_or(""))}),
        ),
        "today" => Some(json!({"today_run": before})),
        _ => None,
    };
    if let Some(inv) = inverse {
        let action = if name == "today" {
            json!({"op": "today", "today_run": st.last_today_id()?})
        } else {
            json!({"op": name, "args": args})
        };
        st.log_action(&action, &inv)?;
    }
    Ok(v)
}

fn exec(st: &mut Store, name: &str, args: &Value) -> Result<Value, String> {
    let empty = json!({});
    let a = if args.is_null() { &empty } else { args };
    if !a.is_object() {
        return Err("arguments must be an object".into());
    }
    let o = op(name).ok_or_else(|| format!("unknown operation {name}"))?;
    if let Some(k) = a.as_object().unwrap().keys().find(|k| (o.input)()["properties"].get(k.as_str()).is_none()) {
        return Err(format!("{name}: unknown argument {k}"));
    }
    // Typed checks for the numeric and date arguments, so a wrong type is an error rather than a silent default.
    if let Some(v) = a.get("n") {
        if !v.as_u64().is_some_and(|n| (1..=200).contains(&n)) {
            return Err(format!("{name}: n must be an integer 1..200"));
        }
    }
    if let Some(v) = a.get("limit") {
        // No upper bound: the bridge asks for the whole index (limit 1000000) to keep its unfiltered copy.
        if !v.as_u64().is_some_and(|n| n >= 1) {
            return Err(format!("{name}: limit must be a positive integer"));
        }
    }
    if let Some(v) = a.get("date") {
        if !v.as_str().is_some_and(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()) {
            return Err(format!("{name}: date must be YYYY-MM-DD"));
        }
    }
    match name {
        "profile" => st.profile_view(),
        "export" => st.export_verified(),
        "claim_verify" => claim(st, a, "VERIFY"),
        "claim_reopen" => claim(st, a, "REOPEN"),
        "skill_verify" => {
            let skill = s(a, "skill")?;
            let waiting = st.skill_claims(skill, "check")?;
            if waiting.is_empty() {
                return Err(format!("nothing about {skill} is waiting for your yes"));
            }
            let ids = st.claim_events(&waiting, "VERIFY", true)?;
            Ok(json!({"skill": skill, "ids": ids, "count": ids.len()}))
        }
        "role_verify" => {
            let subject = s(a, "subject")?;
            if !subject.starts_with("role:") {
                return Err(format!("{subject} is not a role"));
            }
            let waiting = st.subject_claims(subject, "check")?;
            if waiting.is_empty() {
                return Err("nothing about this role is waiting for your yes".into());
            }
            let ids = st.claim_events(&waiting, "VERIFY", true)?;
            Ok(json!({"subject": subject, "ids": ids, "count": ids.len()}))
        }
        "claims_verify" => {
            let want: Vec<String> = a["ids"]
                .as_array()
                .ok_or("ids: list required")?
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect();
            // Only the ones still waiting: a list read a moment ago may hold one confirmed since (another tab).
            let mut waiting = vec![];
            for id in &want {
                if st.claim_status(id)?.as_deref() == Some("check") {
                    waiting.push(id.clone());
                }
            }
            if waiting.is_empty() {
                return Err("none of those facts is waiting for your yes".into());
            }
            let ids = st.claim_events(&waiting, "VERIFY", true)?;
            Ok(json!({"ids": ids, "count": ids.len(), "skipped": want.len() - ids.len()}))
        }
        "claims_reopen" => {
            let want: Vec<String> = a["ids"]
                .as_array()
                .ok_or("ids: list required")?
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect();
            let ids = st.claim_events(&want, "REOPEN", false)?;
            if ids.is_empty() {
                return Err("none of those facts can be reopened".into());
            }
            Ok(json!({"ids": ids}))
        }
        "claim_reject" => claim(st, a, "REJECT"),
        "claim_fix" => Ok(json!({"id": s(a, "id")?, "new_id": st.correct(s(a, "id")?, s(a, "value")?)?})),
        "postings" => Ok(Value::Array(st.postings()?)),
        "match" => st.match_one(a["posting_id"].as_i64().ok_or("posting_id: integer required")?),
        "today" => {
            let f: crate::today::Filters = match &a["filters"] {
                Value::Null => Default::default(),
                v => serde_json::from_value(v.clone()).map_err(|e| format!("filters: {e}"))?,
            };
            let n = a["n"].as_u64().unwrap_or(20) as usize;
            let day = a["date"].as_str().map_or_else(utc_day, str::to_string);
            st.build_today(&f, n, &day)
        }
        "today_last" => Ok(json!(st.last_today()?)),
        "consent" => st.consent(a["session"].as_str()),
        "consent_set" => st.consent_set(s(a, "mode")?, a["session"].as_str()),
        "activity" => st.activity(a["n"].as_u64().unwrap_or(50) as usize),
        "filters" => Ok(json!(crate::today::Filters::default())),
        "view" => st.render(),
        "parse" => st.parse_keys(s(a, "keys")?),
        "nav" => st.nav(a),
        "keys" => st.keys(s(a, "keys")?),
        "command" => st.command(s(a, "text")?),
        "undo" => undo(st),
        "mic" => st.set_mic(s(a, "state")?, "keys"),
        "voice_start" => st.voice_start(),
        "voice" => st.voice(s(a, "text")?, a["focused"].as_bool().unwrap_or(false), "text"),
        "voice_audio" => {
            if st.voice_state()?["mic"] == "muted" {
                return Err("the mic is closed (muted): nothing heard, nothing logged".into());
            }
            let text = crate::stt::transcribe(std::path::Path::new(s(a, "path")?), "en")?;
            st.voice(&text, a["focused"].as_bool().unwrap_or(false), "audio")
        }
        "voice_log" => st.voice_log(a["limit"].as_i64().unwrap_or(20)),
        "redo" => redo(st),
        "pack_save" => st.pack_save(a),
        "packs" => st.packs(),
        "pack_rules" => st.set_pack_rules(&a["rules"]),
        "pack" => st.pack(s(a, "key")?),
        "search" => {
            let i: crate::search::Inputs =
                serde_json::from_value(a["inputs"].clone()).map_err(|e| format!("inputs: {e}"))?;
            let f: crate::search::Filters = match &a["filters"] {
                Value::Null => Default::default(),
                v => serde_json::from_value(v.clone()).map_err(|e| format!("filters: {e}"))?,
            };
            let day = a["date"].as_str().map_or_else(utc_day, str::to_string);
            Ok(crate::search::search(&i, &f, &day, a["limit"].as_u64().unwrap_or(120) as usize))
        }
        _ => unreachable!(),
    }
}

const CORE: &str = "core";

impl Store {
    pub fn last_today_id(&self) -> Result<Option<i64>, String> {
        use rusqlite::OptionalExtension;
        self.conn
            .query_row("SELECT max(id) FROM today_run", [], |r| r.get(0))
            .optional()
            .map(Option::flatten)
            .map_err(|x| x.to_string())
    }

    /// Re-show a saved Today list (append-only: the list is copied as the newest run; None shows no list).
    fn restore_today(&mut self, run: Option<i64>) -> Result<(), String> {
        let (as_of, filters, list): (String, String, String) = match run {
            Some(id) => self
                .conn
                .query_row("SELECT as_of, filters, list FROM today_run WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(|x| x.to_string())?,
            None => (String::new(), "{}".into(), "null".into()),
        };
        self.conn
            .execute(
                "INSERT INTO today_run(as_of, filters, list, created_at) VALUES(?1,?2,?3,?4)",
                rusqlite::params![as_of, filters, list, crate::store::now()],
            )
            .map_err(|x| x.to_string())?;
        Ok(())
    }

    /// Log a change with its inverse; a new change clears the redo stack (undone=2: dropped, kept for the record).
    fn log_action(&mut self, action: &Value, inverse: &Value) -> Result<(), String> {
        self.conn
            .execute("UPDATE action_log SET undone=2 WHERE instance=?1 AND undone=1", [CORE])
            .map_err(|x| x.to_string())?;
        self.record_action(CORE, action, inverse)?;
        Ok(())
    }

    fn action_row(&self, sql: &str) -> Result<Option<(i64, Value, Value)>, String> {
        use rusqlite::OptionalExtension;
        let r: Option<(i64, String, String)> = self
            .conn
            .query_row(sql, [CORE], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(|x| x.to_string())?;
        r.map(|(s, a, i)| {
            Ok((
                s,
                serde_json::from_str(&a).map_err(|x| x.to_string())?,
                serde_json::from_str(&i).map_err(|x| x.to_string())?,
            ))
        })
        .transpose()
    }

    fn set_undone(&mut self, seq: i64, undone: i64) -> Result<(), String> {
        self.conn.execute("UPDATE action_log SET undone=?2 WHERE seq=?1", [seq, undone]).map_err(|x| x.to_string())?;
        Ok(())
    }
}

/// Undo the newest change. Runs its inverse through the same operations (so chart guards still apply).
fn undo(st: &mut Store) -> Result<Value, String> {
    let Some((seq, action, inv)) = st.action_row(
        "SELECT seq, action, inverse FROM action_log WHERE instance=?1 AND undone=0 ORDER BY seq DESC LIMIT 1",
    )?
    else {
        return Err("nothing to undo".into());
    };
    if let Some(f) = inv["final"].as_str() {
        return Err(format!("can't undo: {f}"));
    }
    if action["op"] == "today" {
        st.restore_today(inv["today_run"].as_i64())?;
    } else {
        exec(st, inv["op"].as_str().unwrap_or(""), &inv["args"])?;
    }
    st.set_undone(seq, 1)?;
    Ok(json!({"undone": action}))
}

/// Redo the most recently undone change.
fn redo(st: &mut Store) -> Result<Value, String> {
    let Some((seq, action, _)) = st.action_row(
        "SELECT seq, action, inverse FROM action_log WHERE instance=?1 AND undone=1 ORDER BY seq ASC LIMIT 1",
    )?
    else {
        return Err("nothing to redo".into());
    };
    if action["op"] == "today" {
        st.restore_today(action["today_run"].as_i64())?;
    } else {
        exec(st, action["op"].as_str().unwrap_or(""), &action["args"])?;
    }
    st.set_undone(seq, 0)?;
    Ok(json!({"redone": action}))
}

/// AG-UI events for one call, emitted by the core (https://docs.ag-ui.com/concepts/events). The operation is a tool
/// call inside a run; stateful and destructive operations add a STATE_DELTA naming what changed.
pub fn call_events(st: &mut Store, name: &str, args: &Value, run_id: &str) -> (Result<Value, String>, Vec<Value>) {
    let tc = format!("{run_id}:{name}");
    let mut ev = vec![
        json!({"type": "RUN_STARTED", "threadId": run_id, "runId": run_id}),
        json!({"type": "TOOL_CALL_START", "toolCallId": tc, "toolCallName": name}),
        json!({"type": "TOOL_CALL_ARGS", "toolCallId": tc, "delta": args.to_string()}),
        json!({"type": "TOOL_CALL_END", "toolCallId": tc}),
    ];
    let r = call(st, name, args);
    match &r {
        Ok(v) => {
            ev.push(json!({"type": "TOOL_CALL_RESULT", "messageId": format!("{tc}:result"), "toolCallId": tc, "role": "tool", "content": v.to_string()}));
            let effect = op(name).map_or(Effect::Read, |o| o.effect);
            if effect != Effect::Read {
                // JSON Pointer (RFC 6901) escaping for ids.
                let ptr = |id: &Value| id.as_str().unwrap_or("").replace('~', "~0").replace('/', "~1");
                let (path, value) = match name {
                    "today" => ("/today".to_string(), v.clone()),
                    "nav" | "keys" | "command" | "voice" | "voice_audio" | "voice_start" => {
                        ("/view".to_string(), json!(st.view_state().ok()))
                    }
                    "mic" => ("/mic".to_string(), v.clone()),
                    "undo" | "redo" => (format!("/{name}"), v.clone()),
                    "pack_rules" => ("/pack_rules".to_string(), v.clone()),
                    "pack_save" => (format!("/packs/{}", ptr(&v["key"])), v.clone()),
                    "claim_fix" => {
                        (format!("/claims/{}", ptr(&v["id"])), json!({"status": "superseded", "by": v["new_id"]}))
                    }
                    _ => (format!("/claims/{}", ptr(&v["id"])), json!({"status": v["status"]})),
                };
                ev.push(json!({"type": "STATE_DELTA", "delta": [{"op": "add", "path": path, "value": value}]}));
            }
            ev.push(json!({"type": "RUN_FINISHED", "threadId": run_id, "runId": run_id, "result": v}));
        }
        Err(e) => ev.push(json!({"type": "RUN_ERROR", "message": e, "code": "operation_failed"})),
    }
    (r, ev)
}

/// The operation table as data (used by MCP tools/list, ACP available commands, and `kanithanj-state <db> ops`).
pub fn describe() -> Value {
    Value::Array(
        OPS.iter()
            .map(|o| {
                json!({"name": o.name, "title": o.title, "description": o.description, "effect": o.effect.as_str(),
                "idempotent": o.idempotent, "input": (o.input)()})
            })
            .collect(),
    )
}
