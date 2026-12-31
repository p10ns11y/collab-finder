//! Timestamp parsing shared by lanes. Naive timestamps are UTC.
use chrono::{DateTime, NaiveDateTime, Utc};

pub fn parse_ts(s: &str) -> Result<DateTime<Utc>, String> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(t.with_timezone(&Utc));
    }
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
        .map(|n| n.and_utc())
        .map_err(|_| format!("bad timestamp {s:?}"))
}
