//! CV template build and layout verification (Typst + verify.py).
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn find_cv_root() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("KANITHANJ_CV_ROOT") {
        let root = PathBuf::from(p);
        if root.join("schema/cv.schema.json").is_file() {
            return Ok(root);
        }
        return Err(format!("KANITHANJ_CV_ROOT {}: missing schema/cv.schema.json", root.display()));
    }
    let mut dir = std::env::current_dir().map_err(|e| e.to_string())?;
    for _ in 0..12 {
        let cv = dir.join("cv");
        if cv.join("schema/cv.schema.json").is_file() {
            return Ok(cv);
        }
        if !dir.pop() {
            break;
        }
    }
    Err("could not find cv/ (run from repo root or set KANITHANJ_CV_ROOT)".into())
}

/// G10 claims file: `KANITHANJ_CV_CLAIMS`, or a sibling of the data file.
/// There is no bundled fallback: a CV outside the fixtures tree must bring its own table.
pub fn resolve_claims(_cv_root: &Path, data: &Path) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("KANITHANJ_CV_CLAIMS") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(dir) = data.parent() {
        for name in ["cv-claims.md", "CLAIMS.md"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Typst flags that pin fonts to the vendored `cv/fonts` (same layout on every machine).
pub fn typst_font_args(cv_root: &Path) -> Vec<std::ffi::OsString> {
    vec!["--font-path".into(), cv_root.join("fonts").into_os_string(), "--ignore-system-fonts".into()]
}

/// A font the template asks for but typst cannot find is a hard error (fallback changes the layout).
pub fn font_warning_error(stderr: &str) -> Result<(), String> {
    match stderr.lines().find(|l| l.contains("unknown font family")) {
        Some(l) => Err(format!("font not pinned: {}", l.trim())),
        None => Ok(()),
    }
}

/// Like `run`, but a successful typst run that warned about a missing font still fails.
fn run_typst(cmd: &mut Command) -> Result<(), String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(stderr.trim().to_string());
    }
    font_warning_error(&stderr)
}

/// A private typst root in the system temp dir: copies of `templates/`, `fonts/`, `schema/` and the
/// data as `input.json`. Nothing (real CV data included) is ever written inside the repo tree, and
/// the dir is removed on drop, including on panic/unwind.
pub struct StagedRoot {
    pub dir: tempfile::TempDir,
    pub data_rel: String,
}

/// Entries of a `read_dir`, failing on the first unreadable entry instead of skipping it.
pub(crate) fn dir_entries<T>(it: impl IntoIterator<Item = std::io::Result<T>>, dir: &Path) -> Result<Vec<T>, String> {
    it.into_iter().map(|e| e.map_err(|e| format!("{}: {e}", dir.display()))).collect()
}

pub fn stage_root(cv_root: &Path, data: &Path) -> Result<StagedRoot, String> {
    fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        for e in dir_entries(std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?, from)? {
            let (src, dst) = (e.path(), to.join(e.file_name()));
            if src.is_dir() {
                copy_tree(&src, &dst)?;
            } else {
                std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
            }
        }
        Ok(())
    }
    let dir = tempfile::Builder::new().prefix("kanithanj-cv-").tempdir().map_err(|e| e.to_string())?;
    for sub in ["templates", "fonts", "schema"] {
        copy_tree(&cv_root.join(sub), &dir.path().join(sub))?;
    }
    std::fs::copy(data, dir.path().join("input.json")).map_err(|e| format!("{}: {e}", data.display()))?;
    Ok(StagedRoot { dir, data_rel: "input.json".into() })
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    Err(format!("{}{}", stderr.trim(), if stdout.is_empty() { String::new() } else { format!("\n{stdout}") }))
}

pub fn cmd_build(data: &Path, template: &str, output: &Path, w: &str) -> Result<String, String> {
    cmd_build_at(data, template, output, w, None)
}

/// `epoch` pins the PDF creation date (typst honours SOURCE_DATE_EPOCH) so equal inputs give equal bytes.
/// Claims are resolved from `data` (the file the caller asked to build).
pub fn cmd_build_at(data: &Path, template: &str, output: &Path, w: &str, epoch: Option<u64>) -> Result<String, String> {
    build_and_verify(data, template, output, w, epoch, data)
}

