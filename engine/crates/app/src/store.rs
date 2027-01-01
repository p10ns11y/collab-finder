//! Local SQLite store: one file, WAL, synchronous=FULL, versioned migrations.
//! Every transition is one SQLite transaction: the transition_log row and the instance snapshot
//! are written together, or neither is.
use crate::chart::{Chart, Snapshot, Step};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Schema migrations, in order. `PRAGMA user_version` records how many have run.
pub const MIGRATIONS: &[&str] = &[
    // 1: graph tables for the slice, statecharts, drafts, actions, housekeeping.
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE source (id TEXT PRIMARY KEY, kind TEXT NOT NULL, sha256 TEXT NOT NULL, added_at TEXT NOT NULL);
     CREATE TABLE claim (
       id TEXT PRIMARY KEY, subject TEXT NOT NULL, predicate TEXT NOT NULL, value TEXT NOT NULL,
       status TEXT NOT NULL CHECK (status IN ('missing','check','verified','rejected','superseded')),
       updated_at TEXT NOT NULL);
     CREATE TABLE evidence (
       id INTEGER PRIMARY KEY, claim_id TEXT NOT NULL REFERENCES claim(id), source_id TEXT NOT NULL REFERENCES source(id),
       locator TEXT NOT NULL, quote TEXT NOT NULL, rule TEXT NOT NULL);
     CREATE TABLE chart_instance (
       id TEXT PRIMARY KEY, chart TEXT NOT NULL, initial TEXT NOT NULL, snapshot TEXT NOT NULL,
       seq INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL);
     CREATE TABLE transition_log (
       instance TEXT NOT NULL REFERENCES chart_instance(id), seq INTEGER NOT NULL, chart TEXT NOT NULL,
       event TEXT NOT NULL, input TEXT NOT NULL, utterance TEXT, guards TEXT NOT NULL,
       before TEXT NOT NULL, after TEXT NOT NULL, patch TEXT NOT NULL, device TEXT NOT NULL, at TEXT NOT NULL,
       PRIMARY KEY (instance, seq));
     CREATE TABLE draft (key TEXT PRIMARY KEY, instance TEXT, value TEXT NOT NULL, version INTEGER NOT NULL, updated_at TEXT NOT NULL);
     CREATE TABLE action_log (
       seq INTEGER PRIMARY KEY AUTOINCREMENT, instance TEXT NOT NULL, action TEXT NOT NULL, inverse TEXT NOT NULL,
       undone INTEGER NOT NULL DEFAULT 0, at TEXT NOT NULL);",
    // 2: profile graph columns (kind, skill tier, correction link) and preferences.
    "ALTER TABLE claim ADD COLUMN kind TEXT NOT NULL DEFAULT 'fact';
     ALTER TABLE claim ADD COLUMN tier TEXT CHECK (tier IN ('proven','declared','implied'));
     ALTER TABLE claim ADD COLUMN replaces TEXT REFERENCES claim(id);
     CREATE INDEX claim_subject ON claim(subject);
     CREATE TABLE pref (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL);",
    // 3: postings (session 3). Closed postings are kept; nothing here is ever deleted.
    "CREATE TABLE posting (
       id INTEGER PRIMARY KEY, url TEXT NOT NULL, url_direct INTEGER NOT NULL DEFAULT 0, ats_id TEXT, fingerprint TEXT NOT NULL,
       company TEXT NOT NULL, title TEXT NOT NULL, location TEXT NOT NULL, description TEXT NOT NULL, parsed TEXT NOT NULL,
       status TEXT NOT NULL CHECK (status IN ('open','closed')), closed_reason TEXT, closed_at TEXT,
       first_seen TEXT NOT NULL, last_seen TEXT NOT NULL);
     CREATE INDEX posting_ats ON posting(ats_id);
     CREATE INDEX posting_fp ON posting(fingerprint);
     CREATE TABLE posting_url (canonical TEXT PRIMARY KEY, url TEXT NOT NULL, posting_id INTEGER NOT NULL REFERENCES posting(id), source TEXT NOT NULL, seen_at TEXT NOT NULL);
     CREATE TABLE link_check (id INTEGER PRIMARY KEY, posting_id INTEGER NOT NULL REFERENCES posting(id), url TEXT NOT NULL, status TEXT NOT NULL, evidence TEXT NOT NULL, checked_at TEXT NOT NULL);
     CREATE TRIGGER posting_no_delete BEFORE DELETE ON posting BEGIN SELECT RAISE(ABORT, 'postings are closed, never deleted'); END;
     CREATE TRIGGER posting_url_no_delete BEFORE DELETE ON posting_url BEGIN SELECT RAISE(ABORT, 'posting URLs are kept, never deleted'); END;
     CREATE TRIGGER link_check_no_delete BEFORE DELETE ON link_check BEGIN SELECT RAISE(ABORT, 'link checks are kept, never deleted'); END;
     CREATE TRIGGER posting_no_reopen BEFORE UPDATE OF status ON posting WHEN OLD.status='closed' AND NEW.status<>'closed'
       BEGIN SELECT RAISE(ABORT, 'closed postings never reopen'); END;",
    // 4: Today (session 4): posted date, and every Today list persisted exactly as shown.
    "ALTER TABLE posting ADD COLUMN posted_at TEXT;
     CREATE TABLE today_run (id INTEGER PRIMARY KEY, as_of TEXT NOT NULL, filters TEXT NOT NULL, list TEXT NOT NULL, created_at TEXT NOT NULL);",
    // 5: command layer (session 6): the view a thin client renders (screen, cursor, mode, pending keys), persisted
    // so every interface and every restart sees the same one. Undo/redo reuse action_log (instance 'core').
    "CREATE TABLE view_state (id TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL);",
    // 6: voice (session 7): every heard utterance with its clauses, the commands they became, the op calls and
    // results. Nothing is written while the mic is muted; audio and raw transcripts never leave the device.
    "CREATE TABLE voice_log (id INTEGER PRIMARY KEY, at TEXT NOT NULL, utterance TEXT NOT NULL, addressed INTEGER NOT NULL,
       start_focus TEXT NOT NULL, steps TEXT NOT NULL, source TEXT NOT NULL);",
    // 7: packs and outcomes (session 8b): versioned packs and an append-only outcome history.
    crate::packs::MIGRATION,
    // 8: typed posting state. Open exactly when closed_reason and closed_at are both null; closed exactly when both
    // are set. Older rows are kept as written (none known to break the rule); only new writes to these columns are checked.
    "CREATE TRIGGER posting_state_insert BEFORE INSERT ON posting
       WHEN (NEW.status='open') <> (NEW.closed_reason IS NULL AND NEW.closed_at IS NULL)
         OR (NEW.status='closed' AND (NEW.closed_reason IS NULL OR NEW.closed_at IS NULL))
       BEGIN SELECT RAISE(ABORT, 'a posting is open exactly when closed_reason and closed_at are both null'); END;
     CREATE TRIGGER posting_state_update BEFORE UPDATE OF status, closed_reason, closed_at ON posting
       WHEN (NEW.status='open') <> (NEW.closed_reason IS NULL AND NEW.closed_at IS NULL)
         OR (NEW.status='closed' AND (NEW.closed_reason IS NULL OR NEW.closed_at IS NULL))
       BEGIN SELECT RAISE(ABORT, 'a posting is open exactly when closed_reason and closed_at are both null'); END;",
];

