//! Consent and activity: what the app may do on its own, and a readable record of what changed.
//!
//! Work he starts with a tap always runs. Work the app would do on its own (build today's list at launch, ask job
//! sites whether postings are still open, take in a new pull) runs only while he allows it:
//! `off` (nothing on its own) -> `session` (`start`: until `stop` or the app's next start) -> `trusted`
//! (`enable`: every start, until the next version). A new version is `off` again until he says otherwise.
//! Consent changes are kept in their own history, never in the undo log, so they never block undoing his changes.
use crate::store::{now, Store};
use serde_json::{json, Value};

/// The version consent is kept for: the crate version, plus a build id when the build sets one
/// (KANITHANJ_BUILD_ID). Releases must bump one of them, or "until the next version" never ends.
pub fn version() -> String {
    match option_env!("KANITHANJ_BUILD_ID") {
        Some(b) if !b.is_empty() => format!("{}+{b}", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}
const KEY: &str = "consent";
const HISTORY: &str = "consent.history";

impl Store {
    /// Where consent stands for this session (`session` names the running app instance, e.g. its start id).
    pub fn consent(&self, session: Option<&str>) -> Result<Value, String> {
        let saved: Value = self.pref_value(KEY)?.unwrap_or(json!({"mode": "off"}));
        let mode = saved["mode"].as_str().unwrap_or("off");
        let state = match mode {
            "trusted" if saved["version"].as_str() == Some(version().as_str()) => "trusted",
            "session" if session.is_some() && saved["session"].as_str() == session => "session",
            _ => "off",
        };
        let v = version();
        Ok(json!({"state": state, "version": v, "since": saved["at"],
        "said": match state {
            "trusted" => format!("On every start until the next version ({v})."),
            "session" => "On for this session. It stops when you say stop or the app starts again.".to_string(),
            _ => if mode == "trusted" { "Off: a new version is running. Turn it on again if you still want it.".to_string() } else { "Off: the app only does what you tap.".to_string() },
        }}))
    }

    /// start (needs a session) | stop | enable | disable. Every change is kept in the consent history.
    pub fn consent_set(&mut self, how: &str, session: Option<&str>) -> Result<Value, String> {
        let at = now();
        let saved = match how {
            "start" => {
                json!({"mode": "session", "session": session.ok_or("start needs a session (the running app's id)")?, "at": at})
            }
            "enable" => json!({"mode": "trusted", "version": version(), "at": at}),
            "stop" | "disable" => json!({"mode": "off", "at": at}),
            _ => return Err("mode must be start, stop, enable or disable".into()),
        };
        self.set_pref(KEY, &saved.to_string())?;
        let mut h: Vec<Value> = self.pref_value(HISTORY)?.and_then(|v| v.as_array().cloned()).unwrap_or_default();
        h.push(json!({"at": at, "how": how, "version": version()}));
        let keep = h.len().saturating_sub(100);
        self.set_pref(HISTORY, &Value::Array(h.split_off(keep)).to_string())?;
        self.consent(session)
    }

    /// The newest first, from the core's own records, as three lists each in its recorded order (deterministic):
    /// his changes with undo state (`changes`), every fact's status change (`statuses`), consent changes
    /// (`consent`). A reader merges them by `at` for one timeline. Read only.
    pub fn activity(&self, n: usize) -> Result<Value, String> {
        let mut changes: Vec<Value> = vec![];
        let mut st = self
            .conn
            .prepare("SELECT seq, action, undone, at FROM action_log ORDER BY seq DESC LIMIT ?1")
            .map_err(|x| x.to_string())?;
        let rows = st
            .query_map([n as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
            })
            .map_err(|x| x.to_string())?;
        for r in rows {
            let (seq, action, undone, at) = r.map_err(|x| x.to_string())?;
            let a: Value = serde_json::from_str(&action).unwrap_or(json!({}));
            changes.push(json!({"at": at, "seq": seq, "op": a["op"], "args": a["args"],
                "state": match undone { 0 => "done", 1 => "undone", _ => "replaced" }}));
        }
        let mut st = self
            .conn
            .prepare(
                "SELECT instance, event, before, after, device, at FROM transition_log ORDER BY rowid DESC LIMIT ?1",
            )
            .map_err(|x| x.to_string())?;
        let statuses = st
            .query_map([n as i64], |r| {
                Ok(json!({"at": r.get::<_, String>(5)?, "instance": r.get::<_, String>(0)?, "event": r.get::<_, String>(1)?,
                    "before": r.get::<_, String>(2)?, "after": r.get::<_, String>(3)?, "device": r.get::<_, String>(4)?}))
            })
            .map_err(|x| x.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|x| x.to_string())?;
        let mut consent = self.pref_value(HISTORY)?.and_then(|v| v.as_array().cloned()).unwrap_or_default();
        consent.reverse();
        consent.truncate(n);
        Ok(json!({"changes": changes, "statuses": statuses, "consent": consent}))
    }

    fn pref_value(&self, key: &str) -> Result<Option<Value>, String> {
        use rusqlite::OptionalExtension;
        let s: Option<String> = self
            .conn
            .query_row("SELECT value FROM pref WHERE key=?1", [key], |r| r.get(0))
            .optional()
            .map_err(|x| x.to_string())?;
        Ok(s.and_then(|x| serde_json::from_str(&x).ok()))
    }
}
