//! kill -9 at arbitrary points while transitions are being written, then restart and check that
//! the snapshot equals the replayed log and the sequence has no gaps. KILLS=1000 for the full run.
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn kill_dash_nine_never_loses_or_tears_a_transition() {
    let bin = env!("CARGO_BIN_EXE_kanithanj-state");
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("kanithanj.db");
    let db = db.to_str().unwrap();
    let kills: u64 = std::env::var("KILLS").ok().and_then(|x| x.parse().ok()).unwrap_or(40);
    let mut last_seq = 0;
    for k in 0..kills {
        let mut child = Command::new(bin)
            .args([db, "drive", "100000"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // vary the kill point: 5..=44 ms after start
        std::thread::sleep(Duration::from_millis(5 + (k * 7919) % 40));
        child.kill().unwrap(); // SIGKILL on unix
        child.wait().unwrap();
        let out = Command::new(bin).args([db, "check"]).output().unwrap();
        assert!(out.status.success(), "after kill {k}: {}", String::from_utf8_lossy(&out.stderr));
        let txt = String::from_utf8_lossy(&out.stdout).to_string();
        if let Some(seq) = txt.split("seq=").nth(1).and_then(|x| x.trim().parse::<i64>().ok()) {
            assert!(seq >= last_seq, "seq went backwards after kill {k}");
            last_seq = seq;
        }
    }
    assert!(last_seq > 0, "the driver never committed a transition");
}
