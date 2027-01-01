//! CCM command layer (session 6): Command, Count, Motion, after "Wonderful vi". Thin clients send key sequences
//! (`5j`, `gq`, `y`, `<C-r>`) or command strings (`:verify <id>`); the core parses them with one grammar, maps
//! every complete command to exactly one operation-table call, runs it, and returns the view to render.
//!
//! Grammar (normal mode):
//!   command := [count] motion | goto | verb | mode | ex
//!   count   := [1-9][0-9]*              ; counts work only on motions (plan §8)
//!   motion  := j | k | <Down> | <Up> | gg | G      ; [n]G / [n]gg go to line n
//!   goto    := gt | gp | gq             ; Today, Profile, Queue
//!   verb    := y | n | o | e | Enter | l | h | <Esc> | w | u | <C-r> | . | R | ?
//!   mode    := / text <Enter> | : ex <Enter>       ; <Esc> cancels, <BS> deletes
//! `y`/`n` mean yes/no (verify/reject) on claims; `y` on a Today card verifies the first skill it shows as
//! "needs your yes". Nothing here submits an application, and `o` on a posting only
//! returns its URL for the client to open.
use crate::api;
use crate::store::{e, now, Store};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const SCREENS: [&str; 3] = ["today", "queue", "profile"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub screen: String,
    pub cursor: usize,
    /// normal | search | cmdline
    pub mode: String,
    /// keys typed but not yet a complete command (a count, `g`, or the search / command-line text)
    pub pending: String,
    pub query: String,
    pub open: bool,
    pub why: bool,
    /// the keys of the last repeatable verb, for `.`
    pub last: Option<String>,
    pub history: Vec<String>,
    pub message: Option<String>,
    /// The same outcome in plain words for tap clients: `{text, undo}`. `undo` is true only when undo would work.
    pub notice: Option<Value>,
    /// A risky command waiting for yes (y / Enter / "yes") or no (n / Esc / "no"). Survives restarts, unapplied.
    pub readback: Option<Value>,
}

impl Default for View {
    fn default() -> Self {
        View {
            screen: "today".into(),
            cursor: 0,
            mode: "normal".into(),
            pending: String::new(),
            query: String::new(),
            open: false,
            why: false,
            last: None,
            history: vec![],
            message: None,
            notice: None,
            readback: None,
        }
    }
}

/// One row the cursor can sit on.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub kind: &'static str,
    pub id: String,
    pub label: String,
    pub status: Option<String>,
    pub url: Option<String>,
    pub row: Value,
}

/// Split a key string into tokens: `<...>` names (`<Enter>`, `<Esc>`, `<C-r>`, `<Down>`, `<BS>`, `<lt>`) or single chars.
pub fn tokens(keys: &str) -> Vec<String> {
    let mut out = vec![];
    let mut it = keys.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c == '<' {
            if let Some(j) = keys[i..].find('>') {
                let name = &keys[i..i + j + 1];
                if name.len() > 2 && !name[1..name.len() - 1].contains(['<', ' ']) {
                    out.push(if name == "<lt>" { "<".into() } else { name.to_string() });
                    while it.peek().is_some_and(|(k, _)| *k <= i + j) {
                        it.next();
                    }
                    continue;
                }
            }
        }
        out.push(c.to_string());
    }
    out
}

/// What the parser sees: the view and the focused item.
pub struct Ctx<'a> {
    pub view: &'a View,
    pub focused: Option<&'a Item>,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// More keys are needed (kept as pending).
    Need,
    /// A complete command: one operation-table call.
    Call { keys: String, op: &'static str, args: Value },
    /// `.`: repeat the last verb.
    Repeat,
    /// Text typed into the search or command line (not a command).
    Text(String),
    /// Not a command here; the reason is shown.
    Bad { keys: String, reason: String },
}

fn call(keys: &[String], op: &'static str, args: Value) -> Step {
    Step::Call { keys: keys.concat(), op, args }
}
fn bad(keys: &[String], reason: &str) -> Step {
    Step::Bad { keys: keys.concat(), reason: reason.into() }
}

