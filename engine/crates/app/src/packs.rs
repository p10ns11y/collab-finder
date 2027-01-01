//! Packs and outcomes (session 8b, minimal path). A pack is what you paste into an application form: the CV
//! file (hashed, never copied into the database), answers that each name their source, the apply URL and its
//! liveness check. Packs are versioned and append-only; outcomes are an append-only history.
//! Nothing here submits an application: the only outcome the core writes is "ready, awaiting user submit".
use crate::store::{e, now, Store};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const READY: &str = "ready, awaiting user submit";

/// Local answer rules, kept in the store's `pref` table (key `pack.rules`) so personal data never enters git:
/// `{"blocked_numbers": ["<digits>"], "pairs": [{"all": ["a", "b"], "require": "c", "reason": "..."}]}`.
/// A value whose digits contain a blocked number is refused; a value that mentions every `all` term (any case)
/// must also mention `require`.
pub const RULES_KEY: &str = "pack.rules";

pub(crate) const MIGRATION: &str = "CREATE TABLE pack (
       id INTEGER PRIMARY KEY, key TEXT NOT NULL, version INTEGER NOT NULL, company TEXT NOT NULL, title TEXT NOT NULL,
       apply_url TEXT NOT NULL, cv_path TEXT NOT NULL, cv_sha256 TEXT NOT NULL, answers TEXT NOT NULL, liveness TEXT NOT NULL,
       created_at TEXT NOT NULL, UNIQUE(key, version));
     CREATE TABLE outcome (id INTEGER PRIMARY KEY, pack_key TEXT NOT NULL, pack_version INTEGER NOT NULL,
       state TEXT NOT NULL CHECK (state IN ('ready')), label TEXT NOT NULL, at TEXT NOT NULL);
     CREATE TRIGGER pack_no_delete BEFORE DELETE ON pack BEGIN SELECT RAISE(ABORT, 'packs are versioned, never deleted'); END;
     CREATE TRIGGER pack_no_update BEFORE UPDATE ON pack BEGIN SELECT RAISE(ABORT, 'packs are versioned, never edited'); END;
     CREATE TRIGGER outcome_no_delete BEFORE DELETE ON outcome BEGIN SELECT RAISE(ABORT, 'outcomes are history, never deleted'); END;
     CREATE TRIGGER outcome_no_update BEFORE UPDATE ON outcome BEGIN SELECT RAISE(ABORT, 'outcomes are history, never edited'); END;";

fn text<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a[k].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| format!("{k}: non-empty string required"))
}

/// Rules every answer must pass before a pack is saved. Returns the reason for the first failure.
pub fn check_answer(rules: &Value, field: &str, value: &str, source: &str) -> Result<(), String> {
    if source.trim().is_empty() {
        return Err(format!("answer {field}: needs a source (a claim, a document or your own words)"));
    }
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    let blocked = rules["blocked_numbers"].as_array().into_iter().flatten().filter_map(Value::as_str);
    if blocked.into_iter().any(|b| !b.is_empty() && digits.contains(b)) {
        return Err(format!("answer {field}: contains a blocked phone number"));
    }
    let l = value.to_lowercase();
    for p in rules["pairs"].as_array().into_iter().flatten() {
        let all: Vec<String> =
            p["all"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_lowercase).collect();
        let req = p["require"].as_str().unwrap_or("").to_lowercase();
        if !all.is_empty() && all.iter().all(|t| l.contains(t.as_str())) && !l.contains(req.as_str()) {
            return Err(format!(
                "answer {field}: {}",
                p["reason"].as_str().unwrap_or("must also name the required term")
            ));
        }
    }
    Ok(())
}

fn sha256_file(p: &str) -> Result<String, String> {
    let b = std::fs::read(p).map_err(|x| format!("cv_path {p}: {x}"))?;
    Ok(Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect())
}

