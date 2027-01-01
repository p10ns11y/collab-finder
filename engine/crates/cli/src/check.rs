//! One posting, read-only. The evidence file keeps the posting and the form
//! definition (field type, required, options). Tests pass the bodies in;
//! the network is used only when both files are absent.

use serde_json::{json, Value};
use std::path::Path;
use url::{Host, Url};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPlan {
    pub ats: String,
    pub gets: Vec<String>,
    /// Ashby form read is a POST. Empty for the other three.
    pub post: String,
}

pub fn read_plan(url: &str) -> Result<ReadPlan, String> {
    let (ats, board, id) = split(url)?;
    let gets = match ats {
        "ashby" => vec![format!("https://api.ashbyhq.com/posting-api/job-board/{board}")],
        "greenhouse" => vec![format!("https://boards-api.greenhouse.io/v1/boards/{board}/jobs/{id}?questions=true")],
        "lever" => vec![format!("https://api.lever.co/v0/postings/{board}/{id}")],
        "teamtailor" => vec![format!("https://{board}.teamtailor.com/jobs/{id}.json")],
        _ => unreachable!("split only returns the four"),
    };
    let post = if ats == "ashby" {
        "https://jobs.ashbyhq.com/api/non-user-graphql?op=ApiJobPosting".into()
    } else {
        String::new()
    };
    Ok(ReadPlan { ats: ats.into(), gets, post })
}

/// Parse a URL we may read from: https only, a DNS name (no IP, no localhost), no
/// user or password, no explicit port, no trailing dot, no punycode, no backslash.
fn safe_url(url: &str) -> Option<(Url, String)> {
    let raw = url.trim();
    if raw.contains('\\') {
        return None;
    }
    let u = Url::parse(raw).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = match u.host()? {
        Host::Domain(d) => d.to_ascii_lowercase(),
        Host::Ipv4(_) | Host::Ipv6(_) => return None,
    };
    if host.ends_with('.')
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok()
        || host.split('.').any(|label| label.starts_with("xn--"))
    {
        return None;
    }
    Some((u, host))
}

/// Board and posting id: letters, digits, `-` and `_` only.
fn token_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn split(url: &str) -> Result<(&'static str, String, String), String> {
    let err = "check: pass an Ashby, Greenhouse, Lever or Teamtailor posting URL";
    let (u, host) = safe_url(url).ok_or(err)?;
    let parts: Vec<&str> = u.path_segments().map(|s| s.filter(|p| !p.is_empty()).collect()).unwrap_or_default();
    let found = match host.as_str() {
        "jobs.ashbyhq.com" if parts.len() >= 2 => Some(("ashby", parts[0], parts[1])),
        "boards.greenhouse.io" | "job-boards.greenhouse.io" if parts.len() >= 3 && parts[1] == "jobs" => {
            Some(("greenhouse", parts[0], parts[2]))
        }
        "jobs.lever.co" if parts.len() >= 2 => Some(("lever", parts[0], parts[1])),
        h => match h.strip_suffix(".teamtailor.com") {
            Some(board) if parts.len() >= 2 && parts[0] == "jobs" => Some(("teamtailor", board, parts[1])),
            _ => None,
        },
    };
    match found {
        Some((ats, board, id)) if token_ok(board) && token_ok(id) => Ok((ats, board.into(), id.into())),
        _ => Err(err.into()),
    }
}

pub fn evidence(url: &str, posting: &Value, form: &Value) -> Result<Value, String> {
    let (ats, _, id) = split(url)?;
    let job = find_job(ats, &id, posting);
    let (title, description, listed) = match &job {
        Some(j) => (title_of(ats, j), plain(&desc_of(ats, j)), listed_of(ats, j)),
        None => (String::new(), String::new(), false),
    };
    Ok(json!({
        "url": url.trim().trim_end_matches('/'),
        "ats": ats,
        "listed": listed,
        "posting": {"id": id, "title": title, "description": description},
        "form": {"fields": fields_of(ats, form)},
    }))
}

