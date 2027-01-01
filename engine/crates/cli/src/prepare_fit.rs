//! Resolve public profile, claims and facts under the tracker home, then compute a text_fit score.
use kanithanj_core::select::text_fit::{
    self, default_weights, scores_file_entry_with_digest, FitContext, ProfileFacts, TextFit,
};
use kanithanj_core::sweep::Posting;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn first_file(cands: &[PathBuf]) -> Option<PathBuf> {
    cands.iter().find(|p| p.is_file()).cloned()
}

/// Public skill graph: `$KANITHANJ_PROFILE_PUBLIC`, `$KANITHANJ_SELECT_CONFIG/profile.public.jsonl`, or under home.
pub fn profile_path(home: &Path) -> Option<PathBuf> {
    let mut c = vec![];
    if let Ok(p) = std::env::var("KANITHANJ_PROFILE_PUBLIC") {
        c.push(PathBuf::from(p));
    }
    if let Ok(d) = std::env::var("KANITHANJ_SELECT_CONFIG") {
        c.push(PathBuf::from(d).join("profile.public.jsonl"));
    }
    c.push(home.join("profile.public.jsonl"));
    c.push(home.join("select/profile.public.jsonl"));
    first_file(&c)
}

/// Claims used for text_fit (not `$KANITHANJ_CV_CLAIMS`, which is the CV-render env).
///
/// Resolution order (first existing readable file wins, except an explicit flag):
/// 1. `--claims <path>` when provided — missing or unreadable is an error,
///    not a silent fallback
/// 2. `$KANITHANJ_SELECT_CONFIG/cv-claims.md`, then `CLAIMS.md` (same config dir select uses)
/// 3. Tracker home: `cv/cv-claims.md`, `cv/CLAIMS.md`, `cv-claims.md`, `CLAIMS.md`
pub fn claims_path(home: &Path, explicit: Option<&Path>) -> Result<Option<PathBuf>, String> {
    if let Some(path) = explicit {
        if !path.is_file() {
            return Err(format!("--claims {}: not found", path.display()));
        }
        std::fs::File::open(path).map_err(|e| format!("--claims {}: {e}", path.display()))?;
        return Ok(Some(path.to_path_buf()));
    }
    Ok(first_file(&claims_candidates(
        home,
        None,
        std::env::var_os("KANITHANJ_SELECT_CONFIG").map(PathBuf::from).as_deref(),
    )))
}

fn claims_candidates(home: &Path, explicit: Option<&Path>, select_config: Option<&Path>) -> Vec<PathBuf> {
    let mut c = Vec::new();
    if let Some(p) = explicit {
        c.push(p.to_path_buf());
    }
    if let Some(d) = select_config {
        c.push(d.join("cv-claims.md"));
        c.push(d.join("CLAIMS.md"));
    }
    c.push(home.join("cv/cv-claims.md"));
    c.push(home.join("cv/CLAIMS.md"));
    c.push(home.join("cv-claims.md"));
    c.push(home.join("CLAIMS.md"));
    c
}

pub fn facts_path(home: &Path) -> Option<PathBuf> {
    let mut c = vec![];
    if let Ok(p) = std::env::var("KANITHANJ_PROFILE_FACTS") {
        c.push(PathBuf::from(p));
    }
    if let Ok(d) = std::env::var("KANITHANJ_SELECT_CONFIG") {
        c.push(PathBuf::from(d).join("profile.facts.json"));
    }
    c.push(home.join("profile.facts.json"));
    c.push(home.join("select/profile.facts.json"));
    if let Some(p) = profile_path(home) {
        if let Some(dir) = p.parent() {
            c.push(dir.join("profile.facts.json"));
        }
    }
    first_file(&c)
}

pub fn weights(home: &Path) -> Result<Value, String> {
    let mut c = vec![];
    if let Ok(d) = std::env::var("KANITHANJ_SELECT_CONFIG") {
        c.push(PathBuf::from(d).join("weights.json"));
    }
    c.push(home.join("select/weights.json"));
    if let Some(p) = first_file(&c) {
        let raw = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        return serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", p.display()));
    }
    Ok(default_weights())
}

fn load_facts(home: &Path) -> Result<ProfileFacts, String> {
    match facts_path(home) {
        Some(path) => {
            let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let v: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(ProfileFacts::from_value(&v))
        }
        None => Ok(ProfileFacts::default()),
    }
}

pub fn compute_for_posting(home: &Path, p: &Posting, claims_file: Option<&Path>) -> Result<TextFit, String> {
    let profile = match profile_path(home) {
        Some(path) => Some(std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?),
        None => None,
    };
    let claims = match claims_path(home, claims_file)? {
        Some(path) => Some(std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?),
        None => None,
    };
    let w = weights(home)?;
    let ctx = FitContext {
        location: p.location.clone(),
        remote: p.remote,
        firm: Some(p.firm.clone()),
        facts: load_facts(home)?,
    };
    text_fit::compute_with(&p.title, p.description.as_deref(), profile.as_deref(), claims.as_deref(), &w, &ctx)
}

pub fn generated_doc(posting_id: &str, fit: &TextFit) -> Value {
    scores_file_entry_with_digest(posting_id, fit, None)
}

