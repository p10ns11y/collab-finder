//! Generates event paths for every bundled chart (shortest path to each reachable state, then each
//! event from there) under two guard tables, and records the configuration after each event.
//! The XState side (surfaces/lab/test/charts-parity.test.ts) replays the same file.
use kanithanj_app::{bundled, chart::Snapshot, CHARTS};
use serde_json::json;
use std::collections::{BTreeMap, VecDeque};

fn key(s: &Snapshot) -> String {
    format!("{:?}{:?}", s.value, s.history)
}

fn paths(id: &str, table: &str) -> Vec<String> {
    let c = bundled(id).unwrap();
    let g = |n: &str| match table {
        "all" => true,
        "none" => false,
        _ => n.len().is_multiple_of(2),
    };
    let events = c.events();
    let start = c.initial(json!({}));
    let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
    seen.insert(key(&start), vec![]);
    let mut q = VecDeque::from([(start, vec![])]);
    let mut out = vec![];
    while let Some((s, path)) = q.pop_front() {
        for ev in &events {
            let Some(st) = c.send(&s, ev, &mut |n| g(n)).unwrap() else { continue };
            let mut p: Vec<String> = path.clone();
            p.push(ev.clone());
            let k = key(&st.after);
            if !seen.contains_key(&k) && seen.len() < 60 {
                seen.insert(k, p.clone());
                q.push_back((st.after.clone(), p.clone()));
            }
            out.push(p);
        }
    }
    out.sort();
    out.dedup();
    let guards: BTreeMap<String, bool> = c
        .guard_names()
        .into_iter()
        .map(|n| {
            let v = g(&n);
            (n, v)
        })
        .collect();
    out.into_iter()
        .map(|p| {
            let mut s = c.initial(json!({}));
            let mut configs = vec![];
            for ev in &p {
                if let Some(st) = c.send(&s, ev, &mut |n| g(n)).unwrap() {
                    s = st.after;
                }
                configs.push(s.value.clone());
            }
            json!({"chart": id, "guards": guards, "events": p, "configs": configs}).to_string()
        })
        .collect()
}

#[test]
fn parity_paths_are_current() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../contract/statecharts/paths");
    for (id, _) in CHARTS {
        let mut lines = vec![];
        for t in ["all", "none", "mixed"] {
            lines.extend(paths(id, t));
        }
        let body = lines.join("\n") + "\n";
        let file = format!("{dir}/{id}.jsonl");
        if std::env::var("UPDATE_PATHS").is_ok() {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(&file, &body).unwrap();
        }
        let have = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(have == body, "{file} is stale: run UPDATE_PATHS=1 cargo test -p kanithanj-app --test parity");
    }
}