/// Like `cmd_build_at`, but G10 looks up claims next to `claims_from` (the user's file), not a
/// staged copy that has no sibling table.
fn build_and_verify(
    data: &Path,
    template: &str,
    output: &Path,
    w: &str,
    epoch: Option<u64>,
    claims_from: &Path,
) -> Result<String, String> {
    let cv_root = find_cv_root()?;
    if !cv_root.join("templates").join(template).join("main.typ").is_file() {
        return Err(format!("unknown template {template}"));
    }
    let raw = std::fs::read(data).map_err(|e| format!("{}: {e}", data.display()))?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| format!("{}: {e}", data.display()))?;
    crate::cv_release::refuse_phone(&v)?;
    let staged = stage_root(&cv_root, data)?;
    let root = staged.dir.path();
    let data_in = root.join(&staged.data_rel);
    let typ = root.join("templates").join(template).join("main.typ");
    let verify_py = cv_root.join("verify/verify.py");
    run(Command::new("python3")
        .arg(&verify_py)
        .arg("--cv-root")
        .arg(root)
        .arg("--data")
        .arg(&data_in)
        .arg("--validate-schema-only"))?;

    let parent = output.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".kanithanj-cv-{}.pdf", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let mut typst = Command::new("typst");
    typst
        .arg("compile")
        .arg(&typ)
        .arg(&tmp)
        .arg("--root")
        .arg(root)
        .arg("--input")
        .arg(format!("data={}", staged.data_rel))
        .arg("--input")
        .arg(format!("w={w}"))
        .arg("--diagnostic-format")
        .arg("short")
        .args(typst_font_args(root));
    if let Some(e) = epoch {
        typst.env("SOURCE_DATE_EPOCH", e.to_string());
    }
    if template == "compact-modern" {
        typst.arg("--input").arg("tokens=compact-modern/tokens.typ");
    }
    if let Err(e) = run_typst(&mut typst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("typst compile failed: {e}"));
    }

    let report = parent.join("verify.json");
    if let Err(e) = verify_at(&cv_root, root, &tmp, template, &report, w, claims_from) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, output).map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(format!("wrote {}\nverify: {}\n", output.display(), report.display()))
}

/// `cv build --fit`: like `cmd_build`, but when page count is the only failing check, drop the
/// lowest-scored bullet and rebuild (at most `cv_fit::MAX_PASSES` times). The input file is never
/// changed; each pass's data goes to a temp dir outside the repo.
pub fn cmd_build_fit(data: &Path, template: &str, output: &Path, w: &str, focus: &[String]) -> Result<String, String> {
    let raw = std::fs::read(data).map_err(|e| format!("{}: {e}", data.display()))?;
    let mut v: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| format!("{}: {e}", data.display()))?;
    let tmp = tempfile::Builder::new().prefix("kanithanj-fit-").tempdir().map_err(|e| e.to_string())?;
    let pass = tmp.path().join("cv.json");
    let report = output.parent().unwrap_or(Path::new(".")).join("verify.json");
    let focus: Vec<&str> = focus.iter().map(String::as_str).collect();
    let mut last = String::new();
    let dropped = crate::cv_fit::fit_loop(&mut v, &focus, crate::cv_fit::MAX_PASSES, |d| {
        std::fs::write(&pass, serde_json::to_vec(d).map_err(|e| (e.to_string(), None))?)
            .map_err(|e| (format!("{}: {e}", pass.display()), None))?;
        let _ = std::fs::remove_file(&report);
        match build_and_verify(&pass, template, output, w, None, data) {
            Ok(out) => {
                last = out;
                Ok(())
            }
            Err(e) => {
                let r = std::fs::read(&report).ok().and_then(|b| serde_json::from_slice(&b).ok());
                Err((e, r))
            }
        }
    })?;
    if dropped.is_empty() {
        return Ok(last);
    }
    Ok(format!("{last}fit: dropped {} bullet(s): {}\n", dropped.len(), dropped.join(", ")))
}

pub fn cmd_verify(pdf: &Path, data: &Path, template: &str, report: &Path, w: &str) -> Result<(), String> {
    let cv_root = find_cv_root()?;
    let staged = stage_root(&cv_root, data)?;
    let root = staged.dir.path();
    verify_at(&cv_root, root, pdf, template, report, w, data)
}

/// `root` is the staged typst root (templates, fonts, schema, data); verify.py itself runs from the repo.
fn verify_at(
    cv_root: &Path,
    root: &Path,
    pdf: &Path,
    template: &str,
    report: &Path,
    w: &str,
    original_data: &Path,
) -> Result<(), String> {
    let data = root.join("input.json");
    let typ = root.join("templates").join(template).join("main.typ");
    let verify_py = cv_root.join("verify/verify.py");
    let mut cmd = Command::new("python3");
    cmd.arg(&verify_py)
        .arg("--cv-root")
        .arg(root)
        .arg("--data")
        .arg(&data)
        .arg("--typ")
        .arg(&typ)
        .arg("--pdf")
        .arg(pdf)
        .arg("--report")
        .arg(report)
        .arg("--w")
        .arg(w);
    if let Some(claims) = resolve_claims(cv_root, original_data) {
        cmd.arg("--claims").arg(claims);
    }
    run(&mut cmd).map_err(|e| format!("cv verify failed: {e}"))
}

/// Every file under `cv/templates`, sorted by relative path (feeds the release digest).
pub fn template_files(cv_root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    fn walk(base: &Path, dir: &Path, acc: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
        for e in dir_entries(std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?, dir)? {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, acc)?;
            } else {
                let rel = p.strip_prefix(base).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                acc.push((rel, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
            }
        }
        Ok(())
    }
    let base = cv_root.join("templates");
    let mut acc = Vec::new();
    walk(&base, &base, &mut acc)?;
    acc.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(acc)
}

