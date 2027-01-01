//! Ingest lane (det): a public job-board pull -> contract postings, dedupe, open check, source reliability.
//! Reliability is measured where the pull shows it; hire-rate yield is copied from source_rank.csv and labelled an estimate.
use crate::sweep::{normalise_url, sha256_hex, Posting};
use chrono::{DateTime, Duration, SecondsFormat};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// Minimal RFC 4180 CSV: quoted cells, doubled quotes, commas inside quotes. Header row gives keys.
pub fn parse_csv(text: &str) -> Result<Vec<BTreeMap<String, String>>, String> {
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut row, mut cell, mut q) = (vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match (c, q) {
            ('"', true) if it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            ('"', _) => q = !q,
            (',', false) => row.push(std::mem::take(&mut cell)),
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            ('\r', false) => {}
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    let mut it = rows.into_iter();
    let head = it.next().ok_or("csv: empty")?;
    it.enumerate()
        .map(|(i, r)| {
            if r.len() != head.len() {
                return Err(format!("csv line {}: {} cells, header has {}", i + 2, r.len(), head.len()));
            }
            Ok(head.iter().cloned().zip(r).collect())
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Duplicate {
    pub url: String,
    pub kept: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceStat {
    pub name: String,
    pub kind: String,
    pub tier: String,
    pub boards_ok: usize,
    pub boards_total: usize,
    pub roles: usize,
    /// Measured share of reachable boards; None when the pull says nothing about this source.
    pub reliability: Option<f64>,
    pub reliability_basis: String,
    pub yield_estimate: String,
    pub yield_is_estimate: bool,
    pub yield_basis: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct IngestReport {
    pub postings: Vec<Posting>,
    pub duplicates: Vec<Duplicate>,
    pub failed_boards: Vec<String>,
    pub sources: Vec<SourceStat>,
}

const ATS_ROW: &str = "Ashby/Greenhouse public APIs";

fn norm(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn board_of(url: &str) -> String {
    url.split("://").nth(1).and_then(|h| h.split('/').nth(1)).unwrap_or("unknown").to_string()
}

fn ats_of(url: &str) -> &'static str {
    if url.contains("greenhouse.io") {
        "greenhouse"
    } else if url.contains("lever.co") {
        "lever"
    } else {
        "ashby"
    }
}

fn rfc3339_or(s: &str) -> Option<DateTime<chrono::FixedOffset>> {
    DateTime::parse_from_rfc3339(s).ok()
}

/// Turn a saved public board (`jobs[]` from Ashby, Greenhouse or Lever) into the pull.py shape.
/// A file that already has `roles` is left as it is.
pub fn normalize_pull(pull: &Value) -> Result<Value, String> {
    if pull.get("roles").is_some() {
        return Ok(pull.clone());
    }
    let jobs = pull.get("jobs").and_then(Value::as_array).or_else(|| pull.as_array()).ok_or("pull: roles[] missing")?;
    let mut published: Vec<String> = vec![];
    for j in jobs {
        let p = j["publishedAt"].as_str().or_else(|| j["updated_at"].as_str()).unwrap_or("");
        if rfc3339_or(p).is_some() {
            published.push(p.to_string());
        }
    }
    let fetched = pull["fetched"].as_str().map(str::to_string).or_else(|| {
        published.iter().filter_map(|s| rfc3339_or(s).map(|t| (t, s.clone()))).max_by_key(|(t, _)| *t).map(|(_, s)| s)
    });
    let fetched = fetched.unwrap_or_else(|| "1970-01-01T00:00:00+00:00".into());
    let fetched_at = rfc3339_or(&fetched);
    let mut roles = vec![];
    let mut boards: BTreeMap<String, bool> = BTreeMap::new();
    for j in jobs {
        let url = j["jobUrl"]
            .as_str()
            .or_else(|| j["absolute_url"].as_str())
            .or_else(|| j["hostedUrl"].as_str())
            .unwrap_or("");
        let title = j["title"].as_str().or_else(|| j["text"].as_str()).unwrap_or("").trim();
        if url.is_empty() || title.is_empty() {
            continue;
        }
        let co = j["company"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| board_of(url));
        let loc = j["location"].as_str().or_else(|| j["location"]["name"].as_str()).unwrap_or("").trim().to_string();
        let published_at = j["publishedAt"].as_str().or_else(|| j["updated_at"].as_str()).unwrap_or("");
        let age = match (fetched_at, rfc3339_or(published_at)) {
            (Some(f), Some(p)) => (f - p).num_days().max(0),
            _ => 0,
        };
        let listed = j["isListed"].as_bool().unwrap_or(true);
        boards.insert(co.clone(), boards.get(&co).copied().unwrap_or(false) || listed);
        let desc = j["descriptionPlain"]
            .as_str()
            .or_else(|| j["descriptionHtml"].as_str())
            .or_else(|| j["content"].as_str())
            .or_else(|| j["description"].as_str())
            .unwrap_or("");
        roles.push(json!({
            "co": co,
            "ats": ats_of(url),
            "title": title,
            "loc": loc,
            "remote": j["isRemote"].as_bool().or_else(|| j["remote"].as_bool()).unwrap_or(false),
            "age": age,
            "url": url,
            "desc": desc,
        }));
    }
    Ok(json!({"fetched": fetched, "boards_ok": boards, "roles": roles}))
}

/// `pull` = {"fetched", "boards_ok": {board: bool}, "roles": [{co, ats, title, loc, remote, age, url}]} (pull.py shape),
/// or a saved public board file (`jobs[]`).
pub fn ingest(pull: &Value, source_rank_csv: &str) -> Result<IngestReport, String> {
    let pull = normalize_pull(pull)?;
    let fetched = pull["fetched"].as_str().ok_or("pull: fetched missing")?;
    let at = DateTime::parse_from_rfc3339(fetched).map_err(|e| format!("pull: fetched: {e}"))?;
    let boards = pull["boards_ok"].as_object().ok_or("pull: boards_ok missing")?;
    let roles = pull["roles"].as_array().ok_or("pull: roles[] missing")?;
    let mut out = IngestReport::default();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (i, r) in roles.iter().enumerate() {
        let f = |k: &str| r[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let (co, url, title, loc) = (f("co"), f("url"), f("title"), f("loc"));
        if co.is_empty() || url.is_empty() || title.is_empty() {
            return Err(format!("pull: role {i}: co, url and title are required"));
        }
        let age = r["age"].as_i64().ok_or(format!("pull: role {i}: age missing"))?;
        let nurl = normalise_url(&url);
        let key = format!("{co}|{}|{}", norm(&title), norm(&loc));
        if let Some(kept) = seen.get(&nurl) {
            out.duplicates.push(Duplicate { url, kept: kept.clone(), reason: "same_url".into() });
            continue;
        }
        if let Some(kept) = seen.get(&key) {
            out.duplicates.push(Duplicate { url, kept: kept.clone(), reason: "same_firm_title_location".into() });
            continue;
        }
        let tail: String = sha256_hex(&nurl).chars().take(10).collect();
        // Same normalised URL is a duplicate above, so the hash tail is unique per posting.
        let id = format!("{co}-{tail}");
        seen.insert(nurl.clone(), id.clone());
        seen.insert(key, id.clone());
        let published = (at - Duration::days(age)).to_rfc3339_opts(SecondsFormat::Secs, false);
        out.postings.push(Posting {
            posting_id: id,
            url: nurl,
            firm: co.clone(),
            title: title.clone(),
            source: f("ats"),
            fetched_at: fetched.into(),
            content_hash: sha256_hex(&format!("{co}|{title}|{loc}|{url}")),
            // Open = listed in this pull of a reachable board. A re-pull that misses it closes it.
            open: boards.get(&co).and_then(Value::as_bool).unwrap_or(true),
            published_at: Some(published),
            location: (!loc.is_empty()).then_some(loc),
            country: None,
            remote: r["remote"].as_bool(),
            work_permit: None,
            description: r["desc"].as_str().map(strip_html).filter(|d| !d.is_empty()),
            published_at_source: None,
            remote_from_se: None,
            evidence_path: None,
            evidence_sha256: None,
            extract_hint: None,
            evergreen: r["evergreen"].as_bool().unwrap_or(false),
        });
    }
    out.failed_boards = boards.iter().filter(|(_, v)| v.as_bool() == Some(false)).map(|(k, _)| k.clone()).collect();
    let ok = boards.values().filter(|v| v.as_bool() == Some(true)).count();
    for row in parse_csv(source_rank_csv)? {
        let g = |k: &str| row.get(k).cloned().unwrap_or_default();
        let ats = g("source") == ATS_ROW;
        let y = g("success_yield_estimate");
        out.sources.push(SourceStat {
            name: g("source"),
            kind: g("type"),
            tier: g("quality_tier"),
            boards_ok: if ats { ok } else { 0 },
            boards_total: if ats { boards.len() } else { 0 },
            roles: if ats { out.postings.len() } else { 0 },
            reliability: (ats && !boards.is_empty()).then(|| ok as f64 / boards.len() as f64),
            reliability_basis: if ats {
                "measured: reachable boards / boards pulled".into()
            } else {
                "not measured by this pull".into()
            },
            yield_is_estimate: y != "n/a",
            yield_estimate: y,
            yield_basis: g("yield_basis"),
        });
    }
    Ok(out)
}

/// Drop HTML tags and collapse whitespace (Greenhouse `content` is HTML; Ashby `descriptionPlain` is text).
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Firecrawl v2 scrape endpoint. The HTTP call itself is supplied by [`ScrapeTransport`].
pub const FIRECRAWL_SCRAPE_URL: &str = "https://api.firecrawl.dev/v2/scrape";
/// Posted `source` for a career-page scrape (lower reliability than an ATS board API).
pub const FIRECRAWL_SOURCE: &str = "firecrawl:scrape";
pub const FIRECRAWL_SOURCE_NAME: &str = "Firecrawl scrape (career pages)";

/// Fixed extract prompt. It asks only for visible title, location and description.
/// It does not mention a resume, profile, claims, history, or who may apply.
pub const EXTRACT_PROMPT: &str = "Extract only fields visibly written on this public job posting: title, location, and description. Copy wording as written. If a field is not stated, omit it. Do not infer who may apply, work authorization, visa, or country eligibility.";

/// POST body sent to Firecrawl: the public posting URL, markdown plus JSON formats, and the fixed prompt.
pub fn scrape_request_body(url: &str) -> Value {
    json!({
        "url": url,
        "formats": [
            "markdown",
            {
                "type": "json",
                "prompt": EXTRACT_PROMPT
            }
        ]
    })
}

/// HTTP POST used by scrape ingest. Tests inject a mock; the CLI supplies a live client.
pub trait ScrapeTransport {
    fn post_scrape(&self, endpoint: &str, api_key: &str, body: &Value) -> Result<Value, String>;
}

/// Accept a non-empty `FIRECRAWL_API_KEY` value. Missing or blank fails.
/// Call this only after [`ingest_embedded`] found no job on the page.
pub fn require_firecrawl_key(raw: Option<&str>) -> Result<String, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(k) => Ok(k.to_string()),
        None => {
            Err("FIRECRAWL_API_KEY is not set; scrape fallback needs a key (no embedded job data on the page)".into())
        }
    }
}

const EMBEDDED_SOURCE: &str = "embedded";

/// Read a job from page HTML: JSON-LD JobPosting, or Ashby or Teamtailor state embedded in a script.
/// `Ok(None)` means the page has no such job, so the caller may fall back to Firecrawl.
pub fn ingest_embedded(
    url: &str,
    html: &str,
    firm: Option<&str>,
    fetched_at: &str,
    evidence_dir: &Path,
) -> Result<Option<IngestReport>, String> {
    let Some(job) = embedded_job(html) else { return Ok(None) };
    let url = url.trim();
    let firm = match firm.map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => f.to_string(),
        None => job.firm.clone().filter(|s| !s.is_empty()).unwrap_or(firm_from_url(url)?),
    };
    std::fs::create_dir_all(evidence_dir).map_err(|e| format!("{}: {e}", evidence_dir.display()))?;
    let body = if job.description.is_empty() { job.title.clone() } else { job.description.clone() };
    let evidence_sha256 = sha256_hex(&body);
    let evidence_path = evidence_dir.join(format!("{evidence_sha256}.md"));
    std::fs::write(&evidence_path, &body).map_err(|e| format!("{}: {e}", evidence_path.display()))?;
    let nurl = normalise_url(url);
    let tail: String = sha256_hex(&nurl).chars().take(10).collect();
    let posting = Posting {
        posting_id: format!("{firm}-{tail}"),
        url: nurl,
        firm,
        title: job.title,
        source: EMBEDDED_SOURCE.into(),
        fetched_at: fetched_at.into(),
        content_hash: sha256_hex(&body),
        open: true,
        published_at: None,
        location: None,
        country: None,
        remote: None,
        work_permit: None,
        description: Some(body),
        published_at_source: None,
        remote_from_se: None,
        evidence_path: Some(evidence_path.to_string_lossy().into_owned()),
        evidence_sha256: Some(evidence_sha256),
        extract_hint: job.hint,
        evergreen: false,
    };
    Ok(Some(IngestReport {
        postings: vec![posting],
        sources: vec![SourceStat {
            name: "Embedded job data".into(),
            kind: "page".into(),
            tier: "official".into(),
            boards_ok: 1,
            boards_total: 1,
            roles: 1,
            reliability: None,
            reliability_basis: "job data embedded in the page, not a scrape".into(),
            yield_estimate: "n/a".into(),
            yield_is_estimate: false,
            yield_basis: "JSON-LD JobPosting or ATS page state".into(),
        }],
        ..IngestReport::default()
    }))
}

struct EmbeddedJob {
    title: String,
    description: String,
    firm: Option<String>,
    hint: Option<Value>,
}

fn embedded_job(html: &str) -> Option<EmbeddedJob> {
    for body in script_bodies(html) {
        let trimmed = json_slice(body);
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else { continue };
        if let Some(job) = job_in(&v) {
            return Some(job);
        }
    }
    None
}

fn script_bodies(html: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = html;
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find("<script") else { break };
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let body = &after[gt + 1..];
        let lower_body = body.to_ascii_lowercase();
        let Some(end) = lower_body.find("</script>") else { break };
        out.push(&body[..end]);
        rest = &body[end + "</script>".len()..];
    }
    out
}

fn json_slice(body: &str) -> &str {
    let t = body.trim().trim_end_matches(';').trim();
    let start = t.find(['{', '[']).unwrap_or(0);
    let end = t.rfind(['}', ']']).map(|i| i + 1).unwrap_or(t.len());
    if start < end {
        &t[start..end]
    } else {
        t
    }
}

fn job_in(v: &Value) -> Option<EmbeddedJob> {
    match v {
        Value::Array(a) => a.iter().find_map(job_in),
        Value::Object(o) => {
            if let Some(graph) = o.get("@graph") {
                if let Some(job) = job_in(graph) {
                    return Some(job);
                }
            }
            let typ = o.get("@type").and_then(|t| t.as_str()).unwrap_or("");
            let is_job = typ == "JobPosting" || o.contains_key("applicationForm") || o.contains_key("questions");
            let title = o.get("title").and_then(|t| t.as_str()).map(str::trim).filter(|s| !s.is_empty());
            if is_job {
                if let Some(title) = title {
                    let description = o
                        .get("description")
                        .or_else(|| o.get("descriptionHtml"))
                        .or_else(|| o.get("descriptionPlain"))
                        .and_then(|d| d.as_str())
                        .unwrap_or("")
                        .to_string();
                    let firm = o
                        .get("hiringOrganization")
                        .and_then(|h| h.get("name"))
                        .and_then(|n| n.as_str())
                        .map(str::to_string);
                    let fields = classified_fields(v);
                    let hint = if fields.is_empty() { None } else { Some(json!({"fields": fields})) };
                    return Some(EmbeddedJob { title: title.to_string(), description, firm, hint });
                }
            }
            o.values().find_map(job_in)
        }
        _ => None,
    }
}

fn classified_fields(v: &Value) -> Vec<Value> {
    let mut out = vec![];
    collect_fields(v, &mut out);
    out.sort_by(|a, b| a["label"].as_str().unwrap_or("").cmp(b["label"].as_str().unwrap_or("")));
    out.dedup_by(|a, b| a["label"] == b["label"]);
    out
}

fn collect_fields(v: &Value, out: &mut Vec<Value>) {
    match v {
        Value::Array(a) => {
            for x in a {
                collect_fields(x, out);
            }
        }
        Value::Object(o) => {
            let kind = o.get("type").or_else(|| o.get("kind")).and_then(|k| k.as_str()).unwrap_or("");
            let label = o
                .get("label")
                .or_else(|| o.get("question"))
                .or_else(|| o.get("title"))
                .or_else(|| o.get("field").and_then(|f| f.get("title")))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim();
            if !kind.is_empty() && !label.is_empty() {
                if let Some(class) = field_class(label, kind) {
                    out.push(json!({"label": label, "type": kind, "class": class}));
                }
            }
            for x in o.values() {
                collect_fields(x, out);
            }
        }
        _ => {}
    }
}

/// Teamtailor phone fields are typed by him. Consent fields are his decision.
fn field_class(label: &str, kind: &str) -> Option<&'static str> {
    let s = format!("{label} {kind}").to_lowercase();
    if s.contains("phone") || s.contains("telephone") || kind.eq_ignore_ascii_case("tel") {
        Some("he types")
    } else if s.contains("consent") || s.contains("privacy") || s.contains("agree") {
        Some("he decides")
    } else {
        None
    }
}

/// Embedded job data first. Firecrawl, and its key, only when the page has none.
pub fn ingest_page(
    url: &str,
    firm: Option<&str>,
    fetched_at: &str,
    evidence_dir: &Path,
    html: Option<&str>,
    api_key: &str,
    transport: &dyn ScrapeTransport,
) -> Result<IngestReport, String> {
    if let Some(html) = html {
        if let Some(r) = ingest_embedded(url, html, firm, fetched_at, evidence_dir)? {
            return Ok(r);
        }
    }
    ingest_scrape(url, firm, fetched_at, evidence_dir, api_key, transport)
}

/// If `url` is an Ashby, Greenhouse, Lever or Workable board, return that board name.
pub fn ats_board_of(url: &str) -> Option<&'static str> {
    let host = url::Url::parse(url.trim()).ok()?.host_str()?.trim_start_matches("www.").to_ascii_lowercase();
    const MARKERS: &[(&str, &str)] = &[
        ("ashbyhq.com", "ashby"),
        ("greenhouse.io", "greenhouse"),
        ("lever.co", "lever"),
        ("workable.com", "workable"),
    ];
    for (marker, name) in MARKERS {
        if host == *marker || host.ends_with(&format!(".{marker}")) {
            return Some(name);
        }
    }
    None
}

/// First host label after stripping `www.`, `jobs.`, `careers.` and `apply.`.
pub fn firm_from_url(url: &str) -> Result<String, String> {
    let u = url::Url::parse(url.trim()).map_err(|e| format!("url: {e}"))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("url must be http(s)".into());
    }
    let host = u.host_str().ok_or("url: no host")?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let host = host.strip_prefix("jobs.").unwrap_or(host);
    let host = host.strip_prefix("careers.").unwrap_or(host);
    let host = host.strip_prefix("apply.").unwrap_or(host);
    let label = host.split('.').next().unwrap_or_default();
    if label.is_empty() {
        return Err("url: no firm label in host".into());
    }
    Ok(label.to_string())
}

