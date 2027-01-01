//! Map each form field to a fact on the CV, and render the one-page submit sheet.
//! A missing fact is left for the operator to type. Nothing here is invented.

use serde_json::{json, Value};
use std::path::Path;

fn own_words(low: &str) -> bool {
    ["essay", "why ", "why-", "cover letter", "tell us", "describe", "interested", "motivation", "in your own words"]
        .iter()
        .any(|k| low.contains(k))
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
    )
}

fn fields_of(form: &Value) -> Vec<Value> {
    form.pointer("/form/fields")
        .and_then(|v| v.as_array())
        .or_else(|| form.get("fields").and_then(|v| v.as_array()))
        .cloned()
        .unwrap_or_default()
}

fn skills(cv: &Value) -> Vec<String> {
    let mut out = vec![];
    for v in cv["skills"].as_array().into_iter().flatten() {
        let name = v.as_str().or_else(|| v["name"].as_str()).or_else(|| v["language"].as_str()).unwrap_or("").trim();
        if !name.is_empty() {
            out.push(name.to_string());
        }
    }
    out
}

fn one(field: &Value, cv: &Value) -> Value {
    let label = field["label"].as_str().unwrap_or("").trim().to_string();
    let ty = field["type"].as_str().unwrap_or("text").to_string();
    let required = field["required"].as_bool().unwrap_or(false);
    let low = label.to_lowercase();
    let hand = |why: &str| json!({"label": label, "type": ty, "required": required, "answer": Value::Null, "source": Value::Null, "hand": true, "hand_why": why});
    if low.contains("phone") || low.contains("mobile") || low.contains("telephone") {
        return hand("no phone on the CV");
    }
    if own_words(&low) {
        let mut prompts = vec![];
        if let Some(s) = cv.pointer("/person/name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            prompts.push(json!({"fact": s, "source": "$.person.name"}));
        }
        for name in skills(cv) {
            prompts.push(json!({"fact": name, "source": "$.skills"}));
        }
        return json!({
            "label": label, "type": ty, "required": required,
            "answer": Value::Null, "prose": "refused", "prompts": prompts,
            "source": Value::Null, "hand": true, "hand_why": "his own words; no drafted prose"
        });
    }
    if low.contains("email") || low.contains("e-mail") {
        return match cv.pointer("/person/email").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => {
                json!({"label": label, "type": ty, "required": required, "answer": s, "source": "$.person.email", "hand": false})
            }
            _ => hand("CV has no $.person.email"),
        };
    }
    if low.contains("name") && !low.contains("company") && !low.contains("user") {
        return match cv.pointer("/person/name").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => {
                json!({"label": label, "type": ty, "required": required, "answer": s, "source": "$.person.name", "hand": false})
            }
            _ => hand("CV has no $.person.name"),
        };
    }
    if is_multi(&ty) || low.contains("language") || low.contains("skill") {
        let names = skills(cv);
        if names.is_empty() {
            return hand("CV has no $.skills");
        }
        return json!({"label": label, "type": ty, "required": required, "answer": names, "source": "$.skills", "hand": false});
    }
    hand("no CV field matches this label")
}

pub fn map_answers(form: &Value, cv: &Value, cv_bytes: &[u8]) -> Value {
    let answers: Vec<Value> = fields_of(form).iter().map(|f| one(f, cv)).collect();
    json!({"source_sha256": crate::cv_release::sha256_hex(cv_bytes), "answers": answers})
}

pub fn submit_sheet(mapped: &Value) -> String {
    let mut s = String::from("# Submit sheet\n\n");
    let mut hands = vec![];
    for a in mapped["answers"].as_array().into_iter().flatten() {
        let label = a["label"].as_str().unwrap_or("?");
        let ty = a["type"].as_str().unwrap_or("?");
        let req = if a["required"].as_bool() == Some(true) { "required" } else { "optional" };
        if a["prose"].as_str() == Some("refused") {
            s.push_str(&format!("- {label} ({ty}, {req}): prose refused\n"));
            for p in a["prompts"].as_array().into_iter().flatten() {
                s.push_str(&format!(
                    "  prompt: {} (source: {})\n",
                    p["fact"].as_str().unwrap_or("?"),
                    p["source"].as_str().unwrap_or("?")
                ));
            }
            hands.push(label.to_string());
            continue;
        }
        let answer = match &a["answer"] {
            Value::String(t) => t.clone(),
            Value::Array(xs) => xs.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "),
            _ => "type this by hand".into(),
        };
        let source = a["source"].as_str().unwrap_or("type this by hand");
        s.push_str(&format!("- {label} ({ty}, {req}): {answer}\n  source: {source}\n"));
        if a["hand"].as_bool() == Some(true) {
            hands.push(label.to_string());
        }
    }
    s.push_str("\n## Type by hand\n");
    if hands.is_empty() {
        s.push_str("- none\n");
    } else {
        for h in hands {
            s.push_str(&format!("- {h}\n"));
        }
    }
    s.push_str("\n## Risks\n- Enter in a single-line field can submit the form.\n- Resume autofill overwrites fields you already typed.\n");
    s
}