impl Store {
    /// The local answer rules (an empty object when none are set).
    pub fn pack_rules(&self) -> Result<Value, String> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM pref WHERE key=?1", [RULES_KEY], |r| r.get(0))
            .optional()
            .map_err(e)?;
        Ok(v.and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_else(|| json!({})))
    }

    /// Replace the local answer rules. Returns how many of each are set (never echoes the numbers).
    pub fn set_pack_rules(&mut self, rules: &Value) -> Result<Value, String> {
        if !rules.is_object() {
            return Err("rules: object required".into());
        }
        self.conn
            .execute(
                "INSERT INTO pref(key,value,updated_at) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=?2, updated_at=?3",
                params![RULES_KEY, rules.to_string(), now()],
            )
            .map_err(e)?;
        let n = |k: &str| rules[k].as_array().map_or(0, Vec::len);
        Ok(json!({"blocked_numbers": n("blocked_numbers"), "pairs": n("pairs")}))
    }

    /// Save a new version of a pack and record its outcome as ready. Refuses a posting that is not open.
    pub fn pack_save(&mut self, a: &Value) -> Result<Value, String> {
        let key = text(a, "key")?;
        let (company, title, url, cv) =
            (text(a, "company")?, text(a, "title")?, text(a, "apply_url")?, text(a, "cv_path")?);
        if !url.starts_with("https://") {
            return Err("apply_url: must be https".into());
        }
        let live = &a["liveness"];
        let status = text(live, "status").map_err(|x| format!("liveness.{x}"))?;
        text(live, "evidence").map_err(|x| format!("liveness.{x}"))?;
        text(live, "checked_at").map_err(|x| format!("liveness.{x}"))?;
        if status != "open" {
            return Err(format!("posting is {status}, not open: no pack is made ready"));
        }
        let answers = a["answers"].as_array().filter(|v| !v.is_empty()).ok_or("answers: non-empty array required")?;
        let rules = self.pack_rules()?;
        for x in answers {
            check_answer(&rules, text(x, "field")?, text(x, "value")?, x["source"].as_str().unwrap_or(""))?;
        }
        let sha = sha256_file(cv)?;
        let tx = self.conn.transaction().map_err(e)?;
        let version: i64 =
            tx.query_row("SELECT coalesce(max(version),0)+1 FROM pack WHERE key=?1", [key], |r| r.get(0)).map_err(e)?;
        let at = now();
        tx.execute(
            "INSERT INTO pack(key,version,company,title,apply_url,cv_path,cv_sha256,answers,liveness,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![key, version, company, title, url, cv, sha, a["answers"].to_string(), live.to_string(), at],
        )
        .map_err(e)?;
        tx.execute(
            "INSERT INTO outcome(pack_key,pack_version,state,label,at) VALUES(?1,?2,'ready',?3,?4)",
            params![key, version, READY, at],
        )
        .map_err(e)?;
        tx.commit().map_err(e)?;
        Ok(json!({"key": key, "version": version, "cv_sha256": sha, "outcome": READY}))
    }

    fn pack_row(&self, key: &str) -> Result<Option<Value>, String> {
        self.conn
            .query_row(
                "SELECT version,company,title,apply_url,cv_path,cv_sha256,answers,liveness FROM pack
                 WHERE key=?1 ORDER BY version DESC LIMIT 1",
                [key],
                |r| {
                    Ok(json!({"key": key, "version": r.get::<_, i64>(0)?, "company": r.get::<_, String>(1)?,
                        "title": r.get::<_, String>(2)?, "apply_url": r.get::<_, String>(3)?, "cv_path": r.get::<_, String>(4)?,
                        "cv_sha256": r.get::<_, String>(5)?,
                        "answers": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
                        "liveness": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or(Value::Null)}))
                },
            )
            .optional()
            .map_err(e)
    }

    fn outcome_now(&self, key: &str) -> Result<Value, String> {
        let l: Option<String> = self
            .conn
            .query_row("SELECT label FROM outcome WHERE pack_key=?1 ORDER BY id DESC LIMIT 1", [key], |r| r.get(0))
            .optional()
            .map_err(e)?;
        Ok(json!(l))
    }

    /// One pack (newest version) with its current outcome. The CV file is re-hashed so a changed file shows.
    pub fn pack(&self, key: &str) -> Result<Value, String> {
        let mut p = self.pack_row(key)?.ok_or_else(|| format!("no pack {key}"))?;
        let now_sha = sha256_file(p["cv_path"].as_str().unwrap_or("")).ok();
        p["cv_changed"] = json!(now_sha.as_deref() != p["cv_sha256"].as_str());
        p["outcome"] = self.outcome_now(key)?;
        Ok(p)
    }

    /// Every pack (newest version each), with its outcome, in key order.
    pub fn packs(&self) -> Result<Value, String> {
        let mut s = self.conn.prepare("SELECT DISTINCT key FROM pack ORDER BY key").map_err(e)?;
        let keys: Vec<String> = s.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let mut out = vec![];
        for k in keys {
            let p = self.pack(&k)?;
            out.push(json!({"key": k, "version": p["version"], "company": p["company"], "title": p["title"],
                "apply_url": p["apply_url"], "posting": p["liveness"]["status"], "outcome": p["outcome"]}));
        }
        Ok(Value::Array(out))
    }
}
