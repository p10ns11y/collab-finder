//! Prepared pack sections: CV release, fit score, form fields. Pure renders; `cmd_pack` does the reads.
use serde_json::Value;
use std::fmt::Write;
use std::path::Path;

/// Latest released CV under `<home>/cv/releases/v<N>/` (highest N with a manifest naming cv.pdf).
pub struct CvRef {
    pub version: String,
    pub sha256: String,
}

pub fn latest_cv_release(home: &Path) -> Option<CvRef> {
    let dirs = std::fs::read_dir(home.join("cv/releases")).ok()?;
    dirs.filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let n: u64 = name.strip_prefix('v')?.parse().ok()?;
            let m: Value = serde_json::from_slice(&std::fs::read(e.path().join("manifest.json")).ok()?).ok()?;
            let sha = m["files"]["cv.pdf"].as_str()?.to_string();
            Some((n, CvRef { version: name, sha256: sha }))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, c)| c)
}

pub fn cv_section(cv: Option<&CvRef>) -> String {
    match cv {
        Some(c) => format!(
            "## CV\n\n- Release: {v} (cv/releases/{v}/cv.pdf)\n- sha256: {s}\n- Check: `kanithanj cv pack-check`\n",
            v = c.version,
            s = c.sha256
        ),
        None => "## CV\n\n- Unknown: no released CV under cv/releases. Run `kanithanj cv release --out <home>/cv/releases`.\n".into(),
    }
}

/// A known score, with rank when the posting is in ranked.json.
pub fn fit_known(score: f64, kind: &str, rank: Option<(usize, usize)>) -> (String, Value) {
    let text = match rank {
        Some((i, n)) => format!("## Fit score\n\n- Known: {score} ({kind}), rank {} of {n}\n", i + 1),
        None => format!("## Fit score\n\n- Known: {score} ({kind})\n"),
    };
    (text, serde_json::json!({"known": true, "score": score, "kind": kind}))
}

/// An explicit unknown (never a guessed number).
pub fn fit_unknown(why: &str) -> (String, Value) {
    (format!("## Fit score\n\n- Unknown: {why}\n"), serde_json::json!({"known": false}))
}

/// `ranked` row for the posting (from ranked.json), if any.
pub fn fit_section(row: Option<(usize, usize, &Value)>) -> (String, Value) {
    match row.and_then(|(i, n, r)| r["score"].as_f64().map(|s| (i, n, s, r))) {
        Some((i, n, s, r)) => {
            let kind = r["score_kind"].as_str().unwrap_or("unknown");
            fit_known(s, kind, Some((i, n)))
        }
        None => fit_unknown("no scores file or score for this posting"),
    }
}

/// LinkedIn and any http URL in an answer are written as https.
pub fn https_url(value: &str) -> String {
    let s = value.trim();
    let lower = s.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")).unwrap_or(&lower);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    if let Some(path) = rest.strip_prefix("linkedin.com/") {
        let path = &s[s.len() - path.len()..];
        return format!("https://www.linkedin.com/{path}");
    }
    if s.to_ascii_lowercase().starts_with("http://") {
        return format!("https://{}", &s["http://".len()..]);
    }
    s.to_string()
}

fn single_line(ty: &str) -> bool {
    let t: String = ty.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    matches!(t.as_str(), "string" | "text" | "shorttext" | "singleline" | "url" | "email")
}

fn is_multi(ty: &str) -> bool {
    matches!(
        ty.to_ascii_lowercase().as_str(),
        "multi"
            | "multi_select"
            | "multivalueselect"
            | "multiple-select"
            | "multiple_select"
            | "multiple_choice"
            | "multiselect"
            | "multi-select"
    )
}

