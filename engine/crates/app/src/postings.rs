//! Postings store (session 3): ingest, cross-board dedupe, dead-link closing. Closed postings are kept, never deleted.
//! Dedupe order: canonical URL, then ATS job id, then fingerprint (company + title + location) with description
//! similarity >= 0.9. Merged postings keep every URL and prefer the ATS-direct one.
use crate::posting::parse;
use crate::store::{e, now, Store};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const SIMILAR: f64 = 0.9;
pub const CLOSED_PHRASES: &[&str] = &[
    "no longer accepting applications",
    "position has been filled",
    "this job is no longer available",
    "this position is no longer available",
    "job not found",
    "annonsen är inte längre aktiv",
    "tjänsten är tillsatt",
    "ansökningstiden har gått ut",
];

/// Query keys that name a job (same list as canonUrl in surfaces/lab and scripts/appdb.py). They are kept, in this
/// order, so `/jobs/search?gh_jid=1` and `?gh_jid=2` stay two postings.
pub const JOB_KEYS: [&str; 9] =
    ["gh_jid", "ashby_jid", "jid", "jobId", "job_id", "jobid", "career_job_req_id", "requisitionId", "reqId"];

/// Lowercase host, no scheme/fragment/trailing slash, query reduced to JOB_KEYS; greenhouse board hosts unified;
/// `/application` dropped.
pub fn canon_url(u: &str) -> String {
    let s = u.trim();
    let s = s.split('#').next().unwrap_or("");
    let (s, query) = s.split_once('?').unwrap_or((s, ""));
    let pairs: Vec<(&str, &str)> = query.split('&').filter_map(|kv| kv.split_once('=')).collect();
    let keep: Vec<String> =
        JOB_KEYS.iter().filter_map(|k| pairs.iter().find(|(pk, _)| pk == k).map(|(_, v)| format!("{k}={v}"))).collect();
    let q = if keep.is_empty() { String::new() } else { format!("?{}", keep.join("&")) };
    let s = s.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let (host, path) = s.split_once('/').unwrap_or((s, ""));
    let mut host = host.to_lowercase();
    if host == "job-boards.greenhouse.io" || host == "boards.eu.greenhouse.io" || host == "job-boards.eu.greenhouse.io"
    {
        host = "boards.greenhouse.io".into();
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix("/application").or_else(|| path.strip_suffix("/apply")).unwrap_or(path);
    if path.is_empty() {
        format!("{host}{q}")
    } else {
        format!("{host}/{path}{q}")
    }
}

/// The ATS job id, like posting_check.py's detect/job_ident: a UUID, or the longest run of 5+ digits in the path.
pub fn ats_id(u: &str) -> Option<String> {
    let c = canon_url(u);
    let path = c.split_once('/').map_or("", |x| x.1);
    let path = path.replace(['?', '&', '='], "/");
    let path = path.as_str();
    let uuid = path.split(['/', '-']).collect::<Vec<_>>().windows(5).find_map(|w| {
        let lens: Vec<usize> = w.iter().map(|x| x.len()).collect();
        (lens == [8, 4, 4, 4, 12] && w.iter().all(|x| x.chars().all(|c| c.is_ascii_hexdigit())))
            .then(|| w.join("-").to_lowercase())
    });
    uuid.or_else(|| {
        path.split(|c: char| !c.is_ascii_digit())
            .filter(|d| d.len() >= 5)
            .max_by_key(|d| d.len())
            .map(|d| format!("n{d}"))
    })
}

pub fn norm(s: &str) -> String {
    let mut out = String::new();
    for w in s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    for suf in [" ab", " inc", " ltd", " gmbh", " as", " oy", " aps", " bv", " llc", " limited"] {
        if let Some(x) = out.strip_suffix(suf) {
            return x.to_string();
        }
    }
    out
}

pub fn fingerprint(company: &str, title: &str, location: &str) -> String {
    format!("{}|{}|{}", norm(company), norm(title), norm(location))
}

/// Jaccard similarity over word 3-shingles. An empty description is never similar (no evidence to merge on).
pub fn similarity(a: &str, b: &str) -> f64 {
    let sh = |s: &str| -> BTreeSet<String> {
        let w: Vec<String> = norm(s).split(' ').filter(|x| !x.is_empty()).map(str::to_string).collect();
        if w.len() < 3 {
            return w.into_iter().collect();
        }
        w.windows(3).map(|x| x.join(" ")).collect()
    };
    let (x, y) = (sh(a), sh(b));
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    x.intersection(&y).count() as f64 / x.union(&y).count() as f64
}

/// Decide from one fetched page whether a posting is closed (posting_check.py `check_html` rules).
pub fn classify_page(url: &str, status: u16, final_url: &str, body: &str) -> (&'static str, String) {
    if status == 404 || status == 410 {
        return ("closed", format!("HTTP {status}"));
    }
    if status != 200 {
        return ("unknown", format!("HTTP {status}"));
    }
    if let Some(id) = ats_id(url) {
        if ats_id(final_url).as_deref() != Some(id.as_str()) {
            return ("closed", format!("HTTP 200 after redirect to {final_url} (job id dropped)"));
        }
    }
    let l = body.to_lowercase();
    if let Some(p) = CLOSED_PHRASES.iter().find(|p| l.contains(*p)) {
        return ("closed", format!("HTTP 200, page text '{p}'"));
    }
    ("open", "HTTP 200".into())
}

pub struct Incoming<'a> {
    pub url: &'a str,
    pub source: &'a str,
    pub company: &'a str,
    pub title: &'a str,
    pub location: &'a str,
    pub description: &'a str,
}