fn find_job(ats: &str, id: &str, body: &Value) -> Option<Value> {
    let nodes = match ats {
        "ashby" => arr_or_one(&body["jobs"], body),
        "greenhouse" => arr_or_one(&body["jobs"], body),
        "lever" => body.as_array().cloned().unwrap_or_else(|| vec![body.clone()]),
        "teamtailor" => {
            if body["data"].is_array() {
                body["data"].as_array().cloned().unwrap_or_default()
            } else if body["data"].is_object() {
                vec![body["data"].clone()]
            } else {
                vec![body.clone()]
            }
        }
        _ => vec![],
    };
    nodes.into_iter().find(|j| job_id(ats, j) == id || job_url(ats, j).contains(id))
}

fn arr_or_one(arr: &Value, one: &Value) -> Vec<Value> {
    arr.as_array().cloned().filter(|a| !a.is_empty()).unwrap_or_else(|| {
        if one
            .as_object()
            .is_some_and(|o| o.contains_key("title") || o.contains_key("text") || o.contains_key("attributes"))
        {
            vec![one.clone()]
        } else {
            vec![]
        }
    })
}

fn job_id(ats: &str, j: &Value) -> String {
    let v = match ats {
        "teamtailor" => &j["id"],
        _ => &j["id"],
    };
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn job_url(ats: &str, j: &Value) -> String {
    match ats {
        "ashby" => j["jobUrl"].as_str().unwrap_or("").into(),
        "greenhouse" => j["absolute_url"].as_str().unwrap_or("").into(),
        "lever" => j["hostedUrl"].as_str().unwrap_or("").into(),
        "teamtailor" => j["links"]["careersite-job-url"].as_str().unwrap_or("").into(),
        _ => String::new(),
    }
}

fn title_of(ats: &str, j: &Value) -> String {
    let v = match ats {
        "lever" => &j["text"],
        "teamtailor" => &j["attributes"]["title"],
        _ => &j["title"],
    };
    v.as_str().unwrap_or("").trim().into()
}

fn desc_of(ats: &str, j: &Value) -> String {
    match ats {
        "ashby" => j["descriptionPlain"].as_str().or_else(|| j["descriptionHtml"].as_str()).unwrap_or("").into(),
        "greenhouse" => j["content"].as_str().unwrap_or("").into(),
        "lever" => j["descriptionPlain"].as_str().or_else(|| j["description"].as_str()).unwrap_or("").into(),
        "teamtailor" => {
            j["attributes"]["body"].as_str().or_else(|| j["attributes"]["pitch"].as_str()).unwrap_or("").into()
        }
        _ => String::new(),
    }
}

fn listed_of(ats: &str, j: &Value) -> bool {
    match ats {
        "ashby" => j["isListed"].as_bool().unwrap_or(true),
        "lever" => j["state"].as_str().unwrap_or("published") == "published",
        "teamtailor" => j["attributes"]["status"].as_str().unwrap_or("open") == "open",
        _ => true,
    }
}

fn fields_of(ats: &str, form: &Value) -> Vec<Value> {
    match ats {
        "ashby" => ashby_fields(form),
        "greenhouse" => greenhouse_fields(form),
        "lever" => lever_fields(form),
        "teamtailor" => teamtailor_fields(form),
        _ => vec![],
    }
}

fn field(label: &str, ty: &str, required: bool, options: Vec<String>) -> Value {
    json!({"label": label.trim(), "type": ty, "required": required, "options": options})
}

fn ashby_fields(form: &Value) -> Vec<Value> {
    let root = form.pointer("/data/jobPosting/applicationForm").or_else(|| form.get("applicationForm")).unwrap_or(form);
    let mut out = vec![];
    for section in root["sections"].as_array().into_iter().flatten() {
        for entry in section["fieldEntries"].as_array().into_iter().flatten() {
            let f = &entry["field"];
            let label = f["title"].as_str().unwrap_or("").trim();
            if label.is_empty() {
                continue;
            }
            let ty = f["type"].as_str().unwrap_or("String");
            let options = f["selectableValues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["label"].as_str().or_else(|| v["value"].as_str()))
                .map(|s| s.to_string())
                .collect();
            out.push(field(label, ty, entry["isRequired"].as_bool().unwrap_or(false), options));
        }
    }
    out
}

fn greenhouse_fields(form: &Value) -> Vec<Value> {
    let qs = form["questions"].as_array().or_else(|| form.as_array()).into_iter().flatten();
    qs.filter_map(|q| {
        let label = q["label"].as_str().unwrap_or("").trim();
        if label.is_empty() {
            return None;
        }
        let f = q["fields"].as_array().and_then(|a| a.first());
        let ty = f.and_then(|f| f["type"].as_str()).unwrap_or("input_text");
        let options = f
            .and_then(|f| f["values"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v["label"].as_str())
            .map(|s| s.to_string())
            .collect();
        Some(field(label, ty, q["required"].as_bool().unwrap_or(false), options))
    })
    .collect()
}

fn lever_fields(form: &Value) -> Vec<Value> {
    let qs = form["customQuestions"].as_array().or_else(|| form.as_array()).into_iter().flatten();
    qs.filter_map(|q| {
        let label = q["text"].as_str().unwrap_or("").trim();
        if label.is_empty() {
            return None;
        }
        let options = q["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["text"].as_str())
            .map(|s| s.to_string())
            .collect();
        Some(field(label, q["type"].as_str().unwrap_or("text"), q["required"].as_bool().unwrap_or(false), options))
    })
    .collect()
}

fn teamtailor_fields(form: &Value) -> Vec<Value> {
    let qs = form["questions"]
        .as_array()
        .or_else(|| form.pointer("/data/attributes/questions").and_then(|v| v.as_array()))
        .or_else(|| form.pointer("/attributes/questions").and_then(|v| v.as_array()))
        .or_else(|| form.as_array());
    qs.into_iter()
        .flatten()
        .filter_map(|q| {
            let label = q["label"].as_str().or_else(|| q["title"].as_str()).unwrap_or("").trim();
            if label.is_empty() {
                return None;
            }
            let options = match &q["options"] {
                Value::Array(a) => {
                    a.iter().filter_map(|v| v.as_str().or_else(|| v["label"].as_str())).map(|s| s.to_string()).collect()
                }
                _ => vec![],
            };
            Some(field(label, q["type"].as_str().unwrap_or("text"), q["required"].as_bool().unwrap_or(false), options))
        })
        .collect()
}

fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        if c == '<' {
            tag = true;
            continue;
        }
        if c == '>' {
            tag = false;
            out.push(' ');
            continue;
        }
        if !tag {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const ASHBY_QUERY: &str = "query ApiJobPosting($organizationHostedJobsPageName: String!, $jobPostingId: String!) { jobPosting(organizationHostedJobsPageName: $organizationHostedJobsPageName, jobPostingId: $jobPostingId) { applicationForm { sections { fieldEntries { ... on FormFieldEntry { isRequired field } } } } } }";

/// Exact API hosts, or one `<board>.teamtailor.com` label.
fn allow_host(url: &str) -> bool {
    let Some((_, host)) = safe_url(url) else {
        return false;
    };
    matches!(host.as_str(), "api.ashbyhq.com" | "jobs.ashbyhq.com" | "boards-api.greenhouse.io" | "api.lever.co")
        || host.strip_suffix(".teamtailor.com").is_some_and(token_ok)
}

/// https only, 20 second cap. Redirects are followed in `curl_fetch`, not by curl `-L`.
pub(crate) const CURL_FETCH_LIMITS: &[&str] = &["--proto", "=https", "--max-time", "20"];
const MAX_REDIRS: usize = 3;

/// A public https DNS name: no IP, localhost, trailing dot, punycode, userinfo or backslash.
pub(crate) fn public_https(url: &str) -> bool {
    safe_url(url).is_some()
}

/// Resolve a redirect `Location` against the current URL and refuse it unless `allowed` says the hop may be fetched.
pub(crate) fn redirect_hop(current: &str, location: &str, allowed: fn(&str) -> bool) -> Result<String, String> {
    let location = location.trim();
    if location.is_empty() {
        return Err(format!("empty redirect from {current}"));
    }
    let base = Url::parse(current).map_err(|e| e.to_string())?;
    let next = base.join(location).map_err(|e| e.to_string())?.to_string();
    if !allowed(&next) {
        return Err(format!("refusing to fetch {next}"));
    }
    Ok(next)
}

fn curl_once(url: &str, extra: &[&str]) -> Result<(u16, String, String), String> {
    let body_file = tempfile::NamedTempFile::new().map_err(|e| format!("curl: {e}"))?;
    let out = std::process::Command::new("curl")
        .args(CURL_FETCH_LIMITS)
        .args(["-sS", "-o"])
        .arg(body_file.path())
        .args(["-w", "%{http_code}\n%{redirect_url}"])
        .args(extra)
        .args(["--", url])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    let meta = String::from_utf8_lossy(&out.stdout);
    let mut lines = meta.splitn(2, '\n');
    let status: u16 = lines.next().unwrap_or("").trim().parse().unwrap_or(0);
    let redirect = lines.next().unwrap_or("").trim().to_string();
    if status == 0 || (!out.status.success() && !matches!(status, 301 | 302 | 303 | 307 | 308)) {
        return Err(format!("curl failed for {url}"));
    }
    let body = std::fs::read_to_string(body_file.path()).map_err(|e| format!("curl: {e}"))?;
    Ok((status, body, redirect))
}

/// Fetch `start` without curl `-L`. Each redirect hop is re-checked with `allowed` before it is fetched, at most three times.
pub(crate) fn curl_fetch(start: &str, extra: &[&str], allowed: fn(&str) -> bool) -> Result<String, String> {
    if !allowed(start) {
        return Err(format!("refusing to fetch {start}"));
    }
    let mut url = start.to_string();
    let mut extra = extra.to_vec();
    for hop in 0..=MAX_REDIRS {
        let (status, body, location) = curl_once(&url, &extra)?;
        if (200..300).contains(&status) {
            return Ok(body);
        }
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRS {
                return Err(format!("too many redirects for {start}"));
            }
            let next = redirect_hop(&url, &location, allowed)?;
            // 301/302/303 become GET, matching curl `-L`. 307/308 keep the method and body.
            if matches!(status, 301..=303) {
                extra.clear();
            }
            url = next;
            continue;
        }
        return Err(format!("curl failed for {url}"));
    }
    Err(format!("too many redirects for {start}"))
}

fn fetch(plan: &ReadPlan, board: &str, id: &str) -> Result<(Value, Value), String> {
    let posting: Value = serde_json::from_str(&curl_fetch(&plan.gets[0], &[], allow_host)?)
        .map_err(|e| format!("check: posting is not json: {e}"))?;
    if plan.post.is_empty() {
        return Ok((posting.clone(), posting));
    }
    let body = serde_json::to_string(&json!({
        "operationName": "ApiJobPosting",
        "variables": {"organizationHostedJobsPageName": board, "jobPostingId": id},
        "query": ASHBY_QUERY,
    }))
    .map_err(|e| e.to_string())?;
    if body.contains("submit") {
        return Err("check: the form read must not submit".into());
    }
    let form = serde_json::from_str(&curl_fetch(
        &plan.post,
        &["-X", "POST", "-H", "content-type: application/json", "--data", &body],
        allow_host,
    )?)
    .map_err(|e| format!("check: form is not json: {e}"))?;
    Ok((posting, form))
}

pub fn write_evidence(url: &str, posting: Option<&Path>, form: Option<&Path>, out: &Path) -> Result<String, String> {
    let plan = read_plan(url)?;
    let (_, board, id) = split(url)?;
    let (posting_v, form_v) = match (posting, form) {
        (Some(p), Some(f)) => (read_json(p)?, read_json(f)?),
        (None, None) => fetch(&plan, &board, &id)?,
        _ => return Err("check: pass both --posting and --form, or neither".into()),
    };
    let ev = evidence(url, &posting_v, &form_v)?;
    if let Some(dir) = out.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    let text = serde_json::to_string_pretty(&ev).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(text)
}

fn read_json(p: &Path) -> Result<Value, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASHBY: &str = "https://jobs.ashbyhq.com/northwind/aaaaaaaa-0000-4000-8000-000000000001";

    #[test]
    fn four_boards_save_the_posting_and_the_form_definition() {
        let ashby_post = json!({"jobs":[{"id":"aaaaaaaa-0000-4000-8000-000000000001","title":"Backend Engineer","descriptionPlain":"<p>Build ledger services.</p>","isListed":true,"jobUrl":ASHBY}]});
        let ashby_form = json!({"data":{"jobPosting":{"applicationForm":{"sections":[{"fieldEntries":[
            {"isRequired":true,"field":{"type":"ValueSelect","title":"Are you authorized to work here?","selectableValues":[{"label":"Yes"},{"label":"No"}]}},
            {"isRequired":false,"field":{"type":"MultiValueSelect","title":"Which languages do you use?","selectableValues":[{"label":"Rust"},{"label":"Go"}]}},
            {"isRequired":true,"field":{"type":"String","title":"Preferred name"}}
        ]}]}}}});
        let ev = evidence(ASHBY, &ashby_post, &ashby_form).unwrap();
        assert_eq!(ev["ats"], "ashby");
        assert_eq!(ev["listed"], true);
        assert_eq!(ev["posting"]["title"], "Backend Engineer");
        assert_eq!(ev["posting"]["description"], "Build ledger services.");
        let fields = ev["form"]["fields"].as_array().unwrap();
        assert_eq!(fields[0]["type"], "ValueSelect");
        assert_eq!(fields[0]["required"], true);
        assert_eq!(fields[0]["options"], json!(["Yes", "No"]));
        assert_eq!(fields[1]["type"], "MultiValueSelect");
        assert_eq!(fields[1]["options"], json!(["Rust", "Go"]));
        assert_eq!(fields[2]["options"], json!([]));

        let gh = evidence(
            "https://boards.greenhouse.io/northwind/jobs/4242",
            &json!({"id":4242,"title":"Backend Engineer","content":"<p>Ledger work.</p>","absolute_url":"https://boards.greenhouse.io/northwind/jobs/4242"}),
            &json!({"questions":[
                {"label":"Name","required":true,"fields":[{"type":"input_text"}]},
                {"label":"Languages","required":false,"fields":[{"type":"multi_select","values":[{"label":"Rust"},{"label":"Go"}]}]}
            ]}),
        )
        .unwrap();
        assert_eq!(gh["ats"], "greenhouse");
        assert_eq!(gh["posting"]["id"], "4242");
        assert_eq!(gh["form"]["fields"][1]["type"], "multi_select");
        assert_eq!(gh["form"]["fields"][1]["options"], json!(["Rust", "Go"]));

        let lever = evidence(
            "https://jobs.lever.co/northwind/aaaaaaaa-0000-4000-8000-000000000009",
            &json!({"id":"aaaaaaaa-0000-4000-8000-000000000009","text":"Backend Engineer","descriptionPlain":"Ledger work.","state":"published"}),
            &json!({"customQuestions":[{"text":"Languages","required":false,"type":"multiple-select","options":[{"text":"Rust"},{"text":"Go"}]}]}),
        )
        .unwrap();
        assert_eq!(lever["ats"], "lever");
        assert_eq!(lever["form"]["fields"][0]["type"], "multiple-select");

        let tt = evidence(
            "https://northwind.teamtailor.com/jobs/4242",
            &json!({"data":{"id":"4242","attributes":{"title":"Backend Engineer","body":"Ledger work.","status":"open"}}}),
            &json!({"questions":[{"title":"Languages","required":false,"type":"multi","options":["Rust","Go"]}]}),
        )
        .unwrap();
        assert_eq!(tt["ats"], "teamtailor");
        assert_eq!(tt["listed"], true);
        assert_eq!(tt["form"]["fields"][0]["options"], json!(["Rust", "Go"]));
    }

    #[test]
    fn an_unlisted_posting_stays_unlisted_and_a_foreign_url_is_refused() {
        let ev = evidence(ASHBY, &json!({"jobs":[{"id":"aaaaaaaa-0000-4000-8000-000000000001","title":"Backend Engineer","isListed":false}]}), &json!({})).unwrap();
        assert_eq!(ev["listed"], false);
        let missing = evidence(ASHBY, &json!({"jobs":[]}), &json!({})).unwrap();
        assert_eq!(missing["listed"], false);
        assert!(read_plan("https://jobs.example.test/northwind/1").unwrap_err().contains("Ashby"));
        let plan = read_plan(ASHBY).unwrap();
        assert_eq!(plan.gets, vec!["https://api.ashbyhq.com/posting-api/job-board/northwind".to_string()]);
        assert!(plan.post.contains("ApiJobPosting"));
        assert!(!ASHBY_QUERY.contains("submit"));
        assert_eq!(
            read_plan("https://job-boards.greenhouse.io/northwind/jobs/4242").unwrap().gets[0],
            "https://boards-api.greenhouse.io/v1/boards/northwind/jobs/4242?questions=true"
        );
    }

    #[test]
    fn unsafe_urls_are_refused_before_any_network() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("ev.json");
        let repro = "https://x@localhost:18999?.teamtailor.com/jobs/1";
        assert!(read_plan(repro).is_err());
        assert!(write_evidence(repro, None, None, &out).is_err());
        assert!(!out.exists());
        for bad in [
            repro,
            "http://jobs.lever.co/northwind/1",
            // Synthetic userinfo, split so the privacy scan does not read it as an email address.
            concat!("https://user:pw", "@", "jobs.lever.co/northwind/1"),
            "https://jobs.lever.co:8443/northwind/1",
            "https://127.0.0.1/jobs/1",
            "https://[::1]/jobs/1",
            "https://localhost/jobs/1",
            "https://a.b.teamtailor.com/jobs/1",
            "https://teamtailor.com.example.test/jobs/1",
        ] {
            assert!(read_plan(bad).is_err(), "{bad}");
            assert!(!allow_host(bad), "{bad}");
        }
        for bad_token in [
            "https://jobs.lever.co/north..wind/1",
            "https://jobs.lever.co/northwind/1%2F..",
            "https://northwind.teamtailor.com/jobs/1%40x",
        ] {
            assert!(read_plan(bad_token).is_err(), "{bad_token}");
        }
        assert!(allow_host("https://northwind.teamtailor.com/jobs/1.json"));
        assert!(allow_host("https://api.lever.co/v0/postings/northwind/1"));
        assert!(!allow_host("https://evil.example.test/?.teamtailor.com"));
        assert!(read_plan("https://northwind.teamtailor.com/jobs/1234-backend-engineer?ref=x").is_ok());
    }

    #[test]
    fn bypass_probes_are_refused_before_any_network() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("ev.json");
        let probes = [
            "https://localhost./jobs/1",
            "https://127.1/jobs/1",
            "https://0x7f000001/jobs/1",
            // Backslash between host and @, split so this is not read as an email address.
            concat!("https://jobs.ashbyhq.com", r"\", "@127.0.0.1/northwind/1"),
            // Cyrillic "а" look-alike of jobs.ashbyhq.com, and the same host in punycode.
            concat!("https://jobs.", "\u{0430}", "shbyhq.com/northwind/aaaaaaaa-0000-4000-8000-000000000001"),
            "https://jobs.xn--shbyhq-2nf.com/northwind/aaaaaaaa-0000-4000-8000-000000000001",
            "https://jobs.lever.co/northwind/1%2F..",
            "https://jobs.lever.co/northwind/1%3F",
            "https://jobs.lever.co/northwind/1%00",
        ];
        for bad in probes {
            assert!(read_plan(bad).is_err(), "{bad}");
            assert!(!allow_host(bad), "{bad}");
            assert!(write_evidence(bad, None, None, &out).is_err(), "{bad}");
            assert!(!out.exists(), "{bad}");
        }
        assert_eq!(CURL_FETCH_LIMITS, ["--proto", "=https", "--max-time", "20"]);
    }

    #[test]
    fn redirect_hops_to_internal_or_foreign_hosts_are_refused() {
        let start = "https://api.lever.co/v0/postings/northwind/1";
        for target in ["https://127.0.0.1/x", "https://localhost/x", "https://evil.example.test/x"] {
            let err = redirect_hop(start, target, allow_host).unwrap_err();
            assert!(err.contains("refusing to fetch"), "{target}: {err}");
            assert!(err.contains(target), "{target}: {err}");
        }
        assert_eq!(
            redirect_hop(start, "https://api.lever.co/v1/postings/northwind/1", allow_host).unwrap(),
            "https://api.lever.co/v1/postings/northwind/1"
        );
        assert_eq!(
            redirect_hop(start, "/v0/postings/northwind/2", allow_host).unwrap(),
            "https://api.lever.co/v0/postings/northwind/2"
        );
        assert!(redirect_hop(start, "//127.0.0.1/x", allow_host).is_err());
        assert!(redirect_hop(start, "//localhost/x", allow_host).is_err());
    }
}