/// Title (first useful ATX heading) and a labeled location line, both taken from markdown.
pub fn fields_from_markdown(md: &str) -> Result<(String, Option<String>), String> {
    let title = first_heading(md).ok_or_else(|| "markdown: no title heading found".to_string())?;
    Ok((title, labeled_location(md)))
}

/// Scrape one career page that has no known ATS API.
///
/// `api_key` must already be the env value (see [`require_firecrawl_key`]). It is sent only as a bearer
/// token to `transport` and is never written to the evidence file or the posting record.
pub fn ingest_scrape(
    url: &str,
    firm: Option<&str>,
    fetched_at: &str,
    evidence_dir: &Path,
    api_key: &str,
    transport: &dyn ScrapeTransport,
) -> Result<IngestReport, String> {
    let url = url.trim();
    if let Some(name) = ats_board_of(url) {
        return Err(format!("URL is a known {name} board; use the ATS pull ingest, not Firecrawl scrape"));
    }
    require_firecrawl_key(Some(api_key))?;
    let parsed = url::Url::parse(url).map_err(|e| format!("url: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("url must be http(s)".into());
    }
    let firm = match firm.map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => f.to_string(),
        None => firm_from_url(url)?,
    };
    let body = scrape_request_body(url);
    let resp = transport.post_scrape(FIRECRAWL_SCRAPE_URL, api_key, &body).map_err(|e| redact_secret(&e, api_key))?;
    if resp.get("success") == Some(&Value::Bool(false)) {
        let err = resp["error"].as_str().unwrap_or("unknown error");
        return Err(redact_secret(&format!("firecrawl: scrape failed: {err}"), api_key));
    }
    let markdown = scrape_markdown(&resp)?;
    let (title, location) = fields_from_markdown(markdown)?;
    let extract_hint = scrape_extract_hint(&resp);
    std::fs::create_dir_all(evidence_dir).map_err(|e| format!("{}: {e}", evidence_dir.display()))?;
    let evidence_sha256 = sha256_hex(markdown);
    let evidence_path = evidence_dir.join(format!("{evidence_sha256}.md"));
    std::fs::write(&evidence_path, markdown).map_err(|e| format!("{}: {e}", evidence_path.display()))?;
    let nurl = normalise_url(url);
    let tail: String = sha256_hex(&nurl).chars().take(10).collect();
    let loc = location.clone().unwrap_or_default();
    let remote = location.as_deref().filter(|l| l.to_lowercase().contains("remote")).map(|_| true);
    let content_hash = sha256_hex(&format!("{firm}|{title}|{loc}|{url}"));
    let posting = Posting {
        posting_id: format!("{firm}-{tail}"),
        url: nurl,
        firm,
        title: title.clone(),
        source: FIRECRAWL_SOURCE.into(),
        fetched_at: fetched_at.into(),
        content_hash,
        open: true,
        published_at: None,
        location,
        country: None,
        remote,
        work_permit: None,
        description: Some(markdown.to_string()),
        published_at_source: None,
        remote_from_se: None,
        evidence_path: Some(evidence_path.to_string_lossy().into_owned()),
        evidence_sha256: Some(evidence_sha256),
        extract_hint,
        evergreen: false,
    };
    Ok(IngestReport { postings: vec![posting], sources: vec![firecrawl_source_stat()], ..IngestReport::default() })
}

