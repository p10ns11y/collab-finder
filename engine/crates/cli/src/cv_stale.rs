//! KSP-136 stale-copy report: every CV copy under the given roots, with its hash and what it maps
//! to (the source of truth or a release), and whether it still carries a phone field. Read-only:
//! paths, hashes and booleans only, never a field value.
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct CvCopy {
    pub path: PathBuf,
    pub mtime: String,
    pub sha256: String,
    /// "source" | "release v<N>" | "differs" (data copy) | "unmapped" (PDF)
    pub maps_to: String,
    /// None when it could not be read (e.g. no pdftotext)
    pub phone_field: Option<bool>,
    /// Only with a digits file: whether the stored number appears (any separators)
    pub number: Option<bool>,
}

const SKIP_DIRS: [&str; 6] = [".git", "node_modules", "target", ".next", ".cache", ".build"];

fn is_cv_name(name: &str) -> bool {
    let n = name.to_lowercase();
    let data = (n.starts_with("cvdata") && (n.ends_with(".json") || n.ends_with(".toon"))) || n == "cv.json";
    let pdf = n.ends_with(".pdf") && (n.contains("cv") || n.contains("resume"));
    data || pdf
}

/// Every CV data file or CV/resume PDF under the roots (symlinks not followed; vendor dirs skipped).
pub fn find_copies(roots: &[PathBuf]) -> Vec<PathBuf> {
    scan(roots).0
}

/// Like `find_copies`, and also every root or folder that could not be read (missing root,
/// permission denied, bad entry), so `--strict` can refuse a scan that did not see everything.
pub fn scan(roots: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    fn walk(d: &Path, acc: &mut Vec<PathBuf>, bad: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else {
            bad.push(d.to_path_buf());
            return;
        };
        for e in rd {
            let Ok(e) = e else {
                bad.push(d.to_path_buf());
                continue;
            };
            let Ok(ft) = e.file_type() else {
                bad.push(e.path());
                continue;
            };
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() && !SKIP_DIRS.contains(&name.as_str()) {
                walk(&e.path(), acc, bad);
            } else if ft.is_file() && is_cv_name(&name) {
                acc.push(e.path());
            }
        }
    }
    let (mut acc, mut bad) = (Vec::new(), Vec::new());
    for r in roots {
        walk(r, &mut acc, &mut bad);
    }
    acc.sort();
    bad.sort();
    bad.dedup();
    (acc, bad)
}

/// cv.pdf sha256 -> release version, from every `<out>/v<N>/manifest.json`.
pub fn release_shas(out: &Path) -> HashMap<String, u64> {
    let mut m = HashMap::new();
    let Ok(rd) = std::fs::read_dir(out) else { return m };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(n) = name.strip_prefix('v').and_then(|x| x.parse::<u64>().ok()) else { continue };
        let Ok(b) = std::fs::read(e.path().join("manifest.json")) else { continue };
        if let Some(sha) =
            serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["files"]["cv.pdf"].as_str().map(String::from))
        {
            m.insert(sha, n);
        }
    }
    m
}

/// KSP-136 pack check: a pack may hold a CV PDF only when its sha256 is a released `cv.pdf`
/// (one source of truth -> release -> pack). Returns the release version.
pub fn pack_cv_check(pdf: &[u8], out: &Path) -> Result<u64, String> {
    if !out.is_dir() {
        return Err(format!("{}: no release dir", out.display()));
    }
    let sha = crate::cv_release::sha256_hex(pdf);
    release_shas(out).get(&sha).copied().ok_or_else(|| format!("CV {sha} maps to no release under {}", out.display()))
}

/// Whether `digits` occurs in `text` with only phone separators between its digits.
pub fn has_number(text: &str, digits: &str) -> bool {
    let squeezed: String =
        text.chars().filter(|c| !matches!(c, ' ' | '-' | '(' | ')' | '.' | '/' | '+' | '\u{a0}')).collect();
    let b = squeezed.as_bytes();
    squeezed.match_indices(digits).any(|(i, _)| {
        let before = i == 0 || !b[i - 1].is_ascii_digit();
        let after = b.get(i + digits.len()).is_none_or(|c| !c.is_ascii_digit());
        before && after
    })
}