pub struct Store {
    pub(crate) conn: Connection,
    charts: BTreeMap<String, Chart>,
    device: String,
    was_clean: bool,
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(crate) fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

/// Run pending migrations. Refuses a database written by a newer schema.
pub fn migrate(conn: &mut Connection) -> Result<usize, String> {
    let v: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
    if v > MIGRATIONS.len() {
        return Err(format!(
            "schema {v} is newer than this build ({}); opening read-only is a later session",
            MIGRATIONS.len()
        ));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(v) {
        let tx = conn.transaction().map_err(e)?;
        tx.execute_batch(sql).map_err(e)?;
        tx.pragma_update(None, "user_version", i + 1).map_err(e)?;
        tx.commit().map_err(e)?;
    }
    Ok(MIGRATIONS.len())
}

impl Store {
    /// Open (or create) the store. Reads and clears the clean-shutdown flag.
    pub fn open(path: &Path, device: &str, charts: Vec<Chart>) -> Result<Store, String> {
        let mut conn = Connection::open(path).map_err(e)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(e)?;
        conn.pragma_update(None, "synchronous", "FULL").map_err(e)?;
        conn.pragma_update(None, "foreign_keys", "ON").map_err(e)?;
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(e)?;
        migrate(&mut conn)?;
        let was_clean = conn
            .query_row("SELECT value FROM meta WHERE key='clean_shutdown'", [], |r| r.get::<_, String>(0))
            .optional()
            .map_err(e)?
            .is_none_or(|v| v == "1");
        conn.execute(
            "INSERT INTO meta(key,value) VALUES('clean_shutdown','0') ON CONFLICT(key) DO UPDATE SET value='0'",
            [],
        )
        .map_err(e)?;
        if !was_clean {
            // Start muted after a crash (voice, session 7): the mic stays closed until opened by key.
            conn.execute(
                "UPDATE view_state SET value=json_set(value,'$.mic','muted','$.note','muted after an unclean shutdown; :listen to open the mic')
                 WHERE id='voice' AND json_extract(value,'$.mic')!='muted'",
                [],
            )
            .map_err(e)?;
        }
        let charts = charts.into_iter().map(|c| (c.id.clone(), c)).collect();
        Ok(Store { conn, charts, device: device.to_string(), was_clean })
    }

    /// True when the previous session closed cleanly (or this is a new file). Feeds `cleanShutdown`.
    pub fn was_clean(&self) -> bool {
        self.was_clean
    }

    /// Mark a clean shutdown and close.
    pub fn close(self) -> Result<(), String> {
        self.conn.execute("UPDATE meta SET value='1' WHERE key='clean_shutdown'", []).map_err(e)?;
        self.conn.close().map_err(|(_, x)| e(x))
    }

    pub fn schema_version(&self) -> Result<usize, String> {
        self.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)
    }

    fn chart(&self, id: &str) -> Result<&Chart, String> {
        self.charts.get(id).ok_or_else(|| format!("chart {id} not loaded"))
    }

    /// Create an instance at the chart's initial state, or return the existing one unchanged.
    pub fn ensure(&mut self, instance: &str, chart: &str, context: Value) -> Result<Snapshot, String> {
        if let Some(s) = self.snapshot(instance)? {
            return Ok(s);
        }
        let snap = self.chart(chart)?.initial(context);
        let js = serde_json::to_string(&snap).map_err(e)?;
        self.conn
            .execute(
                "INSERT INTO chart_instance(id,chart,initial,snapshot,seq,updated_at) VALUES(?1,?2,?3,?3,0,?4)",
                params![instance, chart, js, now()],
            )
            .map_err(e)?;
        Ok(snap)
    }

    pub fn snapshot(&self, instance: &str) -> Result<Option<Snapshot>, String> {
        let s: Option<String> = self
            .conn
            .query_row("SELECT snapshot FROM chart_instance WHERE id=?1", [instance], |r| r.get(0))
            .optional()
            .map_err(e)?;
        s.map(|x| serde_json::from_str(&x).map_err(e)).transpose()
    }

    pub fn seq(&self, instance: &str) -> Result<i64, String> {
        self.conn.query_row("SELECT seq FROM chart_instance WHERE id=?1", [instance], |r| r.get(0)).map_err(e)
    }

    /// Send one event. `patch` is merged into the context (top-level keys). The transition and its
    /// persistence happen in one transaction. Unhandled events change nothing and log nothing.
    pub fn send(
        &mut self,
        instance: &str,
        event: &str,
        patch: Value,
        guard: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Option<Step>, String> {
        self.send_with(instance, event, patch, guard, &mut |_, _| Ok(()))
    }

    /// Like `send`, plus `hook` writes related rows (e.g. the claim's status) in the same transaction.
    pub fn send_with(
        &mut self,
        instance: &str,
        event: &str,
        patch: Value,
        guard: &mut dyn FnMut(&str) -> bool,
        hook: &mut dyn FnMut(&rusqlite::Transaction, &Step) -> Result<(), String>,
    ) -> Result<Option<Step>, String> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(e)?;
        let open = OpenChart { charts: &self.charts, device: &self.device, tx: &tx };
        let step = apply_event(&open, instance, event, &patch, guard, hook)?;
        if step.is_some() {
            tx.commit().map_err(e)?;
        }
        Ok(step)
    }

    /// Apply one event to many claims in a single transaction. A claim that cannot take the event is
    /// left out, unless `require_all`, which rolls the whole batch back. Returns the ids whose status
    /// changed, in request order. Nothing is committed when none change.
    pub fn claim_events(&mut self, ids: &[String], event: &str, require_all: bool) -> Result<Vec<String>, String> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(e)?;
        let open = OpenChart { charts: &self.charts, device: &self.device, tx: &tx };
        let mut moved = Vec::new();
        for id in ids {
            let has: i64 =
                tx.query_row("SELECT count(*) FROM evidence WHERE claim_id=?1", [id], |r| r.get(0)).map_err(e)?;
            let instance = format!("claim:{id}");
            let step = apply_event(
                &open,
                &instance,
                event,
                &json!({}),
                &mut |g| match g {
                    "hasEvidence" => has > 0,
                    "notInSubmittedApplication" => true,
                    _ => false,
                },
                &mut |tx, st| {
                    let status = st.after.value[0].trim_start_matches("claim.").to_string();
                    tx.execute("UPDATE claim SET status=?2, updated_at=?3 WHERE id=?1", params![id, status, now()])
                        .map_err(e)?;
                    Ok(())
                },
            )?;
            match step {
                Some(_) => moved.push(id.clone()),
                None if require_all => return Err(format!("{event} not allowed for {id}")),
                None => {}
            }
        }
        if !moved.is_empty() {
            tx.commit().map_err(e)?;
        }
        Ok(moved)
    }