pub fn inputs_digest(home: &Path, p: &Posting, claims_file: Option<&Path>) -> Result<String, String> {
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let profile = profile_path(home).map(|path| read(&path)).unwrap_or_default();
    let claims = match claims_path(home, claims_file)? {
        Some(path) => read(&path),
        None => String::new(),
    };
    let facts = facts_path(home).map(|path| read(&path)).unwrap_or_default();
    let w = serde_json::to_string(&weights(home)?).map_err(|e| e.to_string())?;
    Ok(text_fit::inputs_digest(&[&profile, &claims, &facts, &w, &p.title, p.description.as_deref().unwrap_or("")]))
}

/// Merge one posting's score into an existing generated file (or start a new one).
pub fn merge_generated(
    existing: Option<Value>,
    posting_id: &str,
    fit: &TextFit,
    digest: Option<&str>,
) -> Result<Value, String> {
    let mut doc = existing.unwrap_or_else(
        || json!({"note": "Generated by prepare from posting text plus the public profile and claims.", "scores": {}}),
    );
    if doc.get("scores").is_none() || doc["scores"].is_null() {
        doc["scores"] = json!({});
    }
    let Some(scores) = doc["scores"].as_object_mut() else {
        return Err("scores.generated.json: scores must be an object".into());
    };
    let entry = scores_file_entry_with_digest(posting_id, fit, digest);
    if let Some(row) = entry["scores"].get(posting_id) {
        scores.insert(posting_id.to_string(), row.clone());
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_fit() -> TextFit {
        TextFit {
            score: Some(10.0),
            role_fit: Some(1.0),
            kind: "text_fit".into(),
            family: None,
            basis: String::new(),
            skills: json!({}),
            unknown_reason: None,
            components: json!({}),
        }
    }

    #[test]
    fn merge_generated_rejects_non_object_scores() {
        let err = merge_generated(Some(json!({"scores": []})), "x", &sample_fit(), None).unwrap_err();
        assert!(err.contains("object"), "{err}");
    }

    #[test]
    fn merge_generated_treats_missing_or_null_scores_as_empty_object() {
        let doc = merge_generated(Some(json!({"note": "n"})), "x", &sample_fit(), Some("abc")).unwrap();
        assert_eq!(doc["scores"]["x"]["score"], 10.0);
        assert_eq!(doc["scores"]["x"]["inputs_digest"], "abc");
        let doc = merge_generated(Some(json!({"scores": null})), "x", &sample_fit(), None).unwrap();
        assert_eq!(doc["scores"]["x"]["score"], 10.0);
    }

    #[test]
    fn claims_path_prefers_explicit_then_select_config_then_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let cfg = tmp.path().join("cfg");
        let explicit = tmp.path().join("explicit.md");
        std::fs::create_dir_all(home.join("cv")).unwrap();
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(home.join("cv/cv-claims.md"), "home").unwrap();
        std::fs::write(cfg.join("cv-claims.md"), "cfg").unwrap();
        std::fs::write(&explicit, "explicit").unwrap();

        let got = first_file(&claims_candidates(&home, Some(&explicit), Some(&cfg))).unwrap();
        assert_eq!(got, explicit);

        let got = first_file(&claims_candidates(&home, None, Some(&cfg))).unwrap();
        assert_eq!(got, cfg.join("cv-claims.md"));

        let got = first_file(&claims_candidates(&home, None, None)).unwrap();
        assert_eq!(got, home.join("cv/cv-claims.md"));

        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("CLAIMS.md"), "cfg-claims").unwrap();
        let got = first_file(&claims_candidates(&home, None, Some(&other))).unwrap();
        assert_eq!(got, other.join("CLAIMS.md"));
    }

    #[test]
    fn claims_path_errors_when_explicit_file_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join("cv")).unwrap();
        std::fs::write(home.join("cv/cv-claims.md"), "home").unwrap();
        let missing = tmp.path().join("nope.md");
        let err = claims_path(&home, Some(&missing)).unwrap_err();
        assert!(err.contains("--claims"), "{err}");
        assert!(err.contains("not found"), "{err}");
        // Must not fall through to the home file.
        assert!(claims_path(&home, None).unwrap().is_some());
    }

    #[test]
    fn claims_path_errors_when_explicit_file_is_unreadable() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let path = tmp.path().join("secret.md");
        std::fs::write(&path, "secret").unwrap();
        let mut perm = std::fs::metadata(&path).unwrap().permissions();
        use std::os::unix::fs::PermissionsExt;
        perm.set_mode(0o000);
        std::fs::set_permissions(&path, perm).unwrap();
        let result = claims_path(&home, Some(&path));
        // Restore so the tempdir can be cleaned up.
        let mut perm = std::fs::metadata(&path).unwrap().permissions();
        perm.set_mode(0o644);
        std::fs::set_permissions(&path, perm).unwrap();
        match result {
            Err(err) => {
                assert!(err.contains("--claims"), "{err}");
            }
            Ok(_) => {
                // Root can still read mode 000; the missing-file test covers the user-visible error.
            }
        }
    }
}