/// Fields from a saved form definition (`form.fields` on a check evidence file, or `fields`).
/// A multi-select is stored as a list. Every other field is stored as text.
pub fn stored_form(form: &Value) -> Value {
    let empty = Vec::new();
    let fields = form
        .pointer("/form/fields")
        .and_then(|v| v.as_array())
        .or_else(|| form.get("fields").and_then(|v| v.as_array()))
        .unwrap_or(&empty);
    let out: Vec<Value> = fields
        .iter()
        .map(|f| {
            let ty = f["type"].as_str().unwrap_or("text");
            let value = if is_multi(ty) { serde_json::json!([]) } else { serde_json::json!("") };
            serde_json::json!({
                "label": f["label"].as_str().unwrap_or(""),
                "type": ty,
                "required": f["required"].as_bool().unwrap_or(false),
                "value": value,
            })
        })
        .collect();
    serde_json::json!({"fields": out})
}

/// Ashby posting API (`applicationForm`) -> the form file `pack` reads.
pub fn capture_ashby(def: &Value, fetched_at: &str) -> Option<Value> {
    let root = def.pointer("/data/jobPosting/applicationForm").or_else(|| def.get("applicationForm"))?;
    let mut fields = vec![];
    for section in root["sections"].as_array().into_iter().flatten() {
        for entry in section["fieldEntries"].as_array().into_iter().flatten() {
            let f = &entry["field"];
            let label = f["title"].as_str().unwrap_or("").trim();
            if label.is_empty() {
                continue;
            }
            let options: Vec<&str> = f["selectableValues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["label"].as_str().or_else(|| v["value"].as_str()))
                .collect();
            fields.push(serde_json::json!({
                "label": label,
                "type": f["type"].as_str().unwrap_or("String"),
                "required": entry["isRequired"].as_bool().unwrap_or(false),
                "options": options,
            }));
        }
    }
    if fields.is_empty() {
        return None;
    }
    Some(serde_json::json!({"source": "ashby", "fetched_at": fetched_at, "fields": fields}))
}

/// `form` = captured `forms/<posting_id>.json`: {source, fetched_at, fields:[{label,type,required}]},
/// or the Ashby posting API form definition, or a check evidence file with `form.fields`.
pub fn form_section(posting_id: &str, form: Option<&Value>) -> (String, usize) {
    let captured = form
        .filter(|f| f.get("fields").is_none() && f.pointer("/form/fields").is_none())
        .and_then(|f| capture_ashby(f, f["fetched_at"].as_str().unwrap_or("unknown time")));
    let form = captured.as_ref().or(form);
    let fields = form.and_then(|f| {
        f.pointer("/form/fields").and_then(|v| v.as_array()).or_else(|| f.get("fields").and_then(|v| v.as_array()))
    });
    let Some((f, fields)) = form.zip(fields) else {
        return (format!("## Form fields to fill\n\n- Unknown: no form capture at forms/{posting_id}.json\n"), 0);
    };
    let mut s = format!(
        "## Form fields to fill\n\nRead-only, from {} at {}. Nothing is filled for you.\n\n",
        f["source"].as_str().unwrap_or("unknown source"),
        f["fetched_at"].as_str().unwrap_or("unknown time")
    );
    for x in fields {
        let req = if x["required"].as_bool() == Some(true) { "required" } else { "optional" };
        let ty = x["type"].as_str().unwrap_or("?");
        let store = if is_multi(ty) { ", stored as a list" } else { "" };
        let value = x["value"].as_str().unwrap_or("");
        let shown = x["value"].as_str().map(https_url).filter(|v| !v.is_empty());
        let answer = shown.as_deref().map(|v| format!(": {v}")).unwrap_or_default();
        let flag = if single_line(ty) && (value.contains('\n') || value.chars().count() > 80) {
            " — long text on a single-line field"
        } else {
            ""
        };
        let _ = writeln!(s, "- [ ] {} ({ty}, {req}{store}){answer}{flag}", x["label"].as_str().unwrap_or("?"));
    }
    (s, fields.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_multi_select_from_the_saved_form_is_stored_as_a_list() {
        let evidence = json!({"form":{"fields":[
            {"label":"Which languages do you use?","type":"MultiValueSelect","required":false,"options":["Rust","Go"]},
            {"label":"Preferred name","type":"String","required":true,"options":[]},
            {"label":"Languages","type":"multi_select","required":false,"options":["Rust"]},
            {"label":"Stack","type":"multiple-select","required":false,"options":["Rust"]}
        ]}});
        let stored = stored_form(&evidence);
        assert_eq!(stored["fields"][0]["value"], json!([]));
        assert_eq!(stored["fields"][0]["type"], "MultiValueSelect");
        assert_eq!(stored["fields"][1]["value"], "");
        assert_eq!(stored["fields"][2]["value"], json!([]));
        assert_eq!(stored["fields"][3]["value"], json!([]));
        let (text, n) = form_section(
            "p1",
            Some(&json!({"source":"check","fetched_at":"2026-11-18","fields": evidence["form"]["fields"]})),
        );
        assert_eq!(n, 4);
        assert!(text.contains("stored as a list"), "{text}");
        assert!(!text.contains("Preferred name (String, required, stored as a list"), "{text}");
    }

    #[test]
    fn an_ashby_api_form_is_the_file_pack_reads() {
        let api = serde_json::json!({
            "data": {"jobPosting": {"applicationForm": {"sections": [{"fieldEntries": [
                {"isRequired": true, "field": {"type": "ValueSelect", "title": "Authorized to work here?", "selectableValues": [{"label": "Yes"}, {"label": "No"}]}},
                {"isRequired": false, "field": {"type": "MultiValueSelect", "title": "Languages", "selectableValues": [{"label": "Rust"}, {"label": "Go"}]}},
                {"isRequired": true, "field": {"type": "String", "title": "Preferred name"}}
            ]}]}}}
        });
        let (text, n) = form_section("northwind", Some(&api));
        assert_eq!(n, 3, "{text}");
        assert!(!text.contains("no form capture"), "{text}");
        assert!(
            text.contains("Preferred name") && text.contains("ValueSelect") && text.contains("MultiValueSelect"),
            "{text}"
        );
        assert!(text.contains("stored as a list"), "{text}");
        let file = capture_ashby(&api, "2026-11-18T12:00:00+00:00").unwrap();
        assert_eq!(file["source"], "ashby");
        assert_eq!(file["fields"][0]["options"], serde_json::json!(["Yes", "No"]));
        assert_eq!(file["fields"][1]["type"], "MultiValueSelect");
        let stored = stored_form(&file);
        assert_eq!(stored["fields"][1]["type"], "MultiValueSelect");
        assert_eq!(stored["fields"][1]["value"], json!([]));
    }

    #[test]
    fn an_answer_url_is_printed_as_https() {
        let form = serde_json::json!({"source":"ashby","fetched_at":"2026-11-18","fields":[
            {"label":"LinkedIn","type":"url","required":false,"value":"http://linkedin.com/in/alex-sample"},
            {"label":"Site","type":"url","required":false,"value":"http://jobs.example.test/a"},
            {"label":"Name","type":"String","required":true,"value":"Alex Sample"}
        ]});
        let (text, n) = form_section("northwind", Some(&form));
        assert_eq!(n, 3);
        assert!(text.contains("https://www.linkedin.com/in/alex-sample"), "{text}");
        assert!(text.contains("https://jobs.example.test/a"), "{text}");
        assert!(text.contains("Alex Sample"), "{text}");
        assert!(!text.contains("http://"), "{text}");
    }

    #[test]
    fn a_long_answer_on_a_single_line_field_is_flagged() {
        let long = "a".repeat(81);
        let form = serde_json::json!({"source":"ashby","fetched_at":"2026-11-18","fields":[
            {"label":"Why this role","type":"String","required":true,"value": long},
            {"label":"Note","type":"text","required":false,"value":"one line\nand another"},
            {"label":"Essay","type":"LongText","required":true,"value": long},
            {"label":"Name","type":"String","required":true,"value":"Alex Sample"}
        ]});
        let (text, n) = form_section("northwind", Some(&form));
        assert_eq!(n, 4, "{text}");
        assert!(text.contains("Why this role") && text.contains("long text on a single-line field"), "{text}");
        assert!(text.matches("long text on a single-line field").count() == 2, "{text}");
        assert!(text.contains("Alex Sample"), "{text}");
    }
}