fn toon_has_phone(s: &str) -> bool {
    s.lines().any(|l| l.split_once(':').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("phone")))
}

fn text_has_phone(t: &str) -> bool {
    let l = t.to_lowercase();
    l.contains("phone") || l.contains("tel:")
}

fn mtime(path: &Path) -> Result<String, String> {
    let md = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let t: chrono::DateTime<chrono::Local> = md.modified().map_err(|e| e.to_string())?.into();
    Ok(t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
}

pub fn classify(
    path: &Path,
    source_sha: &str,
    releases: &HashMap<String, u64>,
    pdf_text: &dyn Fn(&Path) -> Option<String>,
    digits: Option<&str>,
) -> Result<CvCopy, String> {
    classify_with(path, source_sha, releases, pdf_text, digits, None)
}

fn is_public_copy(bytes: &[u8], is_pdf: bool, public: Option<&Value>) -> bool {
    if is_pdf {
        return false;
    }
    let Some(public) = public else { return false };
    serde_json::from_slice::<Value>(bytes).is_ok_and(|v| &v == public)
}

pub fn classify_with(
    path: &Path,
    source_sha: &str,
    releases: &HashMap<String, u64>,
    pdf_text: &dyn Fn(&Path) -> Option<String>,
    digits: Option<&str>,
    public: Option<&Value>,
) -> Result<CvCopy, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sha256 = crate::cv_release::sha256_hex(&bytes);
    let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let maps_to = match releases.get(&sha256) {
        _ if sha256 == source_sha => "source".to_string(),
        Some(n) => format!("release v{n}"),
        _ if is_public_copy(&bytes, is_pdf, public) => "public".into(),
        None if is_pdf => "unmapped".into(),
        None => "differs".into(),
    };
    let text = if is_pdf { pdf_text(path) } else { Some(String::from_utf8_lossy(&bytes).into_owned()) };
    let phone_field = text.as_deref().map(|t| {
        let lower = path.to_string_lossy().to_lowercase();
        if is_pdf {
            text_has_phone(t)
        } else if lower.ends_with(".toon") {
            toon_has_phone(t)
        } else {
            serde_json::from_str::<Value>(t).map_or(true, |v| crate::cv_release::refuse_phone(&v).is_err())
        }
    });
    let number = digits.and_then(|d| text.as_deref().map(|t| has_number(t, d)));
    Ok(CvCopy { path: path.into(), mtime: mtime(path)?, sha256, maps_to, phone_field, number })
}

pub fn render_tsv(copies: &[CvCopy]) -> String {
    let b = |x: Option<bool>| match x {
        Some(true) => "yes",
        Some(false) => "no",
        None => "-",
    };
    let mut s = String::from("path\tmtime\tsha256\tmaps_to\tphone_field\tnumber\n");
    for c in copies {
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            c.path.display(),
            c.mtime,
            c.sha256,
            c.maps_to,
            b(c.phone_field),
            b(c.number)
        ));
    }
    s
}