    /// Rebuild an instance from its initial snapshot and the transition log, using the guard results
    /// recorded at the time. Equal to `snapshot()` whenever persistence is sound.
    pub fn replay(&self, instance: &str) -> Result<Snapshot, String> {
        let (chart_id, initial): (String, String) = self
            .conn
            .query_row("SELECT chart, initial FROM chart_instance WHERE id=?1", [instance], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(e)?;
        let chart = self.chart(&chart_id)?;
        let mut snap: Snapshot = serde_json::from_str(&initial).map_err(e)?;
        let mut st = self
            .conn
            .prepare("SELECT seq, event, guards, patch, input FROM transition_log WHERE instance=?1 ORDER BY seq")
            .map_err(e)?;
        let rows = st
            .query_map([instance], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(e)?;
        for (expect, row) in (1..).zip(rows) {
            let (seq, ev, g, p, input) = row.map_err(e)?;
            if seq != expect {
                return Err(format!("{instance}: gap in transition_log at {expect}"));
            }
            if ev == "RESTORE" {
                let input: Value = serde_json::from_str(&input).map_err(e)?;
                for r in input["reset"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    snap = chart.reset_region(&snap, r)?;
                }
                continue;
            }
            let g: BTreeMap<String, bool> = serde_json::from_str(&g).map_err(e)?;
            let mut step = chart
                .send(&snap, &ev, &mut |n| g.get(n).copied().unwrap_or(false))?
                .ok_or_else(|| format!("{instance}: logged event {ev} at {seq} no longer applies"))?;
            merge(&mut step.after.context, &serde_json::from_str(&p).map_err(e)?);
            snap = step.after;
        }
        Ok(snap)
    }

    /// Save a draft (pack edit, half-typed command). Versions count up; nothing is overwritten silently.
    pub fn save_draft(&mut self, key: &str, instance: Option<&str>, value: &str) -> Result<i64, String> {
        self.conn
            .query_row(
                "INSERT INTO draft(key,instance,value,version,updated_at) VALUES(?1,?2,?3,1,?4)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value, instance=excluded.instance,
                   version=draft.version+1, updated_at=excluded.updated_at
                 RETURNING version",
                params![key, instance, value, now()],
                |r| r.get(0),
            )
            .map_err(e)
    }

    pub fn draft(&self, key: &str) -> Result<Option<(String, i64)>, String> {
        self.conn
            .query_row("SELECT value, version FROM draft WHERE key=?1", [key], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(e)
    }

    /// Record an applied action with its inverse, for undo.
    pub fn record_action(&mut self, instance: &str, action: &Value, inverse: &Value) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO action_log(instance,action,inverse,at) VALUES(?1,?2,?3,?4)",
                params![instance, action.to_string(), inverse.to_string(), now()],
            )
            .map_err(e)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Pop the newest not-yet-undone action and return its inverse. Survives restarts.
    pub fn undo(&mut self, instance: &str) -> Result<Option<Value>, String> {
        let tx = self.conn.transaction().map_err(e)?;
        let row: Option<(i64, String)> = tx
            .query_row(
                "SELECT seq, inverse FROM action_log WHERE instance=?1 AND undone=0 ORDER BY seq DESC LIMIT 1",
                [instance],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(e)?;
        let Some((seq, inv)) = row else { return Ok(None) };
        tx.execute("UPDATE action_log SET undone=1 WHERE seq=?1", [seq]).map_err(e)?;
        tx.commit().map_err(e)?;
        serde_json::from_str(&inv).map(Some).map_err(e)
    }

    /// All instances with chart and seq, for status views.
    pub fn instances(&self) -> Result<Vec<(String, String, i64, Snapshot)>, String> {
        let mut st = self.conn.prepare("SELECT id, chart, seq, snapshot FROM chart_instance ORDER BY id").map_err(e)?;
        let rows = st
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
            })
            .map_err(e)?;
        rows.map(|r| {
            let (a, b, c, d) = r.map_err(e)?;
            Ok((a, b, c, serde_json::from_str(&d).map_err(e)?))
        })
        .collect()
    }

    /// Restore an instance after a restart, putting the named regions back to their initial state
    /// (Mode always restarts in `normal`). The reset is persisted as a `RESTORE` log row.
    pub fn restore(&mut self, instance: &str, reset: &[&str]) -> Result<Snapshot, String> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(e)?;
        let (chart_id, snap, seq): (String, String, i64) = tx
            .query_row("SELECT chart, snapshot, seq FROM chart_instance WHERE id=?1", [instance], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(|x| format!("instance {instance}: {x}"))?;
        let chart = self.charts.get(&chart_id).ok_or_else(|| format!("chart {chart_id} not loaded"))?;
        let before: Snapshot = serde_json::from_str(&snap).map_err(e)?;
        let mut after = before.clone();
        for r in reset {
            after = chart.reset_region(&after, r)?;
        }
        if after != before {
            let at = now();
            let js = serde_json::to_string(&after).map_err(e)?;
            tx.execute(
                "INSERT INTO transition_log(instance,seq,chart,event,input,utterance,guards,before,after,patch,device,at)
                 VALUES(?1,?2,?3,'RESTORE',?4,NULL,'{}',?5,?6,'{}',?7,?8)",
                params![
                    instance,
                    seq + 1,
                    chart_id,
                    json!({"type": "RESTORE", "reset": reset}).to_string(),
                    serde_json::to_string(&before.value).map_err(e)?,
                    js,
                    self.device,
                    at
                ],
            )
            .map_err(e)?;
            tx.execute(
                "UPDATE chart_instance SET snapshot=?2, seq=?3, updated_at=?4 WHERE id=?1",
                params![instance, js, seq + 1, at],
            )
            .map_err(e)?;
        }
        tx.commit().map_err(e)?;
        Ok(after)
    }
}

/// The charts, device and open transaction a batch of events writes through.
struct OpenChart<'a> {
    charts: &'a BTreeMap<String, Chart>,
    device: &'a str,
    tx: &'a rusqlite::Transaction<'a>,
}

