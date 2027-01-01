//! Versioned CV release: `<out>/v<N>/{cv.pdf, public.json, manifest.json}`.
//! Input is parsed once at the boundary; projection, digest and version picking are pure.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const RELEASE_FORMAT: u64 = 1;
const FILES: [&str; 2] = ["cv.pdf", "public.json"];

/// Parse CV bytes once; reject anything that is not a schema-1 object with a `person` object.
pub fn parse_cv(bytes: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("cv data is not JSON: {e}"))?;
    if v.get("schema").and_then(Value::as_u64) != Some(1) {
        return Err("cv data: schema must be 1".into());
    }
    if !v.get("person").is_some_and(Value::is_object) {
        return Err("cv data: person object required".into());
    }
    Ok(v)
}

/// Site-safe projection: only allowlisted fields, with denied keys (phone, home
/// paths, and the rest of the denylist) removed at any depth.
pub fn public_projection(cv: &Value) -> Result<Value, String> {
    crate::cv_project::project_public(cv, &crate::cv_project::PublicAllowlist::default_list())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Digest of everything that determines the outputs (data, template sources, options).
pub fn input_digest(data: &[u8], template_files: &[(String, Vec<u8>)], template: &str, w: &str, epoch: u64) -> String {
    let mut h = Sha256::new();
    let mut part = |b: &[u8]| {
        h.update((b.len() as u64).to_le_bytes());
        h.update(b);
    };
    part(&RELEASE_FORMAT.to_le_bytes());
    part(data);
    part(template.as_bytes());
    part(w.as_bytes());
    part(&epoch.to_le_bytes());
    for (name, bytes) in template_files {
        part(name.as_bytes());
        part(bytes);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub dir: PathBuf,
    pub version: u64,
    pub reused: bool,
}

fn io<T>(r: std::io::Result<T>, what: &Path) -> Result<T, String> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

fn versions(out: &Path) -> Result<Vec<u64>, String> {
    let mut v: Vec<u64> = io(std::fs::read_dir(out), out)?
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_prefix('v')?.parse().ok())
        .collect();
    v.sort_unstable();
    Ok(v)
}

/// A version dir is reusable only if its manifest names this digest and every file still matches its sha.
fn intact(dir: &Path, digest: &str) -> bool {
    let Ok(bytes) = std::fs::read(dir.join("manifest.json")) else { return false };
    let Ok(m) = serde_json::from_slice::<Value>(&bytes) else { return false };
    m["input_sha256"] == digest
        && FILES.iter().all(|f| std::fs::read(dir.join(f)).is_ok_and(|b| m["files"][*f] == sha256_hex(&b)))
}

fn write_latest(out: &Path, version: u64) -> Result<(), String> {
    let tmp = out.join(".LATEST.tmp");
    io(std::fs::write(&tmp, format!("v{version}\n")), &tmp)?;
    io(std::fs::rename(&tmp, out.join("LATEST")), out)
}

/// No CV carries a phone number: a `phone` key (any case, any depth, any value, empty too) is refused.
pub fn refuse_phone(v: &Value) -> Result<(), String> {
    fn find(v: &Value, path: &str) -> Option<String> {
        match v {
            Value::Object(m) => m.iter().find_map(|(k, x)| {
                let here = format!("{path}.{k}");
                if k.eq_ignore_ascii_case("phone") {
                    Some(here)
                } else {
                    find(x, &here)
                }
            }),
            Value::Array(a) => a.iter().enumerate().find_map(|(i, x)| find(x, &format!("{path}[{i}]"))),
            _ => None,
        }
    }
    match find(v, "$") {
        Some(at) => Err(format!("CV data has a phone field at {at}: remove it (no CV carries a phone number)")),
        None => Ok(()),
    }
}

/// Build closure: (staged data path, pdf output path) -> Ok when the PDF passed verify.
pub fn release<B>(
    data: &Path,
    out: &Path,
    template: &str,
    w: &str,
    template_files: &[(String, Vec<u8>)],
    epoch: u64,
    build: B,
) -> Result<Outcome, String>
where
    B: Fn(&Path, &Path) -> Result<(), String>,
{
    let bytes = io(std::fs::read(data), data)?;
    let cv = parse_cv(&bytes)?;
    refuse_phone(&cv)?;
    let digest = input_digest(&bytes, template_files, template, w, epoch);
    io(std::fs::create_dir_all(out), out)?;
    // crash leftovers are only ever ours: `.staging-*` dirs and the `.LATEST.tmp` pointer
    for e in crate::cv::dir_entries(io(std::fs::read_dir(out), out)?, out)? {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(".staging-") || name == ".LATEST.tmp" {
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
    let existing = versions(out)?;
    if let Some(&n) = existing.iter().rev().find(|n| intact(&out.join(format!("v{n}")), &digest)) {
        write_latest(out, n)?;
        return Ok(Outcome { dir: out.join(format!("v{n}")), version: n, reused: true });
    }
    let n = existing.last().map_or(1, |l| l + 1);
    let staging = out.join(format!(".staging-v{n}"));
    io(std::fs::create_dir_all(&staging), &staging)?;
    let result = (|| {
        let staged_data = staging.join(".input.json");
        io(std::fs::write(&staged_data, &bytes), &staged_data)?;
        build(&staged_data, &staging.join("cv.pdf"))?;
        // The staged input is the full private CV: if it cannot be removed, abort before the rename.
        io(std::fs::remove_file(&staged_data), &staged_data)?;
        let public = crate::cv_project::encode_public(&public_projection(&cv)?)?;
        io(std::fs::write(staging.join("public.json"), &public), &staging)?;
        let mut files = serde_json::Map::new();
        for f in FILES {
            files.insert(f.into(), json!(sha256_hex(&io(std::fs::read(staging.join(f)), &staging)?)));
        }
        let manifest = json!({
            "release_format": RELEASE_FORMAT, "schema_version": cv["schema"], "version": n,
            "template": template, "w": w, "source_date_epoch": epoch, "input_sha256": digest, "files": files,
        });
        let mut m = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        m.push(b'\n');
        io(std::fs::write(staging.join("manifest.json"), m), &staging)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let dir = out.join(format!("v{n}"));
    io(std::fs::rename(&staging, &dir), &dir)?;
    write_latest(out, n)?;
    Ok(Outcome { dir, version: n, reused: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    const PHONE: &str = "+1 555 0199";

    fn fixture() -> Value {
        json!({"schema": 1, "person": {"name": "Alex Example", "email": "alex@example.com",
               "links": [{"label": "site", "url": "https://example.com", "kind": "site"}]},
               "experience": [{"id": "exp.a", "title": "Engineer", "org": "Example Co", "contact": {}}]})
    }

    /// Fictional record that still carries phone fields (top level and nested).
    fn with_phone() -> Value {
        let mut v = fixture();
        v["person"]["phone"] = json!(PHONE);
        v["experience"][0]["contact"]["phone"] = json!(PHONE);
        v
    }

    #[test]
    fn no_cv_may_carry_a_phone_field_even_an_empty_one() {
        assert!(refuse_phone(&with_phone()).unwrap_err().contains("phone"));
        for empty in [json!(""), json!(null)] {
            let mut v = fixture();
            v["person"]["phone"] = empty;
            assert!(refuse_phone(&v).is_err(), "an empty phone field is still a phone field");
        }
        let mut nested = fixture();
        nested["experience"][0]["contact"]["Phone"] = json!(PHONE);
        assert!(refuse_phone(&nested).is_err(), "any depth, any case");
        refuse_phone(&fixture()).unwrap(); // the same record without the field passes
    }

    #[test]
    fn release_refuses_a_record_with_a_phone_field_before_building() {
        let tmp = tempfile::tempdir().unwrap();
        let data = write_data(tmp.path(), &with_phone());
        let out = tmp.path().join("out");
        let calls = Cell::new(0);
        let e = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap_err();
        assert!(e.contains("phone") && !e.contains(PHONE), "{e}");
        assert_eq!(calls.get(), 0, "nothing built");
        assert!(!out.exists(), "no output dir");
    }

    fn tfiles() -> Vec<(String, Vec<u8>)> {
        vec![("ledger/main.typ".into(), b"// t".to_vec())]
    }

    fn write_data(dir: &Path, v: &Value) -> PathBuf {
        let p = dir.join("cv.json");
        std::fs::write(&p, serde_json::to_vec_pretty(v).unwrap()).unwrap();
        p
    }

    // Fake build: writes a PDF whose bytes depend only on the staged data (like typst with a pinned epoch).
    fn fake_build(calls: &Cell<u32>) -> impl Fn(&Path, &Path) -> Result<(), String> + '_ {
        move |data: &Path, pdf: &Path| {
            calls.set(calls.get() + 1);
            let d = std::fs::read(data).map_err(|e| e.to_string())?;
            std::fs::write(pdf, [b"%PDF-fake\n".as_slice(), &d].concat()).map_err(|e| e.to_string())
        }
    }

    #[test]
    fn failed_delete_of_staged_input_aborts_release() {
        let d = tempfile::tempdir().unwrap();
        let data = write_data(d.path(), &fixture());
        let out = d.path().join("out");
        // Control (guards against passing on an empty/no-op run): a normal release succeeds.
        let calls = Cell::new(0);
        let ok_out = d.path().join("ok");
        let o = release(&data, &ok_out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert!(o.dir.join("cv.pdf").exists() && !o.dir.join(".input.json").exists());
        // Build succeeds, then .input.json is swapped for a non-empty dir so remove_file
        // fails (EISDIR) even as root, while every later write in staging still works.
        let swap = |data: &Path, pdf: &Path| {
            std::fs::write(pdf, b"%PDF-fake\n").map_err(|e| e.to_string())?;
            std::fs::remove_file(data).map_err(|e| e.to_string())?;
            std::fs::create_dir(data).map_err(|e| e.to_string())?;
            std::fs::write(data.join("keep"), b"x").map_err(|e| e.to_string())
        };
        let r = release(&data, &out, "ledger", "SI", &tfiles(), 0, swap);
        assert!(r.is_err(), "release must abort when the staged input cannot be deleted");
        assert!(!out.join("v1").exists(), "staging must never be renamed to v1");
        assert!(!out.join("LATEST").exists());
    }

    #[test]
    fn parse_rejects_non_cv_and_accepts_fixture() {
        assert!(parse_cv(b"not json").is_err());
        assert!(parse_cv(br#"{"schema": 2, "person": {}}"#).is_err());
        assert!(parse_cv(br#"{"schema": 1}"#).is_err());
        let v = parse_cv(serde_json::to_vec(&fixture()).unwrap().as_slice()).unwrap();
        assert_eq!(v["person"]["name"], "Alex Example");
    }

    #[test]
    fn projection_strips_every_phone_and_keeps_the_rest() {
        let p = public_projection(&with_phone()).unwrap();
        let s = serde_json::to_string(&p).unwrap();
        assert!(!s.contains("phone"), "{s}");
        assert!(!s.contains("555"), "{s}");
        assert!(p["person"].get("email").is_none());
        assert_eq!(p["experience"][0]["org"], "Example Co");
        assert_eq!(p["person"]["links"][0]["url"], "https://example.com");
        assert!(p.get("source").is_none());
        assert!(p["person"].get("private_notes").is_none());
    }

    #[test]
    fn projection_drops_fields_off_the_allowlist() {
        let mut v = fixture();
        v["source"] = json!("/tmp/fixture-cv/private.json");
        v["person"]["private_notes"] = json!("do not publish");
        v["secret_flag"] = json!(true);
        let p = public_projection(&v).unwrap();
        let s = serde_json::to_string(&p).unwrap();
        assert_eq!(p["person"]["name"], "Alex Example");
        assert!(p.get("source").is_none());
        assert!(p.get("secret_flag").is_none());
        assert!(p["person"].get("private_notes").is_none());
        assert!(!s.contains("do not publish"));
        assert!(!s.contains("secret_flag"));
    }

    #[test]
    fn digest_is_stable_and_sensitive() {
        let a = input_digest(b"x", &tfiles(), "ledger", "SI", 0);
        assert_eq!(a.len(), 64);
        assert_eq!(a, input_digest(b"x", &tfiles(), "ledger", "SI", 0));
        assert_ne!(a, input_digest(b"y", &tfiles(), "ledger", "SI", 0));
        assert_ne!(a, input_digest(b"x", &tfiles(), "ledger", "AI", 0));
        assert_ne!(a, input_digest(b"x", &[], "ledger", "SI", 0));
        assert_ne!(a, input_digest(b"x", &tfiles(), "ledger", "SI", 1));
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn release_writes_v1_with_manifest_and_redacted_public_json() {
        let tmp = tempfile::tempdir().unwrap();
        let data = write_data(tmp.path(), &fixture());
        let out = tmp.path().join("out");
        let calls = Cell::new(0);
        let o = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert_eq!(o, Outcome { dir: out.join("v1"), version: 1, reused: false });
        let m: Value = serde_json::from_slice(&std::fs::read(o.dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(m["schema_version"], 1);
        assert_eq!(m["release_format"], RELEASE_FORMAT);
        assert_eq!(m["version"], 1);
        assert_eq!(m["template"], "ledger");
        for f in ["cv.pdf", "public.json"] {
            let bytes = std::fs::read(o.dir.join(f)).unwrap();
            assert_eq!(m["files"][f], sha256_hex(&bytes), "{f}");
        }
        let names: Vec<_> =
            std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with('.')).count(), 0, "staging left behind: {names:?}");
        for f in ["public.json", "manifest.json"] {
            let s = std::fs::read_to_string(o.dir.join(f)).unwrap();
            assert!(!s.contains(PHONE) && !s.contains("phone"), "{f} leaks phone");
        }
        assert_eq!(std::fs::read_to_string(out.join("LATEST")).unwrap().trim(), "v1");
    }

    #[test]
    fn rerun_same_input_reuses_and_is_byte_identical() {
        let tmp = tempfile::tempdir().unwrap();
        let data = write_data(tmp.path(), &fixture());
        let out = tmp.path().join("out");
        let calls = Cell::new(0);
        let a = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        let snap = |d: &Path| ["cv.pdf", "public.json", "manifest.json"].map(|f| std::fs::read(d.join(f)).unwrap());
        let before = snap(&a.dir);
        let b = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert_eq!(b, Outcome { dir: out.join("v1"), version: 1, reused: true });
        assert_eq!(calls.get(), 1, "second run must not rebuild");
        assert_eq!(before, snap(&b.dir));
        assert!(!out.join("v2").exists());
    }

    #[test]
    fn changed_input_bumps_version() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let calls = Cell::new(0);
        let data = write_data(tmp.path(), &fixture());
        release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        let mut f = fixture();
        f["person"]["name"] = json!("Sam Sample");
        let data = write_data(tmp.path(), &f);
        let o = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert_eq!((o.version, o.reused), (2, false));
        assert_eq!(std::fs::read_to_string(out.join("LATEST")).unwrap().trim(), "v2");
    }

    #[test]
    fn unrelated_dotfiles_in_out_survive() {
        let tmp = tempfile::tempdir().unwrap();
        let data = write_data(tmp.path(), &fixture());
        let out = tmp.path().join("out");
        std::fs::create_dir_all(out.join(".git")).unwrap();
        std::fs::write(out.join(".keep"), b"x").unwrap();
        std::fs::write(out.join(".LATEST.tmp"), b"v9").unwrap();
        let calls = Cell::new(0);
        release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert!(out.join(".git").is_dir() && out.join(".keep").is_file(), "unrelated dot-entries deleted");
        assert!(!out.join(".LATEST.tmp").exists());
    }

    #[test]
    fn crash_rerun_cleans_staging_and_failed_build_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let data = write_data(tmp.path(), &fixture());
        let out = tmp.path().join("out");
        // simulated crash mid-release: half-written staging dir
        std::fs::create_dir_all(out.join(".staging-v1")).unwrap();
        std::fs::write(out.join(".staging-v1/cv.pdf"), b"partial").unwrap();
        let fail = |_: &Path, _: &Path| -> Result<(), String> { Err("verify failed: G5".into()) };
        assert!(release(&data, &out, "ledger", "SI", &tfiles(), 0, fail).is_err());
        assert!(!out.join("v1").exists());
        let calls = Cell::new(0);
        let o = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert_eq!((o.version, o.reused), (1, false));
        let left: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n.to_string_lossy().starts_with('.'))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // a v-dir whose files no longer match its manifest is not reused
        std::fs::write(o.dir.join("cv.pdf"), b"tampered").unwrap();
        let o2 = release(&data, &out, "ledger", "SI", &tfiles(), 0, fake_build(&calls)).unwrap();
        assert_eq!((o2.version, o2.reused), (2, false));
    }
}