impl Store {
    /// Ingest one posting. Returns (posting id, merged) where merged means it matched an existing posting.
    pub fn ingest_posting(&mut self, p: &Incoming) -> Result<(i64, bool), String> {
        let canon = canon_url(p.url);
        let ats = ats_id(p.url);
        let fp = fingerprint(p.company, p.title, p.location);
        let at = now();
        let tx = self.conn.transaction().map_err(e)?;
        let by_url: Option<i64> = tx
            .query_row("SELECT posting_id FROM posting_url WHERE canonical=?1", [&canon], |r| r.get(0))
            .optional()
            .map_err(e)?;
        let by_ats: Option<i64> = match &ats {
            Some(a) => tx
                // Same job id only counts on the same host: a numeric id on one board says nothing about another.
                .query_row(
                    "SELECT p.id FROM posting p JOIN posting_url u ON u.posting_id=p.id
                     WHERE p.ats_id=?1 AND (u.canonical=?2 OR u.canonical LIKE ?2 || '/%') ORDER BY p.id LIMIT 1",
                    params![a, canon.split('/').next().unwrap_or("")],
                    |r| r.get(0),
                )
                .optional()
                .map_err(e)?,
            None => None,
        };
        let by_fp: Option<i64> = if by_url.is_none() && by_ats.is_none() {
            let mut st =
                tx.prepare("SELECT id, description FROM posting WHERE fingerprint=?1 ORDER BY id").map_err(e)?;
            let rows: Vec<(i64, String)> =
                st.query_map([&fp], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            rows.into_iter().find(|(_, d)| similarity(d, p.description) >= SIMILAR).map(|x| x.0)
        } else {
            None
        };
        let existing = by_url.or(by_ats).or(by_fp);
        let direct = p.source.starts_with("ats:");
        let id = match existing {
            Some(id) => {
                tx.execute("UPDATE posting SET last_seen=?2 WHERE id=?1", params![id, at]).map_err(e)?;
                // A source that knows the firm or the place fills them in when they were missing (never overwrites).
                if !p.company.is_empty() || !p.location.is_empty() {
                    tx.execute(
                        "UPDATE posting SET company=CASE WHEN company='' THEN ?2 ELSE company END,
                                            location=CASE WHEN location='' THEN ?3 ELSE location END WHERE id=?1",
                        params![id, p.company, p.location],
                    )
                    .map_err(e)?;
                }
                if direct {
                    tx.execute("UPDATE posting SET url=?2 WHERE id=?1 AND url_direct=0", params![id, p.url])
                        .map_err(e)?;
                    tx.execute("UPDATE posting SET url_direct=1 WHERE id=?1", [id]).map_err(e)?;
                }
                if !p.description.is_empty() {
                    let parsed = serde_json::to_string(&parse(p.title, p.description)).map_err(e)?;
                    tx.execute(
                        "UPDATE posting SET description=?2, parsed=?3 WHERE id=?1 AND description=''",
                        params![id, p.description, parsed],
                    )
                    .map_err(e)?;
                }
                id
            }
            None => {
                let parsed = serde_json::to_string(&parse(p.title, p.description)).map_err(e)?;
                tx.execute(
                    "INSERT INTO posting(url,url_direct,ats_id,fingerprint,company,title,location,description,parsed,status,first_seen,last_seen)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'open',?10,?10)",
                    params![p.url, direct, ats, fp, p.company, p.title, p.location, p.description, parsed, at],
                )
                .map_err(e)?;
                tx.last_insert_rowid()
            }
        };
        tx.execute(
            "INSERT INTO posting_url(canonical,url,posting_id,source,seen_at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(canonical) DO UPDATE SET seen_at=excluded.seen_at",
            params![canon, p.url, id, p.source, at],
        )
        .map_err(e)?;
        tx.commit().map_err(e)?;
        Ok((id, existing.is_some()))
    }

    fn posting_by_url(&self, url: &str) -> Result<Option<i64>, String> {
        self.conn
            .query_row("SELECT posting_id FROM posting_url WHERE canonical=?1", [canon_url(url)], |r| r.get(0))
            .optional()
            .map_err(e)
    }

    /// Record a link check. `closed` marks the posting closed with the evidence (kept, never deleted);
    /// `open` reopens nothing that was closed by you; `unknown` only records the check.
    pub fn record_check(&mut self, url: &str, status: &str, evidence: &str) -> Result<Option<String>, String> {
        let Some(id) = self.posting_by_url(url)? else { return Ok(None) };
        let at = now();
        self.conn
            .execute(
                "INSERT INTO link_check(posting_id,url,status,evidence,checked_at) VALUES(?1,?2,?3,?4,?5)",
                params![id, url, status, evidence, at],
            )
            .map_err(e)?;
        if status == "closed" {
            self.conn
                .execute(
                    "UPDATE posting SET status='closed', closed_reason=?2, closed_at=?3 WHERE id=?1 AND status='open'",
                    params![id, evidence, at],
                )
                .map_err(e)?;
        }
        self.conn.query_row("SELECT status FROM posting WHERE id=?1", [id], |r| r.get(0)).map(Some).map_err(e)
    }

    /// After a full board pull: open postings from that board whose URLs weren't in the pull are closed.
    pub fn close_missing(&mut self, source: &str, seen_urls: &[String]) -> Result<usize, String> {
        let seen: BTreeSet<String> = seen_urls.iter().map(|u| canon_url(u)).collect();
        let mut st = self
            .conn
            .prepare("SELECT DISTINCT p.id FROM posting p JOIN posting_url u ON u.posting_id=p.id WHERE p.status='open' AND u.source=?1")
            .map_err(e)?;
        let ids: Vec<i64> = st.query_map([source], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        drop(st);
        let mut n = 0;
        for id in ids {
            let mut su =
                self.conn.prepare("SELECT canonical FROM posting_url WHERE posting_id=?1 AND source=?2").map_err(e)?;
            let urls: Vec<String> =
                su.query_map(params![id, source], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            if urls.iter().all(|u| !seen.contains(u)) {
                n += self
                    .conn
                    .execute(
                        "UPDATE posting SET status='closed', closed_reason=?2, closed_at=?3 WHERE id=?1 AND status='open'",
                        params![id, format!("missing from the {source} pull"), now()],
                    )
                    .map_err(e)?;
            }
        }
        Ok(n)
    }

    pub fn postings(&self) -> Result<Vec<Value>, String> {
        let mut st = self
            .conn
            .prepare("SELECT p.id, p.url, p.company, p.title, p.location, p.status, p.closed_reason, p.parsed, (SELECT json_group_array(url) FROM posting_url WHERE posting_id=p.id) FROM posting p ORDER BY p.id")
            .map_err(e)?;
        let rows = st
            .query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?, "url": r.get::<_, String>(1)?, "company": r.get::<_, String>(2)?,
                    "title": r.get::<_, String>(3)?, "location": r.get::<_, String>(4)?, "status": r.get::<_, String>(5)?,
                    "closed_reason": r.get::<_, Option<String>>(6)?,
                    "parsed": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or(Value::Null),
                    "urls": serde_json::from_str::<Value>(&r.get::<_, String>(8)?).unwrap_or(Value::Null),
                }))
            })
            .map_err(e)?;
        rows.collect::<Result<_, _>>().map_err(e)
    }
}