/// Parse one command from the front of `toks`. Returns the step and how many tokens it used.
pub fn parse_one(toks: &[String], ctx: &Ctx) -> (Step, usize) {
    if toks.is_empty() {
        return (Step::Need, 0);
    }
    let v = ctx.view;
    if v.mode != "normal" {
        let t = toks[0].as_str();
        let typed = &v.pending;
        let step = match (v.mode.as_str(), t) {
            ("search", "<Enter>") => call(&toks[..1], "nav", json!({"query": typed, "mode": "normal"})),
            ("search", "<Esc>") => call(&toks[..1], "nav", json!({"query": "", "mode": "normal"})),
            ("cmdline", "<Esc>") => call(&toks[..1], "nav", json!({"mode": "normal"})),
            ("cmdline", "<Enter>") => match parse_ex(typed, ctx) {
                Ok((op, args)) => Step::Call { keys: format!(":{typed}<Enter>"), op, args },
                Err(r) => Step::Bad { keys: format!(":{typed}<Enter>"), reason: r },
            },
            (_, "<BS>") => Step::Text(typed.chars().take(typed.chars().count().saturating_sub(1)).collect()),
            (_, t) if t.chars().count() == 1 => Step::Text(format!("{typed}{t}")),
            (_, "<Space>") => Step::Text(format!("{typed} ")),
            _ => bad(&toks[..1], "not a text key"),
        };
        return (step, 1);
    }
    // [count]
    let mut i = 0;
    while i < toks.len()
        && toks[i].len() == 1
        && toks[i].chars().all(|c| c.is_ascii_digit())
        && !(i == 0 && toks[i] == "0")
    {
        i += 1;
    }
    let count: Option<usize> = (i > 0).then(|| toks[..i].concat().parse().unwrap_or(usize::MAX));
    let Some(t) = toks.get(i).map(String::as_str) else { return (Step::Need, 0) };
    let used = i + 1;
    let k = &toks[..used];
    let n = count.unwrap_or(1);
    let motion = |s: Step| (s, used);
    match t {
        "j" | "<Down>" => return motion(call(k, "nav", json!({"motion": "down", "count": n}))),
        "k" | "<Up>" => return motion(call(k, "nav", json!({"motion": "up", "count": n}))),
        "G" => {
            return motion(match count {
                Some(c) => call(k, "nav", json!({"motion": "line", "line": c})),
                None => call(k, "nav", json!({"motion": "bottom"})),
            })
        }
        "g" => {
            let Some(t2) = toks.get(used).map(String::as_str) else { return (Step::Need, 0) };
            let k2 = &toks[..used + 1];
            let s = match (t2, count) {
                ("g", Some(c)) => call(k2, "nav", json!({"motion": "line", "line": c})),
                ("g", None) => call(k2, "nav", json!({"motion": "top"})),
                (_, Some(_)) => bad(k2, "counts work only on moves"),
                ("t", _) => call(k2, "nav", json!({"screen": "today"})),
                ("q", _) => call(k2, "nav", json!({"screen": "queue"})),
                ("p", _) => call(k2, "nav", json!({"screen": "profile"})),
                _ => bad(k2, "unknown g command (gg, gt, gq, gp)"),
            };
            return (s, used + 1);
        }
        _ => {}
    }
    if count.is_some() {
        return (bad(k, "counts work only on moves"), used);
    }
    let claim = ctx.focused.filter(|f| f.kind == "claim");
    let posting = ctx.focused.filter(|f| f.kind == "posting");
    let need = |what: &str| bad(k, &format!("no {what} under the cursor"));
    let s = match t {
        "<Enter>" | "l" => match ctx.focused {
            Some(_) => call(k, "nav", json!({"open": true})),
            None => need("item"),
        },
        "h" | "<Esc>" => {
            if v.open {
                call(k, "nav", json!({"open": false}))
            } else {
                call(k, "nav", json!({"back": true}))
            }
        }
        "w" => match posting {
            Some(_) => call(k, "nav", json!({"why": !v.why})),
            None => need("posting"),
        },
        // On a posting card, `y` is your yes to the first found-but-unconfirmed skill it shows (one claim per key).
        "y" => match (claim, posting) {
            (Some(c), _) => call(k, "claim_verify", json!({"id": c.id})),
            (_, Some(p)) => match p.row["match"]["unconfirmed"][0]["claim"].as_str() {
                Some(id) => call(k, "claim_verify", json!({"id": id})),
                None => bad(k, "nothing on this card needs your yes"),
            },
            _ => need("claim"),
        },
        "n" => match claim {
            Some(c) => call(k, "claim_reject", json!({"id": c.id})),
            None => need("claim"),
        },
        "o" => match (claim, posting) {
            (Some(c), _) => call(k, "claim_reopen", json!({"id": c.id})),
            (_, Some(_)) => call(k, "nav", json!({"url": true})),
            _ => need("item"),
        },
        "e" => match claim {
            Some(c) => call(k, "nav", json!({"mode": "cmdline", "text": format!("fix {} ", c.id)})),
            None => need("claim"),
        },
        "u" => call(k, "undo", json!({})),
        "<C-r>" => call(k, "redo", json!({})),
        "." => Step::Repeat,
        "R" => call(k, "today", json!({})),
        "/" => call(k, "nav", json!({"mode": "search"})),
        ":" => call(k, "nav", json!({"mode": "cmdline"})),
        "?" => call(k, "nav", json!({"help": true})),
        _ => bad(k, &format!("{t} is not a command")),
    };
    (s, used)
}