/// One chart event on an open transaction: the transition_log row, the snapshot, and `hook`.
/// Unhandled events write nothing and return None. The caller commits or rolls back.
fn apply_event(
    open: &OpenChart,
    instance: &str,
    event: &str,
    patch: &Value,
    guard: &mut dyn FnMut(&str) -> bool,
    hook: &mut dyn FnMut(&rusqlite::Transaction, &Step) -> Result<(), String>,
) -> Result<Option<Step>, String> {
    let OpenChart { charts, device, tx } = open;
    let (chart_id, snap, seq): (String, String, i64) = tx
        .query_row("SELECT chart, snapshot, seq FROM chart_instance WHERE id=?1", [instance], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|x| format!("instance {instance}: {x}"))?;
    let chart = charts.get(&chart_id).ok_or_else(|| format!("chart {chart_id} not loaded"))?;
    let snap: Snapshot = serde_json::from_str(&snap).map_err(e)?;
    let Some(mut step) = chart.send(&snap, event, guard)? else {
        return Ok(None);
    };
    merge(&mut step.after.context, patch);
    let at = now();
    let after = serde_json::to_string(&step.after).map_err(e)?;
    tx.execute(
        "INSERT INTO transition_log(instance,seq,chart,event,input,utterance,guards,before,after,patch,device,at)
         VALUES(?1,?2,?3,?4,?5,NULL,?6,?7,?8,?9,?10,?11)",
        params![
            instance,
            seq + 1,
            chart_id,
            event,
            json!({"type": event}).to_string(),
            serde_json::to_string(&step.guards).map_err(e)?,
            serde_json::to_string(&step.before).map_err(e)?,
            after,
            patch.to_string(),
            device,
            at
        ],
    )
    .map_err(e)?;
    tx.execute(
        "UPDATE chart_instance SET snapshot=?2, seq=?3, updated_at=?4 WHERE id=?1",
        params![instance, after, seq + 1, at],
    )
    .map_err(e)?;
    hook(tx, &step)?;
    Ok(Some(step))
}

fn merge(ctx: &mut Value, patch: &Value) {
    let Some(p) = patch.as_object() else { return };
    if p.is_empty() {
        return;
    }
    if !ctx.is_object() {
        *ctx = json!({});
    }
    if let Some(c) = ctx.as_object_mut() {
        for (k, v) in p {
            c.insert(k.clone(), v.clone());
        }
    }
}