fn pdftotext(p: &Path) -> Option<String> {
    let o = std::process::Command::new("pdftotext").arg("-q").arg(p).arg("-").output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// `kanithanj cv stale-report`: TSV on stdout; with `strict`, Err while any copy is neither the
/// source nor a release.
pub fn cmd_stale_report(
    source: &Path,
    out: &Path,
    roots: &[PathBuf],
    digits_file: Option<&Path>,
    strict: bool,
) -> Result<String, String> {
    let src = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let source_sha = crate::cv_release::sha256_hex(&src);
    let digits = match digits_file {
        Some(f) => {
            let d: String = std::fs::read_to_string(f)
                .map_err(|e| format!("{}: {e}", f.display()))?
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            if d.len() < 6 {
                return Err("digits file holds too few digits".into());
            }
            Some(d)
        }
        None => None,
    };
    let public = crate::cv_release::parse_cv(&src).ok().and_then(|cv| crate::cv_release::public_projection(&cv).ok());
    let rel = release_shas(out);
    let (found, unreadable) = scan(roots);
    for u in &unreadable {
        eprintln!("cannot read {}", u.display());
    }
    if strict && !unreadable.is_empty() {
        let list: Vec<String> = unreadable.iter().map(|u| u.display().to_string()).collect();
        return Err(format!("cannot read {}: --strict needs every root and folder readable", list.join(", ")));
    }
    let copies = found
        .iter()
        .filter(|p| std::fs::canonicalize(p).ok() != std::fs::canonicalize(source).ok())
        .map(|p| classify_with(p, &source_sha, &rel, &pdftotext, digits.as_deref(), public.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;
    let tsv = render_tsv(&copies);
    let drift = copies
        .iter()
        .filter(|c| c.maps_to != "source" && c.maps_to != "public" && !c.maps_to.starts_with("release"))
        .count();
    if strict && drift > 0 {
        print!("{tsv}");
        let noun = if drift == 1 { "copy" } else { "copies" };
        return Err(format!("{drift} {noun} differ from the source of truth or map to no release"));
    }
    Ok(tsv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DIGITS: &str = "15550100";

    fn none(_: &Path) -> Option<String> {
        None
    }

    fn put(p: &Path, b: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    #[test]
    fn finds_data_and_pdf_copies_and_skips_vendor_dirs() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        for f in [
            "a/src/data/cvdata.toon",
            "a/src/data/cvdata.json",
            "b/cvdata.example.json",
            "c/cv.json",
            "p/Alex-Example-CV.pdf",
            "p/resume-x.pdf",
            "p/notes.md",
            "p/report.pdf",
            "a/node_modules/x/cvdata.json",
            "a/.git/cvdata.json",
            "a/target/cv.pdf",
        ] {
            put(&r.join(f), b"x");
        }
        let mut got: Vec<_> = find_copies(&[r.to_path_buf()])
            .into_iter()
            .map(|p| p.strip_prefix(r).unwrap().display().to_string())
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                "a/src/data/cvdata.json",
                "a/src/data/cvdata.toon",
                "b/cvdata.example.json",
                "c/cv.json",
                "p/Alex-Example-CV.pdf",
                "p/resume-x.pdf"
            ]
        );
    }

    #[test]
    fn classifies_against_source_and_releases_with_phone_booleans() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let clean = serde_json::to_vec(&json!({"schema": 1, "person": {"name": "Alex Example"}})).unwrap();
        let src_sha = crate::cv_release::sha256_hex(&clean);
        put(&r.join("same/cv.json"), &clean);
        put(&r.join("old/cvdata.json"), &serde_json::to_vec(&json!({"contact": {"phone": "+1 555 0100"}})).unwrap());
        put(&r.join("old/cvdata.toon"), b"name: Alex\ncontact:\n  phone: +1 555 01 00\n");
        put(&r.join("out/v2/cv.pdf"), b"%PDF released");
        put(
            &r.join("out/v2/manifest.json"),
            json!({"files": {"cv.pdf": crate::cv_release::sha256_hex(b"%PDF released")}}).to_string().as_bytes(),
        );
        put(&r.join("pack/Alex-CV.pdf"), b"%PDF stray");
        let rel = release_shas(&r.join("out"));
        let text = |p: &Path| {
            Some(if p.ends_with("Alex-CV.pdf") { "Alex  Tel: +1 555-0100".to_string() } else { "Alex".to_string() })
        };
        let c = |f: &str| classify(&r.join(f), &src_sha, &rel, &text, Some(DIGITS)).unwrap();
        let same = c("same/cv.json");
        assert_eq!((same.maps_to.as_str(), same.phone_field, same.number), ("source", Some(false), Some(false)));
        assert_eq!(same.sha256, src_sha);
        assert!(same.mtime.starts_with("20"), "{}", same.mtime);
        let j = c("old/cvdata.json");
        assert_eq!((j.maps_to.as_str(), j.phone_field, j.number), ("differs", Some(true), Some(true)));
        let t = c("old/cvdata.toon");
        assert_eq!((t.phone_field, t.number), (Some(true), Some(true)));
        let v = c("out/v2/cv.pdf");
        assert_eq!((v.maps_to.as_str(), v.phone_field, v.number), ("release v2", Some(false), Some(false)));
        let s = c("pack/Alex-CV.pdf");
        assert_eq!((s.maps_to.as_str(), s.phone_field, s.number), ("unmapped", Some(true), Some(true)));
        // no extractor: unknown, not "false"
        assert_eq!(classify(&r.join("pack/Alex-CV.pdf"), &src_sha, &rel, &none, None).unwrap().phone_field, None);
        // without a digits file the number column stays empty
        assert_eq!(classify(&r.join("old/cvdata.json"), &src_sha, &rel, &none, None).unwrap().number, None);
    }

    #[test]
    fn tsv_has_paths_hashes_and_booleans_only() {
        let c = CvCopy {
            path: "/x/cv.json".into(),
            mtime: "2026-10-28T00:00:00+01:00".into(),
            sha256: "ab".into(),
            maps_to: "differs".into(),
            phone_field: Some(true),
            number: None,
        };
        let t = render_tsv(&[c]);
        assert_eq!(t.lines().next().unwrap(), "path\tmtime\tsha256\tmaps_to\tphone_field\tnumber");
        assert_eq!(t.lines().nth(1).unwrap(), "/x/cv.json\t2026-10-28T00:00:00+01:00\tab\tdiffers\tyes\t-");
    }

    #[test]
    fn strict_fails_on_a_missing_root() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("cv.json");
        put(&src, b"{}");
        let gone = d.path().join("no-such-root");
        let r = cmd_stale_report(&src, &d.path().join("out"), std::slice::from_ref(&gone), None, true);
        assert!(r.unwrap_err().contains("cannot read"), "missing root must fail --strict");
        // without --strict the report still runs
        assert!(cmd_stale_report(&src, &d.path().join("out"), &[gone], None, false).is_ok());
    }

    #[test]
    fn strict_fails_on_an_unreadable_folder_holding_a_differing_copy() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("cv.json");
        put(&src, b"{}");
        let locked = d.path().join("root/locked");
        put(&locked.join("cvdata.json"), b"{\"different\":1}");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let r = cmd_stale_report(&src, &d.path().join("out"), &[d.path().join("root")], None, true);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        let e = r.unwrap_err();
        assert!(e.contains("cannot read") && e.contains("locked"), "{e}");
    }

    #[test]
    fn strict_accepts_a_public_projection_copy() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let src_val = json!({
            "schema": 1,
            "person": {"name": "Alex Example", "email": "alex@example.com", "private_notes": "hide me"},
            "secret_flag": true
        });
        let src = r.join("sot/cv.json");
        put(&src, &serde_json::to_vec(&src_val).unwrap());
        let public = crate::cv_release::public_projection(&src_val).unwrap();
        put(&r.join("copies/cvdata.json"), &crate::cv_project::encode_public(&public).unwrap());
        let tsv = cmd_stale_report(&src, &r.join("out"), &[r.join("copies")], None, true).unwrap();
        assert!(tsv.contains("\tpublic\t"), "{tsv}");
        assert!(!tsv.contains("hide me") && !tsv.contains("secret_flag"), "values stay out of the report");
    }

    #[test]
    fn pack_cv_check_accepts_only_released_pdfs() {
        let t = tempfile::tempdir().unwrap();
        let v = t.path().join("v3");
        std::fs::create_dir_all(&v).unwrap();
        let released = b"%PDF released";
        let sha = crate::cv_release::sha256_hex(released);
        std::fs::write(v.join("manifest.json"), json!({"files": {"cv.pdf": sha}}).to_string()).unwrap();
        assert_eq!(pack_cv_check(released, t.path()), Ok(3));
        let e = pack_cv_check(b"%PDF hand-edited", t.path()).unwrap_err();
        assert!(e.contains("no release"), "{e}");
        assert!(pack_cv_check(released, &t.path().join("missing")).is_err());
    }
}
