//! Local speech-to-text (session 7). Runs whisper.cpp on this device: `KANITHANJ_WHISPER_BIN` (whisper-cli) and
//! `KANITHANJ_WHISPER_MODEL` (a ggml model file, e.g. ggml-base.en.bin). English first. Only local files are read;
//! nothing is uploaded and no network is used. The transcript is biased towards the command vocabulary.
use std::path::Path;
use std::process::Command;

pub fn configured() -> bool {
    std::env::var("KANITHANJ_WHISPER_BIN").is_ok() && std::env::var("KANITHANJ_WHISPER_MODEL").is_ok()
}

/// Transcribe a local 16 kHz mono WAV file.
pub fn transcribe(wav: &Path, lang: &str) -> Result<String, String> {
    let s = wav.to_string_lossy();
    if s.contains("://") {
        return Err("audio must be a local file".into());
    }
    if !wav.is_file() {
        return Err(format!("{s}: not a file"));
    }
    let bin = std::env::var("KANITHANJ_WHISPER_BIN")
        .map_err(|_| "local speech-to-text not configured (KANITHANJ_WHISPER_BIN)".to_string())?;
    let model = std::env::var("KANITHANJ_WHISPER_MODEL")
        .map_err(|_| "local speech-to-text not configured (KANITHANJ_WHISPER_MODEL)".to_string())?;
    let out = Command::new(bin)
        .args(["-m", &model, "-f", &s, "-l", lang, "-nt", "-np", "-t", "4", "--prompt", crate::voice::VOCAB])
        .output()
        .map_err(|e| format!("whisper: {e}"))?;
    if !out.status.success() {
        return Err(format!("whisper failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join(" "))
}