pub fn firecrawl_source_stat() -> SourceStat {
    SourceStat {
        name: FIRECRAWL_SOURCE_NAME.into(),
        kind: "scrape".into(),
        tier: "unofficial".into(),
        boards_ok: 1,
        boards_total: 1,
        roles: 1,
        reliability: None,
        reliability_basis: "lower than ATS: one career-page scrape, not a public board API".into(),
        yield_estimate: "n/a".into(),
        yield_is_estimate: false,
        yield_basis: "page scrape fallback; JSON extract is a hint only".into(),
    }
}

fn scrape_markdown(resp: &Value) -> Result<&str, String> {
    resp["data"]["markdown"]
        .as_str()
        .or_else(|| resp["markdown"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "firecrawl: scrape returned no markdown".into())
}

fn scrape_extract_hint(resp: &Value) -> Option<Value> {
    for v in [&resp["data"]["json"], &resp["json"]] {
        if v.is_object() {
            return Some(v.clone());
        }
    }
    None
}

fn redact_secret(msg: &str, secret: &str) -> String {
    if secret.len() < 8 {
        msg.to_string()
    } else {
        msg.replace(secret, "[redacted]")
    }
}

fn strip_md_inline(s: &str) -> String {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static STAR: OnceLock<Regex> = OnceLock::new();
    static UND: OnceLock<Regex> = OnceLock::new();
    let s = LINK.get_or_init(|| Regex::new(r"\[([^\]]+)\]\([^)]*\)").expect("link regex")).replace_all(s, "$1");
    let s = STAR.get_or_init(|| Regex::new(r"\*{1,2}([^*]+)\*{1,2}").expect("star regex")).replace_all(&s, "$1");
    let s = UND.get_or_init(|| Regex::new(r"_{1,2}([^_]+)_{1,2}").expect("underscore regex")).replace_all(&s, "$1");
    s.trim().to_string()
}

fn first_heading(md: &str) -> Option<String> {
    const SKIP: &[&str] =
        &["about", "careers", "jobs", "home", "privacy", "menu", "navigation", "skip to content", "cookies", "cookie"];
    for line in md.lines() {
        let t = line.trim();
        if !t.starts_with('#') {
            continue;
        }
        let text = strip_md_inline(t.trim_start_matches('#').trim());
        if text.chars().filter(|c| c.is_alphabetic()).count() < 3 {
            continue;
        }
        if SKIP.iter().any(|s| text.eq_ignore_ascii_case(s)) {
            continue;
        }
        return Some(text);
    }
    None
}

fn labeled_location(md: &str) -> Option<String> {
    static LINE: OnceLock<Regex> = OnceLock::new();
    let line_re = LINE.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:[-*]\s+)?(?:\*{1,2}|_{1,2})?locations?(?:\*{1,2}|_{1,2})?\s*[:|]\s*(.+?)\s*$")
            .expect("location line regex")
    });
    for line in md.lines() {
        if let Some(c) = line_re.captures(line) {
            let v = strip_md_inline(c.get(1)?.as_str());
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    let mut after = false;
    for line in md.lines() {
        let t = line.trim();
        if after {
            if t.is_empty() {
                continue;
            }
            if t.starts_with('#') {
                break;
            }
            let v = strip_md_inline(t.trim_start_matches(['-', '*']).trim());
            if !v.is_empty() {
                return Some(v);
            }
        }
        if t.starts_with('#') {
            let h = strip_md_inline(t.trim_start_matches('#').trim());
            after = h.eq_ignore_ascii_case("location") || h.eq_ignore_ascii_case("locations");
        }
    }
    None
}