/// `:` commands. Each is one operation-table call. A missing id means the claim under the cursor.
pub fn parse_ex(text: &str, ctx: &Ctx) -> Result<(&'static str, Value), String> {
    let mut w = text.split_whitespace();
    let cmd = w.next().ok_or("empty command")?;
    let rest: Vec<&str> = w.collect();
    let focused_claim = || {
        ctx.focused
            .filter(|f| f.kind == "claim")
            .map(|f| f.id.clone())
            .ok_or("no claim under the cursor; give an id".to_string())
    };
    let id = |r: &[&str]| r.first().map(|s| s.to_string()).map_or_else(focused_claim, Ok);
    Ok(match cmd {
        "today" => ("today", rest.first().map_or(json!({}), |d| json!({"date": d}))),
        "refresh" => ("today", json!({})),
        "verify" => ("claim_verify", json!({"id": id(&rest)?})),
        // One skill, every copy of it (the name may have spaces: "Design systems").
        "verify-skill" if !rest.is_empty() => ("skill_verify", json!({"skill": rest.join(" ")})),
        "verify-role" if rest.len() == 1 => ("role_verify", json!({"subject": rest[0]})),
        // One yes for a list he read: `:verify-all <id> <id> ...`.
        "verify-all" if !rest.is_empty() => ("claims_verify", json!({"ids": rest})),
        "reject" => ("claim_reject", json!({"id": id(&rest)?})),
        "reopen" => ("claim_reopen", json!({"id": id(&rest)?})),
        "fix" => {
            let (i, v) = rest.split_first().ok_or("usage: :fix <id> <value>")?;
            if v.is_empty() {
                return Err("usage: :fix <id> <value>".into());
            }
            ("claim_fix", json!({"id": i, "value": v.join(" ")}))
        }
        "match" => (
            "match",
            json!({"posting_id": rest.first().and_then(|s| s.parse::<i64>().ok()).ok_or("usage: :match <posting-id>")?}),
        ),
        "undo" | "u" => ("undo", json!({})),
        "redo" => ("redo", json!({})),
        "filters" | "postings" | "profile" | "export" | "view" => (api::op(cmd).unwrap().name, json!({})),
        "listen" | "ptt" | "mute" => {
            ("mic", json!({"state": match cmd { "listen" => "listening", "ptt" => "ptt", _ => "muted" }}))
        }
        "goto" | "g" => (
            "nav",
            json!({"screen": rest.first().filter(|s| SCREENS.contains(s)).ok_or("usage: :goto today|queue|profile")?}),
        ),
        _ => return Err(format!(":{cmd} is not a command")),
    })
}

// ---------- persisted view ----------