/// `kanithanj cv release`: build + verify into `<out>/v<N>/` (see cv_release). Data may live anywhere;
/// it is staged under `cv/.build/` (git-ignored) because typst only reads inside its root.
pub fn cmd_release(data: &Path, out: &Path, template: &str, w: &str) -> Result<String, String> {
    let cv_root = find_cv_root()?;
    let epoch = match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(s) => s.trim().parse::<u64>().map_err(|_| "SOURCE_DATE_EPOCH must be an integer".to_string())?,
        Err(_) => 0,
    };
    let files = template_files(&cv_root)?;
    let build = |staged: &Path, pdf: &Path| -> Result<(), String> {
        // `staged` is a private copy (no sibling claims). Resolve G10 against the caller's file.
        build_and_verify(staged, template, pdf, w, Some(epoch), data).map(|_| ())
    };
    let o = crate::cv_release::release(data, out, template, w, &files, epoch, build)?;
    let state = if o.reused { "unchanged" } else { "built" };
    Ok(format!("{state} v{} {}\n", o.version, o.dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_entries_surfaces_entry_errors() {
        let dir = Path::new("tpl");
        let ok: Vec<std::io::Result<u8>> = vec![Ok(1), Ok(2)];
        assert_eq!(dir_entries(ok, dir).unwrap(), vec![1, 2]); // control: non-empty passes through
        let bad: Vec<std::io::Result<u8>> = vec![Ok(1), Err(std::io::Error::other("unreadable")), Ok(3)];
        let e = dir_entries(bad, dir).unwrap_err();
        assert!(e.contains("tpl") && e.contains("unreadable"), "{e}");
    }

    fn repo_cv() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cv")
    }

    fn tree(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        v.sort();
        v
    }

    #[test]
    fn staged_root_lives_outside_repo_and_is_removed_even_on_panic() {
        let cv = repo_cv().canonicalize().unwrap();
        let before = tree(&cv);
        let src = tempfile::tempdir().unwrap();
        let data = src.path().join("cv.json");
        std::fs::write(&data, br#"{"schema":1,"person":{"phone":"+1 555 0123"}}"#).unwrap();
        let mut seen = PathBuf::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let s = stage_root(&cv, &data).unwrap();
            seen = s.dir.path().to_path_buf();
            assert!(!seen.starts_with(&cv), "staged inside repo: {}", seen.display());
            assert!(seen.join(&s.data_rel).is_file());
            assert!(seen.join("templates/ledger/main.typ").is_file());
            assert!(seen.join("fonts/IBMPlexSans-Regular.ttf").is_file());
            assert!(seen.join("schema/cv.schema.json").is_file());
            panic!("simulated crash mid-build");
        }));
        assert!(r.is_err());
        assert!(!seen.as_os_str().is_empty() && !seen.exists(), "staged root left behind");
        assert_eq!(before, tree(&cv), "repo cv/ tree changed");
        assert!(!cv.join(".build").exists());
    }

    #[test]
    fn font_args_pin_vendored_fonts_only() {
        let root = Path::new("/r/cv");
        let a: Vec<String> = typst_font_args(root).iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert!(a.iter().any(|x| x == "--ignore-system-fonts"), "{a:?}");
        let i = a.iter().position(|x| x == "--font-path").expect("--font-path");
        assert_eq!(a[i + 1], "/r/cv/fonts");
    }

    #[test]
    fn unknown_font_warning_is_an_error() {
        let e = font_warning_error("warning: unknown font family: ibm plex sans\n  ┌─ x.typ").unwrap_err();
        assert!(e.contains("unknown font family"), "{e}");
        assert!(font_warning_error("").is_ok());
        assert!(font_warning_error("warning: something else").is_ok());
    }

    #[test]
    fn vendored_plex_fonts_and_ofl_present() {
        let f = repo_cv().join("fonts");
        for n in [
            "IBMPlexSans-Regular.ttf",
            "IBMPlexSans-Medium.ttf",
            "IBMPlexSans-SemiBold.ttf",
            "IBMPlexSans-Bold.ttf",
            "OFL.txt",
            "SOURCE.md",
        ] {
            assert!(f.join(n).is_file(), "missing cv/fonts/{n}");
        }
    }

    #[test]
    fn resolve_claims_uses_sibling_of_the_data_file() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("cv.json");
        std::fs::write(&data, "{}").unwrap();
        std::fs::write(tmp.path().join("CLAIMS.md"), "claimed").unwrap();
        let got = resolve_claims(&repo_cv(), &data).unwrap();
        assert_eq!(got, tmp.path().join("CLAIMS.md"));
    }

    #[test]
    fn resolve_claims_does_not_use_bundled_claims_outside_the_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("cv.json");
        std::fs::write(&data, "{}").unwrap();
        assert!(resolve_claims(&repo_cv(), &data).is_none());
    }
}
