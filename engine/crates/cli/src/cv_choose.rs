//! The chosen CV: one PDF pinned in the home by `kanithanj cv choose`, copied into each pack by `prepare`.
//! Lives beside the `cv release` flow and does not change it.
use crate::cv_release::sha256_hex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Chosen {
    pub sha256: String,
    pub pages: Option<usize>,
    pub chosen_at: String,
    pub source_name: String,
    pub pdf: PathBuf,
}

/// What the home holds. `Changed` means the pinned file no longer has the recorded hash.
pub enum ChosenCv {
    None,
    Ok(Chosen),
    Changed,
}

fn dir(home: &Path) -> PathBuf {
    home.join("cv/chosen")
}

/// Page objects in the PDF (`/Type /Page`, not `/Pages`). `None` when none are visible.
pub fn pdf_pages(b: &[u8]) -> Option<usize> {
    let mut n = 0;
    let mut i = 0;
    while let Some(off) = b[i..].windows(5).position(|w| w == b"/Type") {
        let mut j = i + off + 5;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b[j..].starts_with(b"/Page") && !b[j + 5..].starts_with(b"s") {
            n += 1;
        }
        i = j;
    }
    (n > 0).then_some(n)
}

/// Copy `src` into the home and record sha256, page count and the date (`YYYY-MM-DD` from `now`).
pub fn choose(home: &Path, src: &Path, now: &str) -> Result<String, String> {
    let b = std::fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if !b.starts_with(b"%PDF-") {
        return Err(format!("{}: not a PDF", src.display()));
    }
    let d = dir(home);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join("cv.pdf"), &b).map_err(|e| e.to_string())?;
    let sha = sha256_hex(&b);
    let pages = pdf_pages(&b);
    let name = src.file_name().and_then(|n| n.to_str()).unwrap_or("cv.pdf");
    let date = now.get(..10).unwrap_or(now);
    let m = json!({"sha256": sha, "pages": pages, "chosen_at": date, "source_name": name});
    std::fs::write(d.join("chosen.json"), serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let p = pages.map_or("Unknown pages".into(), |n| format!("{n} pages"));
    Ok(format!("chosen cv: {name}, {p}, sha256 {sha}\n"))
}

pub fn chosen(home: &Path) -> ChosenCv {
    let d = dir(home);
    let Ok(raw) = std::fs::read(d.join("chosen.json")) else { return ChosenCv::None };
    let Ok(m) = serde_json::from_slice::<Value>(&raw) else { return ChosenCv::Changed };
    let (Some(sha), Ok(b)) = (m["sha256"].as_str(), std::fs::read(d.join("cv.pdf"))) else {
        return ChosenCv::Changed;
    };
    if sha256_hex(&b) != sha {
        return ChosenCv::Changed;
    }
    ChosenCv::Ok(Chosen {
        sha256: sha.into(),
        pages: m["pages"].as_u64().map(|n| n as usize),
        chosen_at: m["chosen_at"].as_str().unwrap_or("Unknown").into(),
        source_name: m["source_name"].as_str().unwrap_or("Unknown").into(),
        pdf: d.join("cv.pdf"),
    })
}

pub fn chosen_section(c: &Chosen) -> String {
    let p = c.pages.map_or("Unknown pages".into(), |n| format!("{n} pages"));
    format!("## CV\n\n- Chosen: cv.pdf ({}, chosen {}, {p})\n- sha256: {}\n", c.source_name, c.chosen_at, c.sha256)
}

pub const CHANGED_SECTION: &str =
    "## CV\n\n- Unknown: chosen CV changed since `kanithanj cv choose`. Run it again with the PDF to use.\n";

#[cfg(test)]
mod tests {
    use super::pdf_pages;

    #[test]
    fn counts_page_objects_not_the_pages_tree() {
        assert_eq!(pdf_pages(b"/Type /Pages /Type /Page /Type/Page"), Some(2));
        assert_eq!(pdf_pages(b"%PDF-1.4 nothing"), None);
    }
}