impl Store {
    pub fn view_state(&self) -> Result<View, String> {
        let s: Option<String> = self
            .conn
            .query_row("SELECT value FROM view_state WHERE id='main'", [], |r| r.get(0))
            .optional()
            .map_err(e)?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save_view(&mut self, v: &View) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO view_state(id,value,updated_at) VALUES('main',?1,?2) ON CONFLICT(id) DO UPDATE SET value=?1, updated_at=?2",
                rusqlite::params![serde_json::to_string(v).map_err(e)?, now()],
            )
            .map_err(e)?;
        Ok(())
    }

    /// The rows of the current screen, after the search query.
    pub fn items(&self, v: &View) -> Result<Vec<Item>, String> {
        let q = v.query.to_lowercase();
        let keep = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
        let mut out = vec![];
        if v.screen == "today" {
            for r in &self.live_today_rows()? {
                let label = format!(
                    "{} · {} · {}",
                    r["title"].as_str().unwrap_or(""),
                    r["company"].as_str().unwrap_or(""),
                    r["location"].as_str().unwrap_or("")
                );
                if keep(&label) {
                    out.push(Item {
                        kind: "posting",
                        id: r["id"].to_string(),
                        label,
                        status: None,
                        url: r["url"].as_str().map(str::to_string),
                        row: r.clone(),
                    });
                }
            }
        } else {
            let p = self.profile_view()?;
            for ent in p["entities"].as_array().into_iter().flatten() {
                for c in ent["claims"].as_array().into_iter().flatten() {
                    let status = c["status"].as_str().unwrap_or("").to_string();
                    if v.screen == "queue" && status != "check" {
                        continue;
                    }
                    let label = format!("{} = {}", c["id"].as_str().unwrap_or(""), c["value"].as_str().unwrap_or(""));
                    if keep(&label) {
                        out.push(Item {
                            kind: "claim",
                            id: c["id"].as_str().unwrap_or("").into(),
                            label,
                            status: Some(status),
                            url: None,
                            row: c.clone(),
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Everything a thin client needs to draw the screen.
    pub fn render(&self) -> Result<Value, String> {
        let v = self.view_state()?;
        let items = self.items(&v)?;
        let focused = items.get(v.cursor.min(items.len().saturating_sub(1)));
        let meta = if v.screen == "today" {
            self.last_today()?.filter(|t| !t.is_null()).map(|mut t| {
                t.as_object_mut().map(|o| o.remove("rows"));
                t
            })
        } else {
            None
        };
        let vs = self.voice_state()?;
        Ok(json!({"view": v, "meta": meta, "count": items.len(), "items": items, "focused": focused,
            "detail": if v.open { focused.map(|f| f.row.clone()) } else { None },
            "voice": {"mic": vs["mic"], "note": vs["note"]}}))
    }

    /// The `nav` operation: moves, screens, open/back, why, modes and search. View state only.
    pub fn nav(&mut self, a: &Value) -> Result<Value, String> {
        let mut v = self.view_state()?;
        let len = self.items(&v)?.len();
        let last = len.saturating_sub(1);
        let mut out = json!({});
        v.message = None;
        v.notice = None;
        if let Some(m) = a["motion"].as_str() {
            let n = a["count"].as_u64().unwrap_or(1) as usize;
            v.cursor = match m {
                "down" => v.cursor.saturating_add(n).min(last),
                "up" => v.cursor.saturating_sub(n),
                "top" => 0,
                "bottom" => last,
                "line" => (a["line"].as_u64().unwrap_or(1) as usize).saturating_sub(1).min(last),
                _ => return Err(format!("unknown motion {m}")),
            };
        }
        if let Some(s) = a["screen"].as_str() {
            if !SCREENS.contains(&s) {
                return Err(format!("unknown screen {s}"));
            }
            if s != v.screen {
                v.history.push(v.screen.clone());
                v.screen = s.into();
                v.cursor = 0;
                v.open = false;
                v.why = false;
                v.query.clear();
            }
        }
        if a["back"] == true {
            if let Some(s) = v.history.pop() {
                v.screen = s;
                v.cursor = 0;
                v.query.clear();
            }
            v.open = false;
            v.why = false;
        }
        if let Some(o) = a["open"].as_bool() {
            if o && len == 0 {
                return Err("nothing to open".into());
            }
            v.open = o;
            if !o {
                v.why = false;
            }
        }
        if let Some(w) = a["why"].as_bool() {
            v.why = w;
            v.open = v.open || w;
        }
        if a["url"] == true {
            let items = self.items(&v)?;
            let url = items.get(v.cursor).and_then(|i| i.url.clone()).ok_or("no posting URL under the cursor")?;
            // The core never opens anything: the client opens the URL. Nothing is submitted.
            out = json!({"open_url": url});
        }
        if let Some(m) = a["mode"].as_str() {
            if !["normal", "search", "cmdline"].contains(&m) {
                return Err(format!("unknown mode {m}"));
            }
            v.mode = m.into();
            v.pending = a["text"].as_str().unwrap_or("").into();
        }
        if let Some(q) = a["query"].as_str() {
            v.query = q.into();
            v.cursor = 0;
            v.pending.clear();
        }
        if a["help"] == true {
            v.message = Some("j/k move (5j), gg/G top/bottom, gt/gq/gp screens, Enter open, h back, w why, y verify (on a Today card: yes to the next found skill), n reject, o reopen or open URL, e fix, u undo, Ctrl-r redo, . repeat, / search, : command, R refresh".into());
        }
        let len = self.items(&v)?.len();
        v.cursor = v.cursor.min(len.saturating_sub(1));
        self.save_view(&v)?;
        Ok(out)
    }

    /// Run a key sequence through the grammar. Each complete command is one operation-table call (through
    /// `api::call`, so it is logged for undo like any other call); incomplete keys stay pending.
    pub fn keys(&mut self, keys: &str) -> Result<Value, String> {
        self.keys_as(keys, "keys")
    }

    /// As `keys`, from a named input (`keys` or `voice`). Risky commands for that input wait for a readback.
    pub fn keys_as(&mut self, keys: &str, source: &str) -> Result<Value, String> {
        let mut applied = vec![];
        let mut said: Option<String> = None;
        let mut queue: Vec<String> = {
            let v = self.view_state()?;
            let mut q = if v.mode == "normal" { tokens(&v.pending) } else { vec![] };
            q.extend(tokens(keys));
            if v.mode == "normal" && !v.pending.is_empty() {
                let mut v = v;
                v.pending.clear();
                self.save_view(&v)?;
            }
            q
        };
        while !queue.is_empty() {
            let v = self.view_state()?;
            // A pending readback takes the next key: y / Enter confirm, n / Esc cancel, anything else cancels it.
            if let (Some(rb), "normal") = (v.readback.clone(), v.mode.as_str()) {
                let mut v = v;
                v.readback = None;
                let t = queue[0].as_str();
                let (op, args) = (rb["op"].as_str().unwrap_or("").to_string(), rb["args"].clone());
                if t == "y" || t == "<Enter>" {
                    self.save_view(&v)?;
                    let r = api::call(self, &op, &args);
                    let mut v = self.view_state()?;
                    v.message = Some(match &r {
                        Ok(x) => format!("{op}: {}{}", short(x), after(&op)),
                        Err(e) => e.clone(),
                    });
                    v.notice = Some(self.notice(&op, &args, &r));
                    said = v.message.clone();
                    self.save_view(&v)?;
                    applied.push(match r {
                        Ok(x) => json!({"keys": t, "confirms": rb["keys"], "op": op, "args": args, "result": x}),
                        Err(e) => json!({"keys": t, "confirms": rb["keys"], "op": op, "args": args, "error": e}),
                    });
                    queue.remove(0);
                    continue;
                }
                v.message = Some(format!("cancelled: {}", rb["prompt"].as_str().unwrap_or("")));
                v.notice = Some(json!({"text": "Nothing was changed.", "undo": false}));
                said = v.message.clone();
                self.save_view(&v)?;
                applied.push(json!({"keys": t, "cancels": rb["keys"]}));
                if t == "n" || t == "<Esc>" {
                    queue.remove(0);
                }
                continue;
            }
            let items = self.items(&v)?;
            let ctx = Ctx { view: &v, focused: items.get(v.cursor), len: items.len() };
            let (step, used) = parse_one(&queue, &ctx);
            match step {
                Step::Need => {
                    let mut v = v;
                    v.pending = queue.concat();
                    self.save_view(&v)?;
                    break;
                }
                Step::Text(t) => {
                    let mut v = v;
                    v.pending = t;
                    self.save_view(&v)?;
                }
                Step::Bad { keys, reason } => {
                    let mut v = v;
                    v.message = Some(reason.clone());
                    v.notice = Some(json!({"text": reason, "undo": false}));
                    if v.mode == "cmdline" {
                        v.mode = "normal".into();
                        v.pending.clear();
                    }
                    self.save_view(&v)?;
                    applied.push(json!({"keys": keys, "error": reason}));
                }
                Step::Repeat => match v.last.clone() {
                    Some(last) => {
                        queue.splice(0..used, tokens(&last));
                        continue;
                    }
                    None => applied.push(json!({"keys": ".", "error": "nothing to repeat"})),
                },
                Step::Call { keys, op, args } if risky(op, source) => {
                    let mut v = v;
                    let prompt = readback_prompt(op, &args);
                    let question = self.question(op, &args);
                    if v.mode == "cmdline" && keys.starts_with(':') {
                        v.mode = "normal".into();
                        v.pending.clear();
                    }
                    v.readback = Some(json!({"keys": keys, "op": op, "args": args, "source": source, "prompt": prompt,
                        "question": question}));
                    v.message = Some(prompt.clone());
                    v.notice = None;
                    said = v.message.clone();
                    if !keys.starts_with(':') {
                        v.last = Some(keys.clone());
                    }
                    self.save_view(&v)?;
                    applied.push(json!({"keys": keys, "op": op, "args": args, "readback": prompt}));
                }
                Step::Call { keys, op, args } => {
                    let r = api::call(self, op, &args);
                    let mut v = self.view_state()?;
                    // An ex command (`:...<Enter>`) returns to normal mode; the bare `:` key opens cmdline.
                    if v.mode == "cmdline" && keys.starts_with(':') && keys.ends_with("<Enter>") {
                        v.mode = "normal".into();
                        v.pending.clear();
                    }
                    if ["claim_verify", "claim_reject", "claim_reopen"].contains(&op) && !keys.starts_with(':') {
                        v.last = Some(keys.clone());
                    }
                    v.message = match &r {
                        Ok(_) if op == "nav" => v.message.clone().or(said.clone()),
                        Ok(x) => Some(format!("{op}: {}{}", short(x), after(op))),
                        Err(e) => Some(e.clone()),
                    };
                    if op != "nav" || r.is_err() {
                        v.notice = Some(self.notice(op, &args, &r));
                    }
                    if op != "nav" || r.is_err() {
                        said = v.message.clone();
                    }
                    self.save_view(&v)?;
                    applied.push(match r {
                        Ok(x) => json!({"keys": keys, "op": op, "args": args, "result": x}),
                        Err(e) => json!({"keys": keys, "op": op, "args": args, "error": e}),
                    });
                }
            }
            queue.drain(..used.min(queue.len()));
        }
        Ok(json!({"applied": applied, "screen": self.render()?}))
    }

    /// A command string: `:ex command`, or anything else as keys.
    pub fn command(&mut self, text: &str) -> Result<Value, String> {
        self.command_as(text, "keys")
    }

    /// As `command`, from a named input (`keys` or `voice`).
    pub fn command_as(&mut self, text: &str, source: &str) -> Result<Value, String> {
        match text.strip_prefix(':') {
            Some(ex) => {
                let mut v = self.view_state()?;
                v.mode = "cmdline".into();
                v.pending = ex.trim().into();
                self.save_view(&v)?;
                self.keys_as("<Enter>", source)
            }
            None => self.keys_as(text, source),
        }
    }

    /// Dry run: how the keys would map to operation calls from the current view (nothing runs).
    pub fn parse_keys(&self, keys: &str) -> Result<Value, String> {
        let v = self.view_state()?;
        let items = self.items(&v)?;
        let ctx = Ctx { view: &v, focused: items.get(v.cursor), len: items.len() };
        let toks = tokens(keys);
        let mut i = 0;
        let mut out = vec![];
        while i < toks.len() {
            let (s, used) = parse_one(&toks[i..], &ctx);
            out.push(match s {
                Step::Call { keys, op, args } => json!({"keys": keys, "op": op, "args": args}),
                Step::Bad { keys, reason } => json!({"keys": keys, "error": reason}),
                Step::Repeat => json!({"keys": ".", "repeat": v.last}),
                Step::Text(t) => json!({"text": t}),
                Step::Need => json!({"pending": toks[i..].concat()}),
            });
            if used == 0 {
                break;
            }
            i += used;
        }
        Ok(Value::Array(out))
    }
}

/// Tier 2 (plan §9): reject and fix always read back; by voice, verify and reopen do too.
pub fn risky(op: &str, source: &str) -> bool {
    matches!(op, "claim_reject" | "claim_fix") || (source == "voice" && matches!(op, "claim_verify" | "claim_reopen"))
}

pub fn readback_prompt(op: &str, args: &Value) -> String {
    let id = args["id"].as_str().unwrap_or("");
    let what = match op {
        "claim_reject" => format!("Reject {id}? Rejected is final"),
        "claim_fix" => format!("Set {id} to “{}”? The old value is superseded", args["value"].as_str().unwrap_or("")),
        "claim_verify" => format!("Verify {id}?"),
        "claim_reopen" => format!("Reopen {id}?"),
        _ => format!("Run {op}?"),
    };
    format!("{what} · y or Enter: yes · n or Esc: no")
}

/// What a key client can do next, said truthfully: reject and fix are final, so nothing undoes them.
fn after(op: &str) -> &'static str {
    match op {
        "claim_reject" | "claim_fix" => " · final, cannot be undone",
        "undo" => " · Ctrl-r redoes",
        _ => " · u undoes",
    }
}

impl Store {
    /// The value of a claim, for plain-word questions and notices; the id when it is not found.
    fn claim_value(&self, id: &str) -> String {
        let p = self.profile_view().unwrap_or(Value::Null);
        p["entities"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|ent| ent["claims"].as_array().into_iter().flatten())
            .find(|c| c["id"] == id)
            .and_then(|c| c["value"].as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or(id)
            .to_string()
    }

    /// The readback as a plain question for tap clients: the fact by its value, never by its id, and no key names.
    pub fn question(&self, op: &str, args: &Value) -> String {
        let v = self.claim_value(args["id"].as_str().unwrap_or(""));
        match op {
            "claim_reject" => format!("Mark “{v}” as not true? This is final. It cannot be undone."),
            "claim_fix" => format!(
                "Change “{v}” to “{}”? The old wording is kept as replaced. This is final. It cannot be undone.",
                args["value"].as_str().unwrap_or("")
            ),
            "claim_verify" => format!("Confirm “{v}” as true?"),
            "claim_reopen" => format!("Move “{v}” back to the facts to check?"),
            _ => format!("Run {op}?"),
        }
    }

    /// The outcome of one call in plain words. `undo` is true only when undo would bring the change back.
    fn notice(&self, op: &str, args: &Value, r: &Result<Value, String>) -> Value {
        let v = || self.claim_value(args["id"].as_str().unwrap_or(""));
        let (text, undo) = match (op, r) {
            (_, Err(e)) => (e.clone(), false),
            ("claim_verify", _) => (format!("Confirmed “{}”.", v()), true),
            ("claim_reopen", _) => (format!("Moved “{}” back to the facts to check.", v()), true),
            ("claims_verify", Ok(x)) => {
                let n = x["count"].as_u64().unwrap_or(0);
                (
                    format!("Confirmed {} {}. Your scores count them now.", n, if n == 1 { "fact" } else { "facts" }),
                    true,
                )
            }
            ("role_verify", Ok(x)) => {
                let n = x["count"].as_u64().unwrap_or(0);
                (format!("Confirmed the role ({} {}).", n, if n == 1 { "fact" } else { "facts" }), true)
            }
            ("skill_verify", Ok(x)) => {
                let n = x["count"].as_u64().unwrap_or(0);
                (
                    format!(
                        "Confirmed {} ({} {}).",
                        x["skill"].as_str().unwrap_or(""),
                        n,
                        if n == 1 { "place" } else { "places" }
                    ),
                    true,
                )
            }
            ("claim_reject", _) => (format!("Marked “{}” as not true. This is final.", v()), false),
            ("claim_fix", _) => (
                format!(
                    "Saved “{}”. The old wording is kept as replaced. This is final.",
                    args["value"].as_str().unwrap_or("")
                ),
                false,
            ),
            ("today", _) => ("Today's list is rebuilt.".to_string(), true),
            ("undo", _) => ("Undone.".to_string(), false),
            ("redo", _) => ("Done again.".to_string(), true),
            ("mic", Ok(x)) => (format!("Voice: {}.", x["mic"].as_str().unwrap_or("changed")), false),
            (_, Ok(_)) => ("Done.".to_string(), false),
        };
        json!({"text": text, "undo": undo})
    }
}

fn short(v: &Value) -> String {
    let s = match v.get("status") {
        Some(st) => format!("{} {}", v["id"].as_str().unwrap_or(""), st.as_str().unwrap_or("")),
        None => v.to_string(),
    };
    s.chars().take(120).collect()
}
