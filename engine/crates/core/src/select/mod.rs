//! Selection pipeline: ingest (sources -> postings), then score (checks, weighted factors, criteria %, trace).
pub mod finder;
pub mod general;
pub mod ingest;
pub mod metrics;
pub mod ranking_quality;
pub mod score;
pub mod text_fit;
