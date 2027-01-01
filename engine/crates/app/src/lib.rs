//! kanithanj-app: statechart interpreter and local SQLite persistence (sessions 1-2).
//! The charts are JSON in contract/statecharts; this crate runs them and saves every transition.
//! Nothing here submits anything.
pub mod acp;
pub mod api;
pub mod ccm;
pub mod chart;
pub mod consent;
pub mod csv;
pub mod matching;
pub mod mcp;
pub mod packs;
pub mod posting;
pub mod postings;
pub mod profile;
pub mod search;
pub mod store;
pub mod stt;
pub mod today;
pub mod voice;

pub const CHARTS: [(&str, &str); 4] = [
    ("app", include_str!("../../../contract/statecharts/app.json")),
    ("queue", include_str!("../../../contract/statecharts/profile-queue.json")),
    ("claim", include_str!("../../../contract/statecharts/claim.json")),
    ("first_run", include_str!("../../../contract/statecharts/first-run.json")),
];

/// Load a bundled chart by id.
pub fn bundled(id: &str) -> Result<chart::Chart, String> {
    let (_, src) = CHARTS.iter().find(|(k, _)| *k == id).ok_or_else(|| format!("unknown chart {id}"))?;
    chart::Chart::from_json(&serde_json::from_str(src).map_err(|e| e.to_string())?)
}