fn read(p: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))
}

pub fn write_answers(form: &Path, cv: &Path, out: &Path) -> Result<String, String> {
    let fb = read(form)?;
    let cb = read(cv)?;
    let form: Value = serde_json::from_slice(&fb).map_err(|e| format!("{}: {e}", form.display()))?;
    let cv_v: Value = serde_json::from_slice(&cb).map_err(|e| format!("{}: {e}", cv.display()))?;
    let mapped = map_answers(&form, &cv_v, &cb);
    let text = serde_json::to_string_pretty(&mapped).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(text)
}

pub fn write_sheet(form: &Path, cv: Option<&Path>, out: &Path) -> Result<String, String> {
    let fb = read(form)?;
    let form: Value = serde_json::from_slice(&fb).map_err(|e| format!("{}: {e}", form.display()))?;
    let (cv_v, bytes) = match cv {
        Some(p) => {
            let b = read(p)?;
            let v = serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))?;
            (v, b)
        }
        None => (json!({}), Vec::new()),
    };
    let text = submit_sheet(&map_answers(&form, &cv_v, &bytes));
    std::fs::write(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Value {
        json!({"form":{"fields":[
            {"label":"Preferred name","type":"String","required":true},
            {"label":"Which languages do you use?","type":"MultiValueSelect","required":false,"options":["Rust","Go"]},
            {"label":"Phone","type":"String","required":true}
        ]}})
    }

    fn cv(name: &str) -> Value {
        json!({"person":{"name": name},"skills":[{"name":"Rust"},{"name":"TypeScript"}]})
    }

    #[test]
    fn each_answer_names_its_source_and_a_changed_source_is_re_rendered() {
        let a = map_answers(&form(), &cv("Alex Example"), br#"{"person":{"name":"Alex Example"}}"#);
        assert_eq!(a["answers"][0]["answer"], "Alex Example");
        assert_eq!(a["answers"][0]["source"], "$.person.name");
        assert_eq!(a["answers"][1]["answer"], json!(["Rust", "TypeScript"]));
        assert_eq!(a["answers"][1]["source"], "$.skills");
        assert_eq!(a["answers"][2]["hand"], true);
        assert_eq!(a["answers"][2]["source"], Value::Null);
        let b = map_answers(&form(), &cv("Sam Example"), br#"{"person":{"name":"Sam Example"}}"#);
        assert_eq!(b["answers"][0]["answer"], "Sam Example");
        assert_ne!(a["source_sha256"], b["source_sha256"]);
        let sheet = submit_sheet(&a);
        assert!(sheet.contains("- Preferred name (String, required): Alex Example"), "{sheet}");
        assert!(sheet.contains("source: $.person.name"), "{sheet}");
        assert!(
            sheet.contains("- Which languages do you use? (MultiValueSelect, optional): Rust, TypeScript"),
            "{sheet}"
        );
        assert!(sheet.contains("- Phone (String, required): type this by hand"), "{sheet}");
        assert!(sheet.contains("## Type by hand\n- Phone\n"), "{sheet}");
        assert!(sheet.contains("Enter in a single-line field can submit the form."), "{sheet}");
        assert!(sheet.contains("Resume autofill overwrites fields you already typed."), "{sheet}");
    }

    #[test]
    fn his_own_words_are_prompts_and_never_an_invented_limit() {
        let form = json!({"fields":[
            {"label":"Why are you interested in this role?","type":"LongText","required":true},
            {"label":"Preferred name","type":"String","required":true}
        ]});
        let cv = cv("Alex Example");
        let cv_bytes = serde_json::to_vec(&cv).unwrap();
        let mapped = map_answers(&form, &cv, &cv_bytes);
        let essay = &mapped["answers"][0];
        assert_eq!(essay["prose"], "refused");
        assert!(essay["answer"].is_null());
        let prompts = essay["prompts"].as_array().unwrap();
        assert!(prompts.iter().any(|p| p["source"] == "$.person.name" && p["fact"] == "Alex Example"));
        assert!(prompts.iter().any(|p| p["source"] == "$.skills" && p["fact"] == "TypeScript"));
        let sheet = submit_sheet(&mapped);
        assert!(sheet.contains("prose refused"), "{sheet}");
        assert!(sheet.contains("prompt: Alex Example (source: $.person.name)"), "{sheet}");
        let banned = [
            "I don't know",
            "I have not",
            "I haven't",
            "no experience",
            "limited experience",
            "I cannot",
            "I'm not",
            "not familiar",
        ];
        let rendered = format!("{mapped}{sheet}");
        let cv_text = serde_json::to_string(&cv).unwrap();
        for phrase in banned {
            assert!(!cv_text.to_lowercase().contains(&phrase.to_lowercase()), "fixture contains {phrase}");
            assert!(!rendered.to_lowercase().contains(&phrase.to_lowercase()), "{phrase} in {rendered}");
        }
    }
}
