//! kanithanj CLI over the core. Deterministic lanes only in N1; never submits.
use chrono::{SecondsFormat, Utc};
use clap::{Parser, Subcommand};
use kanithanj_core::contract::{valid_run_id, validate_action, validate_event};
use kanithanj_core::dedupe::{judge, parse_confirmations, parse_ledger, same_pair, Block, Prior, Query};
use kanithanj_core::log::{append, event, read_run, EventBuilder};
use kanithanj_core::machine::{apply_event, replay, Run};
use kanithanj_core::rank::rank_shortlist;
use kanithanj_core::rules::{apply_hard_rules, Drop, DropReason, HistoryRow, Note, Profile};
use kanithanj_core::select::ingest::{ats_board_of, ingest, ingest_page};
use kanithanj_core::select::score::{eval_outcomes, migrate_outcome, ordering_violations, Config, Scorer};
use kanithanj_core::select::text_fit::components_markdown;
use kanithanj_core::session::Session;
use kanithanj_core::sweep::{dedupe_location, load_postings, sweep_config, Posting};
use kanithanj_core::time::parse_ts;
use kanithanj_core::why::why_reasons;
use kanithanj_s1::provider::{get, FieldType};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub mod answers;
pub mod check;
pub mod firecrawl;

pub mod a2a;
pub mod acp;
pub mod agui;
pub mod cv;
pub mod cv_choose;
pub mod cv_fit;
pub mod cv_project;
pub mod cv_release;
pub mod cv_stale;
pub mod mcp;
pub mod pack_sections;
pub mod prepare_fit;

#[derive(Parser)]
#[command(
    name = "kanithanj",
    about = "Find, rank and prepare job applications on this machine. It never submits; you do."
)]
struct Cli {
    /// Tracker home (runs, packs). Default: $KANITHANJ_HOME, else ~/.local/share/kanithanj
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// ISO clock override (tests)
    #[arg(long, global = true)]
    now: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum CvCmd {
    /// Pin one PDF as the CV for packs: copies it to <home>/cv/chosen/ with its sha256, page count and date.
    Choose { pdf: PathBuf },
    Build {
        #[arg(long)]
        data: PathBuf,
        #[arg(long, default_value = "ledger")]
        template: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "SI")]
        w: String,
        /// When page count is the only failure, drop the lowest-scored bullet and rebuild (max 8 passes).
        #[arg(long)]
        fit: bool,
        /// Job focus tags for bullet scoring with --fit (comma separated).
        #[arg(long, value_delimiter = ',')]
        focus: Vec<String>,
    },
    Verify {
        pdf: PathBuf,
        #[arg(long)]
        data: PathBuf,
        #[arg(long, default_value = "ledger")]
        template: String,
        #[arg(long, default_value = "verify.json")]
        report: PathBuf,
        #[arg(long, default_value = "SI")]
        w: String,
    },
    /// Build + verify into a versioned dir `<out>/v<N>/` (cv.pdf, public.json without phone, manifest.json).
    /// Same inputs reuse the existing version; SOURCE_DATE_EPOCH (default 0) pins the PDF date.
    Release {
        #[arg(long)]
        data: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "ledger")]
        template: String,
        #[arg(long, default_value = "SI")]
        w: String,
    },
    /// A pack may hold a CV only when its sha256 is a released cv.pdf. Fails otherwise.
    PackCheck {
        #[arg(long)]
        pdf: PathBuf,
        /// Release dir holding v<N>/manifest.json
        #[arg(long)]
        out: PathBuf,
    },
    /// List every CV copy under the roots (path, mtime, sha256, source/release mapping,
    /// phone field, optional number check). --strict fails while any copy drifts.
    StaleReport {
        /// The canonical CV record (source of truth)
        #[arg(long)]
        source: PathBuf,
        /// Release dir holding v<N>/manifest.json
        #[arg(long)]
        out: PathBuf,
        #[arg(long = "root", required = true)]
        roots: Vec<PathBuf>,
        /// File holding the digits to look for (read, never printed)
        #[arg(long)]
        digits_file: Option<PathBuf>,
        #[arg(long)]
        strict: bool,
    },
    /// Write the public projection of a CV record (allowlisted fields only).
    Project {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Allowlist JSON (defaults to the bundled cv/public-allowlist.json).
        #[arg(long)]
        allowlist: Option<PathBuf>,
    },
    /// Exit 0 when a JSON file contains only allowlisted public fields.
    /// Requires KANITHANJ_CV_SOURCE (the private record is never written).
    /// Pass --no-known-values to skip that match (loud stderr warning).
    CheckPublic {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        allowlist: Option<PathBuf>,
        /// Skip known-contact matching. Prints a warning; use only when the private source is unavailable.
        #[arg(long)]
        no_known_values: bool,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Start a run: read the sources file and record the postings found.
    Sweep {
        #[arg(long)]
        run: String,
        #[arg(long)]
        sources: PathBuf,
    },
    /// Ingest a public job-board pull (pull.py shape), or scrape one career page with no ATS API.
    Ingest {
        #[arg(long)]
        run: String,
        #[arg(long, required_unless_present = "url")]
        pull: Option<PathBuf>,
        /// Source ranking CSV. Defaults to the bundled source_rank.csv.
        #[arg(long)]
        source_rank: Option<PathBuf>,
        /// Public career-page URL with no Ashby, Greenhouse, Lever or Workable board.
        #[arg(long, conflicts_with = "pull", requires = "evidence_dir")]
        url: Option<String>,
        /// Firm name when it cannot be taken from the URL host.
        #[arg(long)]
        firm: Option<String>,
        /// Directory for the raw markdown evidence file.
        #[arg(long)]
        evidence_dir: Option<PathBuf>,
        /// Saved page HTML. Embedded job data is read from it before any scrape.
        #[arg(long)]
        html: Option<PathBuf>,
    },
    /// Filter, score and explain the ingested postings. --private is a local path (work rights, history); config is public.
    Select {
        #[arg(long)]
        run: String,
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        private: PathBuf,
        #[arg(long, default_value_t = 5)]
        top: usize,
        /// General expert-layer facts per posting (local path). Without it the general layer is unknown.
        #[arg(long)]
        general: Option<PathBuf>,
    },
    /// Score postings from a JSON file (no run store): preference, general and combined per posting. Prints JSON.
    Score {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        private: PathBuf,
        #[arg(long)]
        postings: PathBuf,
        #[arg(long)]
        general: Option<PathBuf>,
    },
    /// Score past applications as the pipeline would have and compare with their outcomes. Prints JSON.
    SelectEval {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        private: PathBuf,
        #[arg(long)]
        outcomes: PathBuf,
    },
    /// Measured metrics (calibration, attention, funnel, origin split, label coverage), each with n; n < 10 is flagged.
    Metrics {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        private: PathBuf,
        #[arg(long)]
        outcomes: PathBuf,
        /// A select traces.json for label coverage.
        #[arg(long)]
        traces: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Rank a fixture profile against bundled roles: score, why and main gaps. Offline, never submits. A live-board run is optional and must be labelled.
    Finder {
        /// Fixture directory with the profile, claims and roles (default: the frozen ranking-quality set).
        #[arg(long, default_value = "eval/ranking-quality")]
        fixtures: PathBuf,
        /// Print the shortlist as JSON instead of the text table.
        #[arg(long)]
        json: bool,
        /// Write the JSON shortlist to this path as well as stdout.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Label this run as a live-board score of a local postings file. Never fetches a board, never submits.
        #[arg(long)]
        live: bool,
        /// Local postings JSON (array of postings). Required with --live.
        #[arg(long)]
        postings: Option<PathBuf>,
    },
    /// Score the frozen fixture roles with text_fit and fail on any pairwise inversion. Reports accuracy with n. Synthetic fixtures only.
    RankingQuality {
        /// Fixture directory with labels.json, labels.sha256, the profile, and roles/.
        #[arg(long, default_value = "eval/ranking-quality")]
        fixtures: PathBuf,
        /// Print the report as JSON instead of the text table.
        #[arg(long)]
        json: bool,
    },
    /// MCP server over stdio (JSON-RPC lines). Read-only tools by default; add others with --allow a,b. Never submits.
    Mcp {
        #[arg(long)]
        allow: Vec<String>,
    },
    /// ACP agent over stdio for editors. Read-only commands by default; --allow approve,prepare (then the client is asked).
    Acp {
        #[arg(long)]
        allow: Vec<String>,
    },
    /// Rewrite an outcomes file to schema kanithanj.outcome/2 (every fact labeled, unknowns explicit). Local paths only.
    OutcomesMigrate {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long = "out")]
        output: PathBuf,
    },
    /// Rank the run's postings and show the top picks. Read-only.
    Today {
        #[arg(long)]
        run: String,
        /// Hard-rule profile. Default: <data-dir>/profile.json, else the built-in default (max_age_days 21, daily_cap 3).
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Real-data dir outside the repo (or $KANITHANJ_DATA_DIR): postings/profile/history/scores.json.
        #[arg(long)]
        data_dir: Option<PathBuf>,
        #[arg(long)]
        history: Option<PathBuf>,
        /// Postings file instead of the last sweep (e.g. a fixture).
        #[arg(long)]
        postings: Option<PathBuf>,
        /// Scores file {"scores": {id: {"score", "kind"}}}: rank survivors with the det ranker.
        #[arg(long)]
        scores: Option<PathBuf>,
        #[arg(long, default_value_t = 5)]
        top: usize,
        /// Application ledger JSONL. Default: $KANITHANJ_LEDGER.
        #[arg(long)]
        ledger: Option<PathBuf>,
        /// ATS confirmation mail metadata JSONL. Default: $KANITHANJ_CONFIRMATIONS. No bodies, no email addresses.
        #[arg(long)]
        confirmations: Option<PathBuf>,
        /// Clear a dedupe block for this company only. Requires --force-role and --reason.
        #[arg(long)]
        force_company: Option<String>,
        /// Clear a dedupe block for this role only. Requires --force-company and --reason.
        #[arg(long)]
        force_role: Option<String>,
        /// Skip the ledger check. Requires --reason, which is recorded.
        #[arg(long)]
        skip_dedupe: bool,
        /// Why one blocked pair is kept, or why the ledger check is skipped.
        #[arg(long)]
        reason: Option<String>,
    },
    /// Approve one posting for this run.
    Approve {
        #[arg(long)]
        run: String,
        #[arg(long)]
        id: String,
        /// Claims markdown for text_fit. See `prepare_fit::claims_path` for resolution order.
        #[arg(long)]
        claims: Option<PathBuf>,
    },
    /// Prepare the application pack for the approved posting (alias: prepare).
    #[command(alias = "prepare")]
    Pack {
        #[arg(long, required_unless_present = "submit_ready")]
        run: Option<String>,
        /// Claims markdown for text_fit. See `prepare_fit::claims_path` for resolution order.
        #[arg(long)]
        claims: Option<PathBuf>,
        /// Application ledger JSONL. Default: $KANITHANJ_LEDGER.
        #[arg(long)]
        ledger: Option<PathBuf>,
        /// ATS confirmation mail metadata JSONL. Default: $KANITHANJ_CONFIRMATIONS.
        #[arg(long)]
        confirmations: Option<PathBuf>,
        /// Override a dedupe block. Requires --reason, which is recorded.
        #[arg(long)]
        force: bool,
        /// Skip the ledger check. Requires --reason, which is recorded.
        #[arg(long)]
        skip_dedupe: bool,
        /// Why a blocked company and role is packed anyway, or why the ledger check is skipped.
        #[arg(long)]
        reason: Option<String>,
        /// Write a one-page submit sheet from --form and --cv. Does not need a run.
        #[arg(long)]
        submit_ready: bool,
        #[arg(long, required_if_eq("submit_ready", "true"))]
        form: Option<PathBuf>,
        #[arg(long)]
        cv: Option<PathBuf>,
        #[arg(long, required_if_eq("submit_ready", "true"))]
        out: Option<PathBuf>,
    },
    /// Compare one company and role with the ledger and the confirmation index.
    Dedupe {
        #[arg(long)]
        company: String,
        #[arg(long)]
        role: String,
        /// Application ledger JSONL. Default: $KANITHANJ_LEDGER.
        #[arg(long)]
        ledger: Option<PathBuf>,
        /// ATS confirmation mail metadata JSONL. Default: $KANITHANJ_CONFIRMATIONS.
        #[arg(long)]
        confirmations: Option<PathBuf>,
        /// The posting is marked evergreen.
        #[arg(long)]
        evergreen: bool,
        /// Override a block. Requires --reason, which is recorded.
        #[arg(long)]
        force: bool,
        /// Skip the ledger check. Requires --reason, which is recorded.
        #[arg(long)]
        skip_dedupe: bool,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Map each form field to a CV fact. Each answer names its source.
    Answers {
        #[arg(long)]
        form: PathBuf,
        #[arg(long)]
        cv: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Record that you submitted (alias: submitted); --not-yet sets a follow-up.
    #[command(alias = "submitted")]
    Confirm {
        #[arg(long)]
        run: String,
        #[arg(long)]
        not_yet: bool,
        #[arg(long, default_value_t = 7)]
        followup_days: i64,
    },
    /// Add a note that steers the next pick.
    Steer {
        #[arg(long)]
        run: String,
        #[arg(long)]
        note: String,
        #[arg(long, default_value = "pick")]
        target: String,
    },
    /// Show where a run is.
    Status {
        #[arg(long)]
        run: String,
    },
    /// Why a posting is ranked where it is, or why the rules hid it. Read-only.
    Why {
        #[arg(long)]
        run: String,
        #[arg(long)]
        id: String,
        /// Real-data dir outside the repo (or $KANITHANJ_DATA_DIR). With it (or --postings), why runs the rules
        /// (det:why@2, each reason has a rule_id) and needs no stored trace.
        #[arg(long)]
        data_dir: Option<PathBuf>,
        #[arg(long)]
        profile: Option<PathBuf>,
        #[arg(long)]
        postings: Option<PathBuf>,
        #[arg(long)]
        history: Option<PathBuf>,
        #[arg(long)]
        scores: Option<PathBuf>,
        #[arg(long, default_value_t = 5)]
        top: usize,
        /// Claims markdown for text_fit. See `prepare_fit::claims_path` for resolution order.
        #[arg(long)]
        claims: Option<PathBuf>,
    },
    /// Print the picked posting's apply URL. Read-only; you fill and submit yourself.
    Apply {
        #[arg(long)]
        run: String,
    },
    /// Follow-ups across all runs, soonest first. Read-only.
    Followups {
        #[arg(long)]
        due_by: Option<String>,
    },
    /// Save one posting and its form definition. Read-only. Pass --posting and --form to skip the network.
    Check {
        #[arg(long)]
        url: String,
        #[arg(long)]
        posting: Option<PathBuf>,
        #[arg(long)]
        form: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Validate a JSONL file against the contract (events, or actions with --actions).
    Validate {
        file: PathBuf,
        #[arg(long)]
        actions: bool,
    },
    /// Extract typed fields from a text file. Schema: {"name": "date|email|url|money|bool_remote|phone|text"}.
    Extract {
        file: PathBuf,
        #[arg(long)]
        schema: String,
        #[arg(long, default_value = "local")]
        provider: String,
    },
    /// Build a CV PDF from JSON data and a Typst template; fails without writing output if verify fails.
    Cv {
        #[command(subcommand)]
        cv: CvCmd,
    },
    /// Long-running JSON-line service on stdin/stdout over a scenario session.
    /// Ops: {"op":"replay"|"step"|"status"|"quit"} and {"op":"act","action":{..},"t":n}.
    Serve {
        #[arg(long, required_unless_present_any = ["agui", "a2a", "loop_cmds"])]
        scenario: Option<PathBuf>,
        /// Serve the loop commands over JSON lines on the home's runs:
        /// {"op":"cmd","args":["today"|"why"|"prepare"|"apply"|"submitted"|"followups"|..]} answers {"ok": text} or {"error"}.
        #[arg(long = "loop", conflicts_with = "scenario")]
        loop_cmds: bool,
        /// Serve A2A at this address: agent card + JSON-RPC tasks. Needs --fixtures.
        #[arg(long, requires = "fixtures")]
        a2a: Option<String>,
        /// Handoff input dir (profile.json, postings.json) for --a2a.
        #[arg(long)]
        fixtures: Option<PathBuf>,
        /// A2A skills beyond read-only find_today (e.g. prepare_pick).
        #[arg(long)]
        allow: Vec<String>,
        /// Serve AG-UI over SSE at this address instead: GET /runs/<run_id> replays that run as AG-UI events.
        #[arg(long)]
        agui: Option<String>,
    },
    /// End to end on a fixture dir: sweep -> today -> steer -> approve top -> pack -> not yet -> confirm.
    SampleRun {
        #[arg(long)]
        run: String,
        #[arg(long)]
        fixtures: PathBuf,
    },
}

struct Ctx {
    home: PathBuf,
    now: String,
    run_id: String,
    log: PathBuf,
    run: Run,
    out: String,
    /// Optional `--claims` override for text_fit (prepare / why / approve).
    claims: Option<PathBuf>,
}

fn read_json(p: &Path) -> Result<Value, String> {
    let raw = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", p.display()))
}

impl Ctx {
    fn open(home: &Path, now: &str, run_id: &str) -> Result<Self, String> {
        if !valid_run_id(run_id) {
            return Err(format!("bad run id {run_id:?}: must match ^run-[0-9a-z-]+$"));
        }
        let log = home.join("runs").join(format!("{run_id}.jsonl"));
        let run = replay(run_id, &read_run(&log)?).map_err(|e| e.to_string())?;
        Ok(Ctx {
            home: home.into(),
            now: now.into(),
            run_id: run_id.into(),
            log,
            run,
            out: String::new(),
            claims: None,
        })
    }

    fn ev(&self, step: &str, status: &str) -> EventBuilder {
        event(&self.run_id, step, status).ts(&self.now)
    }

    /// Validate, advance the machine, append. A refused transition is recorded as `failed` when the contract allows it.
    fn emit(&mut self, b: EventBuilder) -> Result<Value, String> {
        let e = b.build();
        validate_event(&e).map_err(|x| x.join("; "))?;
        let (step, status) = (e["step"].as_str().unwrap_or_default(), e["status"].as_str().unwrap_or_default());
        match apply_event(&self.run, &e) {
            Ok(next) => {
                append(&self.log, &e)?;
                self.run = next;
                let _ =
                    writeln!(self.out, "{step}/{status} [{}] {}", e["system"].as_str().unwrap_or_default(), e["data"]);
                Ok(e)
            }
            Err(x) => {
                let from = format!("{}/{}", self.run.step, self.run.status);
                let data = json!({"error": x.to_string(), "from": from, "to": format!("{step}/{status}")});
                let fail = self.ev(step, "failed").data(data).build();
                if validate_event(&fail).is_ok() {
                    append(&self.log, &fail)?;
                }
                Err(format!("{x}: {from} -> {step}/{status}"))
            }
        }
    }

    fn store_path(&self, name: &str) -> PathBuf {
        self.home.join("store").join(&self.run_id).join(name)
    }
    fn load(&self, name: &str) -> Result<Option<Value>, String> {
        let p = self.store_path(name);
        if p.exists() {
            read_json(&p).map(Some)
        } else {
            Ok(None)
        }
    }
    fn save(&self, name: &str, v: &Value) -> Result<(), String> {
        let p = self.store_path(name);
        std::fs::create_dir_all(p.parent().unwrap_or(&self.home)).map_err(|e| e.to_string())?;
        std::fs::write(&p, serde_json::to_string_pretty(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
    fn action(&self, a: Value) -> Result<(), String> {
        validate_action(&a).map_err(|x| x.join("; "))
    }
}

fn survivors(c: &Ctx) -> Result<Vec<Posting>, String> {
    let v = c.load("survivors.json")?.unwrap_or(json!([]));
    serde_json::from_value(v).map_err(|e| e.to_string())
}

fn cmd_sweep(c: &mut Ctx, sources: &Path) -> Result<(), String> {
    let n = read_json(sources)?["sources"].as_array().map_or(0, Vec::len);
    c.emit(c.ev("find", "running").model("det:sweep@1").data(json!({"sources": n})))?;
    let r = sweep_config(sources, &c.now)?;
    for p in &r.accepted {
        let d = json!({"posting_id": p.posting_id, "firm": p.firm, "title": p.title});
        c.emit(c.ev("find", "done").model("det:sweep@1").data(d))?;
    }
    let d = json!({"accepted": r.accepted.len(), "dropped": r.dropped});
    c.emit(c.ev("find", "done").model("det:sweep@1").data(d))?;
    c.save("postings.json", &json!(r.accepted))
}

struct TodayOpts<'a> {
    history: Option<&'a Path>,
    history_source: &'static str,
    postings: Option<&'a Path>,
    scores: Option<&'a Path>,
    top: usize,
    ledger: Option<&'a Path>,
    confirmations: Option<&'a Path>,
    force_company: Option<&'a str>,
    force_role: Option<&'a str>,
    skip_dedupe: bool,
    reason: Option<&'a str>,
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|s| !s.is_empty()).map(PathBuf::from)
}

const UNSET_LEDGER: &str = "dedupe: set --ledger or KANITHANJ_LEDGER, or pass --skip-dedupe --reason";

fn ledger_path(ledger: Option<&Path>) -> Result<PathBuf, String> {
    ledger.map(PathBuf::from).or_else(|| env_path("KANITHANJ_LEDGER")).ok_or_else(|| UNSET_LEDGER.into())
}

fn read_text(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn read_priors(ledger: Option<&Path>, confirmations: Option<&Path>) -> Result<(Vec<Prior>, Vec<Prior>), String> {
    let ledger = parse_ledger(&read_text(&ledger_path(ledger)?)?)?;
    let confirmations = match confirmations.map(PathBuf::from).or_else(|| env_path("KANITHANJ_CONFIRMATIONS")) {
        Some(p) => parse_confirmations(&read_text(&p)?)?,
        None => vec![],
    };
    Ok((ledger, confirmations))
}

/// A reason is required and must not carry an email address.
fn clean_reason(reason: Option<&str>, missing: &str) -> Result<String, String> {
    let reason = reason.map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| missing.to_string())?;
    if reason.contains('@') {
        return Err("dedupe: reason must not contain @".into());
    }
    Ok(reason.to_string())
}

fn dedupe_text(company: &str, role: &str, blocks: &[Block], warnings: &[String]) -> String {
    let mut s = String::new();
    for w in warnings {
        let _ = writeln!(s, "dedupe warning: {w}");
    }
    for b in blocks {
        let _ = writeln!(s, "dedupe block: {company} / {role} on {} from {} ({})", b.date, b.source, b.reason);
    }
    s
}

fn append_jsonl(home: &Path, line: &str) -> Result<(), String> {
    let path = home.join("dedupe-force.jsonl");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    writeln!(f, "{line}").map_err(|e| format!("{}: {e}", path.display()))
}

fn record_force(
    home: &Path,
    now: &str,
    company: &str,
    role: &str,
    reason: &str,
    blocks: &[Block],
) -> Result<(), String> {
    let line = serde_json::to_string(&json!({
        "at": now,
        "company": company,
        "role": role,
        "reason": reason,
        "blocks": blocks.iter().map(|b| json!({"date": b.date, "source": b.source, "reason": b.reason})).collect::<Vec<_>>()
    }))
    .map_err(|e| e.to_string())?;
    append_jsonl(home, &line)
}

fn record_skip(home: &Path, now: &str, company: &str, role: &str, reason: &str) -> Result<(), String> {
    let line = serde_json::to_string(&json!({
        "at": now,
        "company": company,
        "role": role,
        "reason": reason,
        "skip_dedupe": true,
        "blocks": []
    }))
    .map_err(|e| e.to_string())?;
    append_jsonl(home, &line)
}

struct DedupeCheck<'a> {
    home: &'a Path,
    now: &'a str,
    company: &'a str,
    role: &'a str,
    evergreen: bool,
    force: bool,
    reason: Option<&'a str>,
}

/// Print warnings. A block stops the caller unless --force carries a reason, which is appended to dedupe-force.jsonl.
fn enforce_dedupe(g: &DedupeCheck<'_>, ledger: &[Prior], confirmations: &[Prior]) -> Result<String, String> {
    let v = judge(&Query { company: g.company, role: g.role, evergreen: g.evergreen, ledger, confirmations });
    let text = dedupe_text(g.company, g.role, &v.blocks, &v.warnings);
    if v.blocks.is_empty() {
        return Ok(text);
    }
    if !g.force {
        return Err(text);
    }
    let reason = clean_reason(g.reason, "dedupe: --force needs a reason")?;
    record_force(g.home, g.now, g.company, g.role, &reason, &v.blocks)?;
    Ok(format!("{text}dedupe force recorded: {reason}\n"))
}

fn cmd_dedupe(
    g: &DedupeCheck<'_>,
    ledger: Option<&Path>,
    confirmations: Option<&Path>,
    skip: bool,
) -> Result<String, String> {
    if g.company.is_empty() || g.role.is_empty() {
        return Err("dedupe: --company and --role are required".into());
    }
    if skip {
        let reason = clean_reason(g.reason, "dedupe: --skip-dedupe needs a reason")?;
        record_skip(g.home, g.now, g.company, g.role, &reason)?;
        return Ok(format!("dedupe skipped: {reason}\n"));
    }
    let (ledger, confirmations) = read_priors(ledger, confirmations)?;
    let mut text = enforce_dedupe(g, &ledger, &confirmations)?;
    if !text.contains("dedupe ") {
        text.push_str("dedupe clear\n");
    }
    Ok(text)
}

const BUNDLED_SOURCE_RANK: &str = include_str!("../../../contract/fixtures/selection/source_rank.csv");

fn cmd_ingest(c: &mut Ctx, pull: &Path, rank: Option<&Path>) -> Result<(), String> {
    let csv = match rank {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        None => BUNDLED_SOURCE_RANK.to_string(),
    };
    c.emit(c.ev("find", "running").model("det:ingest@1").data(json!({"source": "pull"})))?;
    let r = ingest(&read_json(pull)?, &csv)?;
    let sources: Vec<Value> = r
        .sources
        .iter()
        .filter(|s| s.reliability.is_some() || s.yield_is_estimate)
        .map(|s| json!({"name": s.name, "tier": s.tier, "reliability": s.reliability, "yield_estimate": s.yield_estimate, "yield_is_estimate": s.yield_is_estimate}))
        .collect();
    let d = json!({"accepted": r.postings.len(), "duplicates": r.duplicates.len(), "failed_boards": r.failed_boards, "sources": sources});
    c.emit(c.ev("find", "done").model("det:ingest@1").data(d))?;
    c.save("sources.json", &json!(r.sources))?;
    c.save("duplicates.json", &json!(r.duplicates))?;
    c.save("postings.json", &json!(r.postings))?;
    let _ = writeln!(
        c.out,
        "{} postings, {} duplicates, failed boards: {}",
        r.postings.len(),
        r.duplicates.len(),
        r.failed_boards.join(", ")
    );
    Ok(())
}

fn read_page(url: &str, html: Option<&Path>) -> Result<String, String> {
    if let Some(p) = html {
        return std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    }
    check::curl_fetch(url, &[], check::public_https).map_err(|e| format!("page fetch: {e}"))
}

fn cmd_ingest_scrape(
    c: &mut Ctx,
    url: &str,
    firm: Option<&str>,
    evidence_dir: &Path,
    html: Option<&Path>,
) -> Result<(), String> {
    // Known ATS boards are pulled, not scraped. Refuse before any network call.
    // --html still allows embedded job data from a saved page.
    if html.is_none() {
        if let Some(name) = ats_board_of(url) {
            return Err(format!("URL is a known {name} board; use the ATS pull ingest, not Firecrawl scrape"));
        }
    }
    let page = read_page(url, html)?;
    let embedded = page.contains("JobPosting") || page.contains("applicationForm") || page.contains("questions");
    c.emit(c.ev("find", "running").model("det:ingest@1").data(json!({"source": "embedded", "url": url})))?;
    let key = std::env::var("FIRECRAWL_API_KEY").unwrap_or_default();
    let r = ingest_page(url, firm, &c.now, evidence_dir, Some(&page), &key, &crate::firecrawl::CurlScrape)?;
    let source = r.postings.first().map(|p| p.source.as_str()).unwrap_or("embedded");
    let d = json!({"accepted": r.postings.len(), "source": source, "duplicates": r.duplicates.len(), "embedded_hint": embedded});
    c.emit(c.ev("find", "done").model("det:ingest@1").data(d))?;
    c.save("sources.json", &json!(r.sources))?;
    c.save("duplicates.json", &json!(r.duplicates))?;
    c.save("postings.json", &json!(r.postings))?;
    let ev = r.postings.first().and_then(|p| p.evidence_path.as_deref()).unwrap_or("-");
    let _ = writeln!(c.out, "{} posting from {source}, evidence: {ev}", r.postings.len());
    Ok(())
}

fn load_scorer_general(dir: &Path, private: &Path, general: Option<&Path>) -> Result<Scorer, String> {
    let sc = load_scorer(dir, private)?;
    match general {
        Some(g) => Ok(Scorer::new(sc.into_config().with_general(&read_json(g)?))),
        None => Ok(sc),
    }
}

fn cmd_score(now: &str, dir: &Path, private: &Path, postings: &Path, general: Option<&Path>) -> Result<String, String> {
    let sc = load_scorer_general(dir, private, general)?;
    let posts: Vec<Posting> = serde_json::from_value(read_json(postings)?).map_err(|e| format!("postings: {e}"))?;
    let traces = sc.rank(&posts, now)?;
    serde_json::to_string_pretty(&json!(traces)).map(|x| x + "\n").map_err(|e| e.to_string())
}

fn load_scorer(dir: &Path, private: &Path) -> Result<Scorer, String> {
    let rd = |n: &str| std::fs::read_to_string(dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()));
    let cfg = Config::load(
        &read_json(&dir.join("weights.json"))?,
        &rd("cities.csv")?,
        &rd("companies.csv")?,
        &rd("profile.public.jsonl")?,
        &read_json(private)?,
    )?;
    let origin = dir.join("company_origin.csv");
    let cfg = if origin.exists() { cfg.with_origins(&rd("company_origin.csv")?)? } else { cfg };
    Ok(Scorer::new(cfg))
}

fn cmd_select(c: &mut Ctx, dir: &Path, private: &Path, top: usize, general: Option<&Path>) -> Result<(), String> {
    let sc = load_scorer_general(dir, private, general)?;
    let posts: Vec<Posting> =
        serde_json::from_value(c.load("postings.json")?.unwrap_or(json!([]))).map_err(|e| e.to_string())?;
    c.emit(c.ev("pick", "running").model("det:select@1").data(json!({"candidates_in": posts.len()})))?;
    let traces = sc.rank(&posts, &c.now)?;
    c.save("traces.json", &json!(traces))?;
    let pass: Vec<&Value> = traces.iter().filter(|t| t["gates_passed"] == true).collect();
    let full = pass.iter().filter(|t| t["meets_criteria_pct"].as_f64() == Some(100.0)).count();
    let shown: Vec<&Value> = pass.iter().take(top).copied().collect();
    let keep: Vec<Posting> =
        shown.iter().filter_map(|t| posts.iter().find(|p| p.posting_id == t["posting_id"]).cloned()).collect();
    c.save("survivors.json", &json!(keep))?;
    if keep.is_empty() {
        c.emit(
            c.ev("pick", "failed").model("det:select@1").data(json!({"error": "no_survivors", "scored": traces.len()})),
        )?;
        return Ok(());
    }
    let ranked: Vec<Value> = shown
        .iter()
        .map(|t| json!({"id": t["posting_id"], "firm": t["firm"], "role": t["title"], "where": t["city"], "meets_criteria_pct": t["meets_criteria_pct"], "score": t["score"], "preference_score": t["preference_score"], "general_score": t["general_score"], "combined_score": t["combined_score"], "preference": t["preference"], "general": {"score": t["general"]["score"], "coverage": t["general"]["coverage"], "factors_used": t["general"]["factors_used"], "unknown_factors": t["general"]["unknown_factors"]}, "combined": t["combined"], "vetoed": t["general"]["vetoed"], "thin": t["thin"], "work_rights": t["work_rights"]}))
        .collect();
    let ids: Vec<&Value> = shown.iter().map(|t| &t["posting_id"]).collect();
    let d = json!({"awaits": "approve", "fields": ids, "ranked": ranked, "gates_passed": pass.len(), "meets_100pct": full, "scored": traces.len(), "actions": ["approve", "steer"], "trace": "store/<run>/traces.json"});
    c.emit(c.ev("pick", "needs_user").model("det:select@1").data(d))?;
    for t in &shown {
        let _ = writeln!(
            c.out,
            "  {}  {} — {}  criteria {}% ({} unknown)  score {:.3}  {}",
            t["posting_id"].as_str().unwrap_or_default(),
            t["firm"].as_str().unwrap_or_default(),
            t["title"].as_str().unwrap_or_default(),
            t["meets_criteria_pct"],
            t["unknown_factors"].as_array().map_or(0, Vec::len),
            t["score"].as_f64().unwrap_or(0.0),
            three_scores(t)
        );
    }
    let _ = writeln!(c.out, "{} scored, {} passed checks, {} meet 100% of criteria", traces.len(), pass.len(), full);
    let uo = |t: &Value| t["factors"].as_array().into_iter().flatten().find(|f| f["name"] == "us_origin").cloned();
    let sourced = pass.iter().filter(|t| uo(t).is_some_and(|f| f["estimate"] == false)).count();
    let us = pass.iter().filter(|t| uo(t).is_some_and(|f| f["value"].as_f64() == Some(1.0))).count();
    let joint = pass.iter().filter(|t| t["joint_bonus"]["applied"] == true).count();
    let bad = ordering_violations(&traces);
    let _ = writeln!(
        c.out,
        "us_origin: {us} of {} passing are US-HQ; HQ sourced (non-estimate) {sourced} of {}; joint flow+spacex bonus on {joint}; ordering violations {}",
        pass.len(),
        pass.len(),
        bad.len()
    );
    Ok(())
}

fn dedupe_drop_detail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("dedupe block:")).collect();
    if lines.is_empty() {
        text.trim().to_string()
    } else {
        lines.join("; ")
    }
}

fn cmd_today(c: &mut Ctx, profile: Option<&Path>, t: &TodayOpts) -> Result<(), String> {
    let skip_reason = if t.skip_dedupe {
        Some(clean_reason(t.reason, "dedupe: --skip-dedupe needs a reason")?)
    } else {
        if t.force_company.is_some() != t.force_role.is_some() {
            return Err("today: --force-company and --force-role are both required".into());
        }
        if t.force_company.is_some() {
            let _ = clean_reason(t.reason, "dedupe: --force-company needs a reason")?;
        } else if t.reason.map(str::trim).is_some_and(|s| !s.is_empty()) {
            return Err("today: --reason needs --force-company and --force-role, or --skip-dedupe".into());
        }
        None
    };
    // A missing or unreadable ledger fails here, before any event is written.
    let priors = if skip_reason.is_some() { None } else { Some(read_priors(t.ledger, t.confirmations)?) };
    let history = t.history;
    let posts: Vec<Posting> = match t.postings {
        Some(p) => {
            c.emit(c.ev("find", "running").model("det:file@1").data(json!({"source": "file"})))?;
            let (posts, fmt) = load_postings(&read_json(p)?, &c.now)?;
            let d = json!({"accepted": posts.len(), "dropped": [], "format": fmt});
            c.emit(c.ev("find", "done").model("det:file@1").data(d))?;
            posts
        }
        None => load_postings(&c.load("postings.json")?.unwrap_or(json!([])), &c.now)?.0,
    };
    let (prof_v, label) = match profile {
        Some(p) => (read_json(p)?, format!("profile: {}", p.display())),
        None => {
            let d = Profile::default();
            (
                serde_json::to_value(&d).map_err(|e| e.to_string())?,
                format!(
                    "profile: default (max_age_days {}, daily_cap {}, max_active_per_firm {}, reject_window_days {})",
                    d.max_age_days, d.daily_cap, d.max_active_per_firm, d.reject_window_days
                ),
            )
        }
    };
    let _ = writeln!(c.out, "{label}");
    let prof: Profile = serde_json::from_value(prof_v.clone()).map_err(|e| e.to_string())?;
    c.save("profile.json", &prof_v)?;
    let hist: Vec<HistoryRow> = match history {
        Some(h) => serde_json::from_value(read_json(h)?).map_err(|e| format!("{}: {e}", h.display()))?,
        None => vec![],
    };
    if let Some(reason) = &skip_reason {
        if posts.is_empty() {
            record_skip(&c.home, &c.now, "all", "all", reason)?;
        } else {
            for p in &posts {
                record_skip(&c.home, &c.now, &p.firm, &p.title, reason)?;
            }
        }
        let _ = writeln!(c.out, "dedupe skipped: {reason}");
    }
    c.emit(c.ev("pick", "running").model("det:rules@1").data(json!({
        "candidates_in": posts.len(),
        "history_source": t.history_source
    })))?;
    // Dedupe before the hard rules, so a blocked row never takes a same-firm slot and keeps the dedupe reason.
    // The daily cap runs after the guard, so a freed slot can still be filled.
    let mut dedupe_drops = Vec::new();
    let posts = if let Some((ledger, confirms)) = priors.as_ref() {
        let mut kept = Vec::new();
        for p in posts {
            let forced =
                t.force_company.zip(t.force_role).is_some_and(|(co, role)| same_pair(co, role, &p.firm, &p.title));
            match enforce_dedupe(
                &DedupeCheck {
                    home: &c.home,
                    now: &c.now,
                    company: &p.firm,
                    role: &p.title,
                    evergreen: p.evergreen,
                    force: forced,
                    reason: t.reason,
                },
                ledger,
                confirms,
            ) {
                Ok(text) => {
                    if !text.is_empty() {
                        let _ = write!(c.out, "{text}");
                    }
                    kept.push(p);
                }
                Err(text) => {
                    let detail = dedupe_drop_detail(&text);
                    let _ = write!(c.out, "{text}");
                    dedupe_drops.push(Drop { posting_id: p.posting_id, reason: DropReason::Dedupe, detail });
                }
            }
        }
        kept
    } else {
        posts
    };
    let uncapped = Profile { daily_cap: usize::MAX, ..prof.clone() };
    let mut o = apply_hard_rules(&posts, &uncapped, &hist, &c.now)?;
    o.drops.extend(dedupe_drops);
    let mut ranked = None;
    if let Some(sp) = t.scores {
        let r = rank_shortlist(&o.survivors, &read_json(sp)?, t.top.min(prof.daily_cap))?;
        let keep: Vec<Posting> =
            r.iter().filter_map(|x| o.survivors.iter().find(|p| p.posting_id == x.posting_id).cloned()).collect();
        o.survivors = keep;
        ranked = Some(json!(r));
        c.save("ranked.json", &json!(r))?;
    } else if o.survivors.len() > prof.daily_cap {
        let rest = o.survivors.split_off(prof.daily_cap);
        for p in rest {
            o.drops.push(Drop {
                posting_id: p.posting_id,
                reason: DropReason::DailyCap,
                detail: format!("cap={}", prof.daily_cap),
            });
        }
    }
    o.notes = o
        .survivors
        .iter()
        .filter(|p| p.work_permit.as_deref() == Some("unknown"))
        .map(|p| Note { posting_id: p.posting_id.clone(), note: "eligibility unknown".into() })
        .collect();
    c.save("survivors.json", &json!(o.survivors))?;
    c.save("drops.json", &json!(o.drops))?;
    if o.survivors.is_empty() {
        let d = json!({"error": "no_survivors", "drops": o.drops});
        c.emit(c.ev("pick", "failed").model("det:rules@1").data(d))?;
        return Ok(());
    }
    let ids: Vec<&str> = o.survivors.iter().map(|p| p.posting_id.as_str()).collect();
    let mut d = json!({"awaits": "approve", "fields": ids, "drops": o.drops, "notes": o.notes, "actions": ["approve", "steer"]});
    if let Some(r) = ranked {
        d["ranked"] = r;
        d["basis"] =
            json!("det:rank@1: known score high to low, then unknown by freshness; scores are labelled by kind");
    }
    c.emit(c.ev("pick", "needs_user").model("det:rules@1").data(d))?;
    for p in &o.survivors {
        let _ = writeln!(
            c.out,
            "  {}  {} — {} ({})",
            p.posting_id,
            p.firm,
            p.title,
            p.location.as_deref().map(dedupe_location).as_deref().unwrap_or("-")
        );
    }
    if o.drops.len() <= 20 {
        for d in &o.drops {
            let _ = writeln!(c.out, "  hidden by rules: {} {:?}: {}", d.posting_id, d.reason, d.detail);
        }
    } else {
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for d in &o.drops {
            *by.entry(format!("{:?}", d.reason)).or_default() += 1;
        }
        let _ =
            writeln!(c.out, "  hidden by rules: {} ({by:?}); `why --id <posting_id>` explains any one", o.drops.len());
    }
    Ok(())
}

fn cmd_approve(c: &mut Ctx, id: &str) -> Result<(), String> {
    if !survivors(c)?.iter().any(|p| p.posting_id == id) {
        return Err(format!("{id} not in today's pick queue"));
    }
    c.action(json!({"action": "approve", "target": "pick", "id": id, "step": "pick", "run_id": c.run_id}))?;
    c.emit(c.ev("pick", "done").system("human").data(json!({"id": id})))?;
    c.save("picked.json", &json!({"id": id}))?;
    let p = survivors(c)?.into_iter().find(|p| p.posting_id == id).ok_or("picked posting missing")?;
    let prof: Profile = match c.load("profile.json")? {
        Some(v) => serde_json::from_value(v).map_err(|e| e.to_string())?,
        None => Profile::default(),
    };
    let ranked = c.load("ranked.json")?.unwrap_or(json!([]));
    let rk = ranked.as_array().map_or(&[][..], Vec::as_slice);
    let rank = rk.iter().position(|r| r["posting_id"] == id).map(|i| (i, rk.len(), &rk[i]));
    let traces = c.load("traces.json")?.unwrap_or(json!([]));
    let trace = traces.as_array().into_iter().flatten().find(|t| t["posting_id"] == id);
    let ranked_has_score = rank.as_ref().and_then(|(_, _, r)| r["score"].as_f64()).is_some();
    let generated = if ranked_has_score {
        None
    } else {
        match ensure_generated_fit(c, &p) {
            Ok(g) => g,
            Err(e) => {
                let _ = writeln!(c.out, "warning: fit score unknown ({e})");
                None
            }
        }
    };
    let reasons = why_reasons(&p, &prof, &c.now, rank, trace, generated.as_ref())?;
    let unknown = reasons.iter().filter(|r| r["known"] == false).count();
    let d = json!({"id": id, "reasons": reasons, "unknown": unknown, "basis": "det:why@1: posting row, hard-rule profile, rank/select trace; no invented claims"});
    c.emit(c.ev("why", "done").model("det:why@1").data(d))?;
    let _ = writeln!(c.out, "why {id}:");
    for r in &reasons {
        let v = match &r["value"] {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        let _ =
            writeln!(c.out, "  - {}: {v}  [{}]", r["claim"].as_str().unwrap_or(""), r["basis"].as_str().unwrap_or(""));
    }
    Ok(())
}

fn ensure_generated_fit(c: &Ctx, p: &Posting) -> Result<Option<Value>, String> {
    let digest = prepare_fit::inputs_digest(&c.home, p, c.claims.as_deref())?;
    let doc = c.load("scores.generated.json")?;
    if let Some(row) = doc.as_ref().and_then(|d| d["scores"].get(&p.posting_id)).cloned() {
        if row["score"].as_f64().is_some() && row["inputs_digest"].as_str() == Some(digest.as_str()) {
            return Ok(Some(row));
        }
    }
    let computed = prepare_fit::compute_for_posting(&c.home, p, c.claims.as_deref())?;
    if computed.score.is_none() {
        return Ok(None);
    }
    let merged = prepare_fit::merge_generated(doc, &p.posting_id, &computed, Some(&digest))?;
    c.save("scores.generated.json", &merged)?;
    Ok(merged["scores"].get(&p.posting_id).cloned())
}

fn prepare_text_fit(c: &Ctx, p: &Posting, rank: Option<(usize, usize)>) -> Result<(String, Value), String> {
    let computed = prepare_fit::compute_for_posting(&c.home, p, c.claims.as_deref())?;
    match computed.score {
        Some(score) => {
            let digest = prepare_fit::inputs_digest(&c.home, p, c.claims.as_deref())?;
            let merged = prepare_fit::merge_generated(
                c.load("scores.generated.json")?,
                &p.posting_id,
                &computed,
                Some(&digest),
            )?;
            c.save("scores.generated.json", &merged)?;
            let (mut text, mut fit) = pack_sections::fit_known(score, &computed.kind, rank);
            text.push_str(&components_markdown(&computed));
            fit["basis"] = json!(computed.basis);
            fit["components"] = computed.components.clone();
            Ok((text, fit))
        }
        None => Ok(pack_sections::fit_unknown(
            computed.unknown_reason.as_deref().unwrap_or("no scores file or score for this posting"),
        )),
    }
}

fn cmd_pack(
    c: &mut Ctx,
    ledger: Option<&Path>,
    confirmations: Option<&Path>,
    force: bool,
    skip_dedupe: bool,
    reason: Option<&str>,
) -> Result<(), String> {
    let Some(pid) = c.load("picked.json")?.and_then(|v| v["id"].as_str().map(String::from)) else {
        c.emit(c.ev("pack", "running").model("det:pack@1").data(json!({"id": null})))?;
        return Err("nothing picked".into());
    };
    let p = survivors(c)?.into_iter().find(|p| p.posting_id == pid).ok_or("picked posting missing")?;
    if skip_dedupe {
        let reason = clean_reason(reason, "dedupe: --skip-dedupe needs a reason")?;
        record_skip(&c.home, &c.now, &p.firm, &p.title, &reason)?;
        let _ = writeln!(c.out, "dedupe skipped: {reason}");
    } else {
        let (ledger_rows, confirms) = read_priors(ledger, confirmations)?;
        let block = enforce_dedupe(
            &DedupeCheck {
                home: &c.home,
                now: &c.now,
                company: &p.firm,
                role: &p.title,
                evergreen: p.evergreen,
                force,
                reason,
            },
            &ledger_rows,
            &confirms,
        )?;
        if !block.is_empty() {
            let _ = write!(c.out, "{block}");
        }
    }
    c.emit(c.ev("pack", "running").model("det:pack@1").data(json!({"id": pid})))?;
    let out = c.home.join("packs").join(&c.run_id).join("PACK.md");
    std::fs::create_dir_all(out.parent().unwrap_or(&c.home)).map_err(|e| e.to_string())?;
    let body = format!(
        "# {} — {}\n\n- URL: {}\n- Location: {}\n- Source: {}\n- Published: {}\n\nDeterministic render only. Fill and submit yourself; kanithanj never submits.\n",
        p.firm,
        p.title,
        p.url,
        p.location.as_deref().map(dedupe_location).as_deref().unwrap_or("-"),
        p.source,
        p.published_at.as_deref().unwrap_or("-")
    );
    let cv = pack_sections::latest_cv_release(&c.home);
    let ranked = c.load("ranked.json")?.unwrap_or(json!([]));
    let rk = ranked.as_array().map_or(&[][..], Vec::as_slice);
    let row = rk.iter().position(|r| r["posting_id"] == pid.as_str()).map(|i| (i, rk.len(), &rk[i]));
    let (fit_text, fit) = match row.and_then(|(i, n, r)| r["score"].as_f64().map(|s| (i, n, s, r))) {
        Some((i, n, s, r)) => {
            let kind = r["score_kind"].as_str().unwrap_or("unknown");
            pack_sections::fit_known(s, kind, Some((i, n)))
        }
        None => prepare_text_fit(c, &p, row.map(|(i, n, _)| (i, n)))?,
    };
    let form_path = c.home.join("forms").join(format!("{pid}.json"));
    let form = if form_path.exists() { Some(read_json(&form_path)?) } else { None };
    let (form_text, n_fields) = pack_sections::form_section(&pid, form.as_ref());
    let mut files = vec![format!("packs/{}/PACK.md", c.run_id)];
    if let Some(f) = form.as_ref() {
        let stored = pack_sections::stored_form(f);
        let form_out = out.with_file_name("form.json");
        std::fs::write(&form_out, serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())? + "\n")
            .map_err(|e| e.to_string())?;
        files.push(format!("packs/{}/form.json", c.run_id));
    }
    let (cv_text, cvj) = match cv_choose::chosen(&c.home) {
        cv_choose::ChosenCv::Ok(ch) => {
            std::fs::copy(&ch.pdf, out.with_file_name("cv.pdf")).map_err(|e| e.to_string())?;
            files.push(format!("packs/{}/cv.pdf", c.run_id));
            (cv_choose::chosen_section(&ch), json!({"chosen": true, "sha256": ch.sha256}))
        }
        cv_choose::ChosenCv::Changed => (cv_choose::CHANGED_SECTION.into(), json!({"chosen": false, "known": false})),
        cv_choose::ChosenCv::None => (
            pack_sections::cv_section(cv.as_ref()),
            cv.as_ref().map_or(Value::Null, |c| json!({"version": c.version, "sha256": c.sha256})),
        ),
    };
    let body = format!("{body}\n{cv_text}\n{fit_text}\n{form_text}");
    std::fs::write(&out, body).map_err(|e| e.to_string())?;
    let files = json!(files);
    let d = json!({"id": pid, "files": files, "cv": cvj, "fit": fit, "form_fields": n_fields});
    c.emit(c.ev("pack", "done").model("det:pack@1").data(d))?;
    c.emit(c.ev("apply", "needs_user").data(json!({"awaits": "confirm_submitted", "url": p.url})))?;
    let d = json!({"awaits": "confirm_submitted", "actions": ["confirm_submitted", "not_yet"]});
    c.emit(c.ev("confirm", "needs_user").data(d))?;
    Ok(())
}

fn cmd_confirm(c: &mut Ctx, not_yet: bool, days: i64) -> Result<(), String> {
    if not_yet {
        c.action(json!({"action": "not_yet", "step": "confirm", "run_id": c.run_id}))?;
        let d = json!({"awaits": "confirm_submitted", "phase": "not_yet"});
        c.emit(c.ev("confirm", "needs_user").data(d))?;
        return Ok(());
    }
    c.action(json!({"action": "confirm_submitted", "step": "confirm", "run_id": c.run_id}))?;
    let id = c.load("picked.json")?.map(|v| v["id"].clone()).unwrap_or(Value::Null);
    c.emit(c.ev("confirm", "done").system("human").data(json!({"id": id})))?;
    let due = (parse_ts(&c.now)? + chrono::Duration::days(days)).date_naive().to_string();
    c.emit(c.ev("followup", "done").model("det:followup@1").data(json!({"due": due, "after_days": days})))?;
    Ok(())
}

fn cmd_steer(c: &mut Ctx, note: &str, target: &str) -> Result<(), String> {
    c.action(json!({"action": "steer", "note": note, "step": target, "run_id": c.run_id}))?;
    c.emit(c.ev("steer", "done").data(json!({"note": note, "target": target, "compiled": null})))?;
    Ok(())
}

fn cmd_status(c: &mut Ctx) -> Result<(), String> {
    let n = read_run(&c.log)?.len();
    let s = json!({"run": c.run_id, "step": c.run.step, "status": c.run.status, "events": n, "notes": c.run.notes});
    let _ = writeln!(c.out, "{s}");
    Ok(())
}

fn generated_score_line(c: &Ctx, id: &str) -> Result<Option<String>, String> {
    let Some(d) = c.load("scores.generated.json")? else { return Ok(None) };
    let row = &d["scores"][id];
    let Some(stored) = row["score"].as_f64() else { return Ok(None) };
    let stored_kind = row["kind"].as_str().unwrap_or("text_fit");
    let Some(p) = survivors(c)?.into_iter().find(|p| p.posting_id == id) else {
        return Ok(Some(format!("score stale (stored {stored} ({stored_kind}); posting not available to refresh)")));
    };
    let digest = prepare_fit::inputs_digest(&c.home, &p, c.claims.as_deref())?;
    if row["inputs_digest"].as_str() == Some(digest.as_str()) {
        return Ok(Some(format!("score {stored} ({stored_kind})")));
    }
    let computed = prepare_fit::compute_for_posting(&c.home, &p, c.claims.as_deref())?;
    match computed.score {
        Some(fresh) => Ok(Some(format!("score {fresh} ({})", computed.kind))),
        None => Ok(Some(format!("score stale (stored {stored} ({stored_kind}); current inputs produce no score)"))),
    }
}

fn cmd_why(c: &mut Ctx, id: &str) -> Result<(), String> {
    let traces = c.load("traces.json")?.unwrap_or(json!([]));
    let all = traces.as_array().map_or(&[][..], Vec::as_slice);
    if let Some((i, t)) = all.iter().enumerate().find(|(_, t)| t["posting_id"] == id) {
        why_trace(c, id, i, all.len(), t);
        return Ok(());
    }
    let ranked = c.load("ranked.json")?.unwrap_or(json!([]));
    if let Some((i, r)) = ranked.as_array().into_iter().flatten().enumerate().find(|(_, r)| r["posting_id"] == id) {
        let score = match r["score"].as_f64() {
            Some(s) => format!("score {s} ({})", r["score_kind"].as_str().unwrap_or("unknown")),
            None => generated_score_line(c, id)?.unwrap_or_else(|| "score unknown".into()),
        };
        let _ = writeln!(
            c.out,
            "{id}: rank {} of {}, {score}; det:rank@1 (known score high to low, then unknown by freshness)",
            i + 1,
            ranked.as_array().map_or(0, Vec::len)
        );
        return Ok(());
    }
    if survivors(c)?.iter().any(|p| p.posting_id == id) {
        if let Some(line) = generated_score_line(c, id)? {
            let _ = writeln!(c.out, "{id}: passed the hard rules; {line} [store/<run>/scores.generated.json]");
            return Ok(());
        }
        let _ = writeln!(c.out, "{id}: passed the hard rules; not ranked (no scores given)");
        return Ok(());
    }
    let drops = c.load("drops.json")?.unwrap_or(json!([]));
    if let Some(d) = drops.as_array().into_iter().flatten().find(|d| d["posting_id"] == id) {
        let _ = writeln!(
            c.out,
            "{id}: hidden by rules: {}: {}",
            title_case(d["reason"].as_str().unwrap_or("?")),
            d["detail"].as_str().unwrap_or("")
        );
        return Ok(());
    }
    Err(format!("{id} not in this run"))
}

/// Data dir from the flag or $KANITHANJ_DATA_DIR; refused inside the repo.
fn data_dir_arg(a: Option<&Path>) -> Result<Option<PathBuf>, String> {
    kanithanj_core::why::data_dir(a)
}

/// The explicit path, else `<data dir>/<name>` when it exists.
fn in_dir(x: &Option<PathBuf>, dd: Option<&Path>, name: &str) -> Option<PathBuf> {
    x.clone().or_else(|| dd.map(|d| d.join(name)).filter(|p| p.exists()))
}

fn history_file_present(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// `--history`, then `<data-dir>/history.json`, then `<home>/history.json`.
/// A present but unreadable file is left to the caller so it errors instead of looking like no history.
fn resolve_history_file(
    explicit: &Option<PathBuf>,
    data_dir: Option<&Path>,
    home: &Path,
) -> Option<(PathBuf, &'static str)> {
    if let Some(p) = explicit {
        return Some((p.clone(), "flag"));
    }
    if let Some(d) = data_dir {
        let p = d.join("history.json");
        if history_file_present(&p) {
            return Some((p, "data-dir"));
        }
    }
    let p = home.join("history.json");
    if history_file_present(&p) {
        return Some((p, "home"));
    }
    None
}

struct WhyIn {
    postings: PathBuf,
    profile: Option<PathBuf>,
    history: Option<PathBuf>,
    scores: Option<PathBuf>,
    top: usize,
}

/// Rules-only why (det:why@2): every reason carries a rule_id. No trace, network or model needed.
fn cmd_why_rules(c: &mut Ctx, id: &str, i: &WhyIn) -> Result<(), String> {
    let posts: Vec<Posting> = serde_json::from_value(read_json(&i.postings)?).map_err(|e| e.to_string())?;
    let prof: Profile = match &i.profile {
        Some(p) => serde_json::from_value(read_json(p)?).map_err(|e| e.to_string())?,
        None => Profile::default(),
    };
    let hist: Vec<HistoryRow> = match &i.history {
        Some(h) => serde_json::from_value(read_json(h)?).map_err(|e| format!("{}: {e}", h.display()))?,
        None => vec![],
    };
    let scores = i.scores.as_deref().map(read_json).transpose()?;
    let rs = kanithanj_core::why::explain(&posts, &prof, &hist, &c.now, id, scores.as_ref(), i.top)?;
    let p = posts.iter().find(|p| p.posting_id == id).ok_or("posting missing")?;
    let _ = writeln!(c.out, "{id}: {} — {} (det:why@2, rules only)", p.firm, p.title);
    for r in &rs {
        let v = serde_json::to_value(r.verdict).map_err(|e| e.to_string())?;
        let _ = writeln!(c.out, "  [{}] {}: {}", r.rule_id, v.as_str().unwrap_or("?"), r.detail);
    }
    Ok(())
}

/// "preference P (cov 71%, 5 used)  general G (...)  combined C (...)": "unknown" for a missing layer,
/// coverage = share of the layer's weight that was known, and "VETO" for a hard red flag.
pub fn three_scores(t: &Value) -> String {
    let f = |l: &Value| {
        let s = l["score"].as_f64().map_or("unknown".into(), |x| format!("{x:.3}"));
        let c = l["coverage"].as_f64().unwrap_or(0.0) * 100.0;
        let n = l["factors_used"].as_array().map_or(0, Vec::len);
        format!("{s} (cov {c:.0}%, {n} used)")
    };
    let veto = if t["general"]["vetoed"] == true { "  VETO (hard red flag)" } else { "" };
    format!("preference {}  general {}  combined {}{veto}", f(&t["preference"]), f(&t["general"]), f(&t["combined"]))
}

/// `why` over a select trace: rank, checks, then each factor with value, weight, threshold and label.
fn why_trace(c: &mut Ctx, id: &str, i: usize, n: usize, t: &Value) {
    let f = |v: &Value| v.as_f64().map_or("unknown".into(), |x| format!("{x:.2}"));
    let _ = writeln!(
        c.out,
        "{id}: {} — {}; rank {} of {n} (det:select@1), criteria {}%, score {}; {}",
        t["firm"].as_str().unwrap_or_default(),
        t["title"].as_str().unwrap_or_default(),
        i + 1,
        t["meets_criteria_pct"],
        f(&t["score"]),
        three_scores(t)
    );
    for g in t["gates"].as_array().into_iter().flatten() {
        let mark = if g["pass"] == true { "pass" } else { "FAIL" };
        let _ = writeln!(
            c.out,
            "  check {} {mark}: {}",
            g["name"].as_str().unwrap_or("?"),
            g["detail"].as_str().unwrap_or("")
        );
    }
    for x in t["factors"].as_array().into_iter().flatten() {
        let met = if x["met"] == true { "met" } else { "not met" };
        let est = if x["estimate"] == true { ", estimate" } else { "" };
        let _ = writeln!(
            c.out,
            "  factor {} {} (weight {}, threshold {}) {met} [{}{est}]: {}",
            x["name"].as_str().unwrap_or("?"),
            f(&x["value"]),
            f(&x["weight"]),
            f(&x["threshold"]),
            x["provenance"].as_str().unwrap_or("unknown"),
            x["basis"].as_str().unwrap_or("")
        );
    }
}

fn title_case(s: &str) -> String {
    let mut ch = s.chars();
    ch.next().map(|f| f.to_uppercase().chain(ch).collect()).unwrap_or_default()
}

fn cmd_apply(c: &mut Ctx) -> Result<(), String> {
    let pid = c.load("picked.json")?.and_then(|v| v["id"].as_str().map(String::from)).ok_or("nothing picked")?;
    let p = survivors(c)?.into_iter().find(|p| p.posting_id == pid).ok_or("picked posting missing")?;
    let _ = writeln!(c.out, "{}\nOpen it, fill from PACK.md and submit yourself; kanithanj never submits.", p.url);
    Ok(())
}

fn cmd_followups(home: &Path, due_by: Option<&str>) -> Result<String, String> {
    let mut rows = vec![];
    let dir = home.join("runs");
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Ok("no follow-ups due\n".into()),
    };
    for e in entries.flatten() {
        let path = e.path();
        let Some(run) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else { continue };
        let (mut id, mut due) = (Value::Null, None);
        for ev in read_run(&path)? {
            match (ev["step"].as_str(), ev["status"].as_str()) {
                (Some("confirm"), Some("done")) => id = ev["data"]["id"].clone(),
                (Some("followup"), Some("done")) => due = ev["data"]["due"].as_str().map(String::from),
                _ => {}
            }
        }
        if let Some(d) = due.filter(|d| due_by.is_none_or(|b| d.as_str() <= b)) {
            rows.push((d, run, id.as_str().unwrap_or("-").to_string()));
        }
    }
    rows.sort();
    if rows.is_empty() {
        return Ok("no follow-ups due\n".into());
    }
    Ok(rows.iter().map(|(d, r, i)| format!("{d}  {r}  {i}\n")).collect())
}

fn cmd_sample_run(home: &Path, now: &str, run: &str, f: &Path) -> Result<String, String> {
    let mut c = Ctx::open(home, now, run)?;
    cmd_sweep(&mut c, &f.join("sources.json"))?;
    let h = f.join("history.json");
    let ledger = f.join("ledger.jsonl");
    cmd_today(
        &mut c,
        Some(&f.join("profile.json")),
        &TodayOpts {
            history: Some(&h),
            history_source: "flag",
            postings: None,
            scores: None,
            top: 5,
            ledger: Some(&ledger),
            confirmations: None,
            force_company: None,
            force_role: None,
            skip_dedupe: false,
            reason: None,
        },
    )?;
    let top = survivors(&c)?.first().map(|p| p.posting_id.clone()).ok_or("no survivors")?;
    cmd_steer(&mut c, "skip firms that rejected me in 90 days", "pick")?;
    cmd_approve(&mut c, &top)?;
    cmd_pack(&mut c, Some(&ledger), None, false, false, None)?;
    cmd_confirm(&mut c, true, 7)?;
    cmd_confirm(&mut c, false, 7)?;
    cmd_status(&mut c)?;
    Ok(c.out)
}

fn cmd_validate(file: &Path, actions: bool) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut out = String::new();
    let mut bad = 0;
    for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(l).map_err(|e| format!("line {}: {e}", i + 1))?;
        let r = if actions { validate_action(&v) } else { validate_event(&v) };
        if let Err(errs) = r {
            bad += 1;
            let _ = writeln!(out, "line {}: {}", i + 1, errs.join("; "));
        }
    }
    let _ = writeln!(out, "{}: {}", file.display(), if bad == 0 { "OK".to_string() } else { format!("{bad} invalid") });
    if bad == 0 {
        Ok(out)
    } else {
        Err(out)
    }
}

fn cmd_extract(file: &Path, schema: &str, provider: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let spec: BTreeMap<String, String> = serde_json::from_str(schema).map_err(|e| e.to_string())?;
    let mut fields = vec![];
    for (k, v) in &spec {
        fields.push((k.as_str(), FieldType::parse(v).map_err(|e| e.to_string())?));
    }
    let p = get(provider).map_err(|e| e.to_string())?;
    let mut out = String::new();
    for x in p.extract(&text, &fields).map_err(|e| e.to_string())? {
        let _ = writeln!(out, "{}", serde_json::to_string(&x).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Run ids for sample and walkthrough runs. These never go to the default tracker home.
const SAMPLE_RUN_PREFIXES: [&str; 4] = ["run-sample-", "sample-", "run-walkthrough-", "walkthrough-"];

/// A sample or walkthrough run needs an explicit home (--home or $KANITHANJ_HOME), so it can
/// never land in the real tracker by accident. Other run ids pass unchanged.
fn refuse_sample_on_default_home(run: &str, home_explicit: bool) -> Result<(), String> {
    if home_explicit || !SAMPLE_RUN_PREFIXES.iter().any(|p| run.starts_with(p)) {
        return Ok(());
    }
    Err(format!(
        "run {run} is a sample run: pass --home <dir> or set KANITHANJ_HOME (refusing the default tracker home)"
    ))
}

fn default_home() -> PathBuf {
    if let Ok(h) = std::env::var("KANITHANJ_HOME") {
        return h.into();
    }
    let base = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    Path::new(&base).join(".local/share/kanithanj")
}

/// `today`: explicit files, else the data dir (`--data-dir` or $KANITHANJ_DATA_DIR).
fn dispatch_today(c: &mut Ctx, cmd: &Cmd) -> Result<(), String> {
    let Cmd::Today {
        profile,
        data_dir,
        history,
        postings,
        scores,
        top,
        ledger,
        confirmations,
        force_company,
        force_role,
        skip_dedupe,
        reason,
        ..
    } = cmd
    else {
        unreachable!()
    };
    // $KANITHANJ_DATA_DIR applies only when no explicit --profile is given (explicit files never mix).
    let dd = if data_dir.is_some() || profile.is_none() { data_dir_arg(data_dir.as_deref())? } else { None };
    let pick = |x: &Option<PathBuf>, n: &str| in_dir(x, dd.as_deref(), n);
    let hist = resolve_history_file(history, dd.as_deref(), &c.home);
    let (h, source) = match &hist {
        Some((p, s)) => (Some(p.as_path()), *s),
        None => (None, "none"),
    };
    let (ps, sc) = (pick(postings, "postings.json"), pick(scores, "scores.json"));
    let prof = pick(profile, "profile.json");
    let o = TodayOpts {
        history: h,
        history_source: source,
        postings: ps.as_deref(),
        scores: sc.as_deref(),
        top: *top,
        ledger: ledger.as_deref(),
        confirmations: confirmations.as_deref(),
        force_company: force_company.as_deref(),
        force_role: force_role.as_deref(),
        skip_dedupe: *skip_dedupe,
        reason: reason.as_deref(),
    };
    cmd_today(c, prof.as_deref(), &o)
}

/// `why`: rules-only reasons when the id is in the data dir's queue, else the run store.
fn dispatch_why(c: &mut Ctx, cmd: &Cmd) -> Result<(), String> {
    let Cmd::Why { id, data_dir, profile, postings, history, scores, top, .. } = cmd else { unreachable!() };
    // $KANITHANJ_DATA_DIR applies only when no explicit --postings is given (explicit files never mix).
    let dd = if data_dir.is_some() || postings.is_none() { data_dir_arg(data_dir.as_deref())? } else { None };
    let pick = |x: &Option<PathBuf>, n: &str| in_dir(x, dd.as_deref(), n);
    match pick(postings, "postings.json") {
        // An id not in the data dir's queue falls back to the run store (traces, ranked, drops).
        Some(ps) if read_json(&ps)?.as_array().is_some_and(|a| a.iter().any(|p| p["posting_id"] == id.as_str())) => {
            let i = WhyIn {
                postings: ps,
                profile: pick(profile, "profile.json"),
                history: resolve_history_file(history, dd.as_deref(), &c.home).map(|(p, _)| p),
                scores: pick(scores, "scores.json"),
                top: *top,
            };
            cmd_why_rules(c, id, &i)
        }
        _ => cmd_why(c, id),
    }
}

fn cmd_finder(
    fixtures: &std::path::Path,
    as_json: bool,
    out: Option<&std::path::Path>,
    live: bool,
    postings: Option<&std::path::Path>,
) -> Result<String, String> {
    let report = if live {
        let Some(path) = postings else {
            return Err(
                "Live-board run is optional and must be labelled. Pass --postings <file> with --live; this command never fetches a board and never submits."
                    .into(),
            );
        };
        let v = read_json(path)?;
        let rows = if let Some(arr) = v.as_array() {
            arr.clone()
        } else if let Some(arr) = v["postings"].as_array() {
            arr.clone()
        } else {
            return Err(format!("{}: expected a posting array", path.display()));
        };
        let postings: Vec<kanithanj_core::sweep::Posting> = rows
            .iter()
            .map(|r| serde_json::from_value(r.clone()).map_err(|e| format!("{}: {e}", path.display())))
            .collect::<Result<_, _>>()?;
        let set = kanithanj_core::select::ranking_quality::load_set(fixtures)?;
        kanithanj_core::select::finder::run_postings(
            fixtures,
            &postings,
            set.facts,
            kanithanj_core::select::finder::SOURCE_LIVE,
        )?
    } else {
        if postings.is_some() {
            return Err(
                "--postings is for a labelled live-board run; pass --live as well, or omit --postings to use the bundled fixtures"
                    .into(),
            );
        }
        kanithanj_core::select::finder::run_dir(fixtures, false)?
    };
    let mut json_body = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    json_body.push('\n');
    if let Some(path) = out {
        std::fs::write(path, &json_body).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if as_json {
        Ok(json_body)
    } else {
        Ok(report.render())
    }
}

fn cmd_ranking_quality(fixtures: &std::path::Path, as_json: bool) -> Result<String, String> {
    let report = kanithanj_core::select::ranking_quality::run_dir(fixtures)?;
    let body = if as_json {
        let mut s = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        s.push('\n');
        s
    } else {
        report.render()
    };
    if report.ok() {
        Ok(body)
    } else {
        Err(body.trim_end().to_string())
    }
}

/// Run one CLI invocation. Returns stdout text, or the error that ends the process.
pub fn run(args: &[&str]) -> Result<String, String> {
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        // Help and version are answers, not failures: exit 0.
        Err(e) if matches!(e.kind(), clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion) => {
            return Ok(e.to_string());
        }
        Err(e) => return Err(e.to_string()),
    };
    let home_explicit = cli.home.is_some() || std::env::var_os("KANITHANJ_HOME").is_some();
    let home = cli.home.unwrap_or_else(default_home);
    let now_arg = cli.now.clone();
    let now = cli.now.unwrap_or_else(|| Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
    let open = |run: &str| {
        refuse_sample_on_default_home(run, home_explicit)?;
        Ctx::open(&home, &now, run)
    };
    let mut c = match &cli.cmd {
        Cmd::SampleRun { run, fixtures } => {
            refuse_sample_on_default_home(run, home_explicit)?;
            return cmd_sample_run(&home, &now, run, fixtures);
        }
        Cmd::Serve { a2a: Some(addr), fixtures: Some(f), allow, .. } => {
            let mut a = a2a::A2a::new(&home, f, &now, allow)?;
            a2a::serve_a2a(&mut a, addr, None, |x| eprintln!("A2A on http://{x}/ (card at /.well-known/agent.json)"))?;
            return Ok(String::new());
        }
        Cmd::Serve { agui: Some(addr), .. } => {
            agui::serve_agui(&home, addr, None, |a| eprintln!("AG-UI SSE on http://{a}/runs/<run_id>"))?;
            return Ok(String::new());
        }
        Cmd::Serve { loop_cmds: true, .. } => {
            serve_loop(&home, now_arg.as_deref(), std::io::stdin().lock(), std::io::stdout().lock())?;
            return Ok(String::new());
        }
        Cmd::Serve { scenario, .. } => {
            let sc = read_json(scenario.as_deref().ok_or("--scenario or --agui required")?)?;
            let stdin = std::io::stdin();
            serve(&sc, stdin.lock(), std::io::stdout().lock())?;
            return Ok(String::new());
        }
        Cmd::Finder { fixtures, json, out, live, postings } => {
            return cmd_finder(fixtures, *json, out.as_deref(), *live, postings.as_deref())
        }
        Cmd::RankingQuality { fixtures, json } => return cmd_ranking_quality(fixtures, *json),
        Cmd::Validate { file, actions } => return cmd_validate(file, *actions),
        Cmd::Acp { allow } => {
            acp::acp_loop(&home, allow, std::io::stdin().lock(), std::io::stdout().lock())?;
            return Ok(String::new());
        }
        Cmd::Mcp { allow } => {
            let a = mcp::allow_set(allow)?;
            mcp::mcp_loop(&home, &a, std::io::stdin().lock(), std::io::stdout().lock())?;
            return Ok(String::new());
        }
        Cmd::Followups { due_by } => return cmd_followups(&home, due_by.as_deref()),
        Cmd::Dedupe { company, role, ledger, confirmations, evergreen, force, skip_dedupe, reason } => {
            return cmd_dedupe(
                &DedupeCheck {
                    home: &home,
                    now: &now,
                    company,
                    role,
                    evergreen: *evergreen,
                    force: *force,
                    reason: reason.as_deref(),
                },
                ledger.as_deref(),
                confirmations.as_deref(),
                *skip_dedupe,
            );
        }
        Cmd::Answers { form, cv, out } => return answers::write_answers(form, cv, out),
        Cmd::Pack { submit_ready: true, form, cv, out, .. } => {
            return answers::write_sheet(
                form.as_deref().ok_or("pack: --form is required")?,
                cv.as_deref(),
                out.as_deref().ok_or("pack: --out is required")?,
            );
        }
        Cmd::Check { url, posting, form, out } => {
            return check::write_evidence(url, posting.as_deref(), form.as_deref(), out);
        }
        Cmd::Extract { file, schema, provider } => return cmd_extract(file, schema, provider),
        Cmd::Cv { cv } => match cv {
            CvCmd::Choose { pdf } => {
                // The chosen date is the user's local day unless --now pins it.
                let t = now_arg.clone().unwrap_or_else(|| chrono::Local::now().to_rfc3339());
                return cv_choose::choose(&home, pdf, &t);
            }
            CvCmd::Build { data, template, output, w, fit, focus } => {
                return if *fit {
                    cv::cmd_build_fit(data, template, output, w, focus)
                } else {
                    cv::cmd_build(data, template, output, w)
                };
            }
            CvCmd::Release { data, out, template, w } => return cv::cmd_release(data, out, template, w),
            CvCmd::PackCheck { pdf, out } => {
                let b = std::fs::read(pdf).map_err(|e| format!("{}: {e}", pdf.display()))?;
                return cv_stale::pack_cv_check(&b, out).map(|v| format!("pack cv ok: release v{v}\n"));
            }
            CvCmd::StaleReport { source, out, roots, digits_file, strict } => {
                return cv_stale::cmd_stale_report(source, out, roots, digits_file.as_deref(), *strict)
            }
            CvCmd::Project { source, out, allowlist } => {
                return cv_project::cmd_project(source, out, allowlist.as_deref())
            }
            CvCmd::CheckPublic { file, allowlist, no_known_values } => {
                return cv_project::cmd_check_public(file, allowlist.as_deref(), *no_known_values)
            }
            CvCmd::Verify { pdf, data, template, report, w } => {
                cv::cmd_verify(pdf, data, template, report, w)?;
                return Ok(format!("verify: {}\n", report.display()));
            }
        },
        Cmd::Metrics { config, private, outcomes, traces, json } => {
            let sc = load_scorer(config, private)?;
            let e = eval_outcomes(&sc, &read_json(outcomes)?, &now)?;
            let t = traces.as_deref().map(read_json).transpose()?;
            let r = kanithanj_core::select::metrics::metrics(&e, t.as_ref());
            if *json {
                return serde_json::to_string_pretty(&r).map(|x| x + "\n").map_err(|e| e.to_string());
            }
            let mut o = String::new();
            for x in r["metrics"].as_array().into_iter().flatten() {
                let val = x["value"].as_f64().map_or("n/a".to_string(), |v| format!("{v:.3}"));
                let flag = if x["insufficient_data"] == true { "  insufficient data (n < 10)" } else { "" };
                let _ = writeln!(
                    o,
                    "{:<30} {val:>8}  n={}{flag}  [{}]",
                    x["name"].as_str().unwrap_or("?"),
                    x["n"],
                    x["basis"].as_str().unwrap_or("")
                );
            }
            return Ok(o);
        }
        Cmd::OutcomesMigrate { input, output } => {
            let v = read_json(input)?;
            let rows: Vec<Value> =
                v.as_array().ok_or("outcomes: array expected")?.iter().map(migrate_outcome).collect();
            let unknown = |k: &str| rows.iter().filter(|r| r[k]["value"].is_null()).count();
            let msg = format!(
                "{} rows -> kanithanj.outcome/2; unknown: location {}, stage {}, posting_text {}\n",
                rows.len(),
                unknown("location"),
                unknown("stage"),
                unknown("posting_text")
            );
            let text = serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?;
            std::fs::write(output, text + "\n").map_err(|e| format!("{}: {e}", output.display()))?;
            return Ok(msg);
        }
        Cmd::SelectEval { config, private, outcomes } => {
            let sc = load_scorer(config, private)?;
            let e = eval_outcomes(&sc, &read_json(outcomes)?, &now)?;
            return serde_json::to_string_pretty(&e).map(|x| x + "\n").map_err(|e| e.to_string());
        }
        Cmd::Score { config, private, postings, general } => {
            return cmd_score(&now, config, private, postings, general.as_deref());
        }
        Cmd::Sweep { run, .. }
        | Cmd::Select { run, .. }
        | Cmd::Ingest { run, .. }
        | Cmd::Today { run, .. }
        | Cmd::Approve { run, .. }
        | Cmd::Confirm { run, .. }
        | Cmd::Steer { run, .. }
        | Cmd::Status { run }
        | Cmd::Why { run, .. }
        | Cmd::Apply { run } => open(run)?,
        Cmd::Pack { run, .. } => open(run.as_deref().ok_or("pack: --run is required")?)?,
    };
    c.claims = match &cli.cmd {
        Cmd::Approve { claims, .. } | Cmd::Pack { claims, .. } | Cmd::Why { claims, .. } => claims.clone(),
        _ => None,
    };
    match &cli.cmd {
        Cmd::Sweep { sources, .. } => cmd_sweep(&mut c, sources)?,
        Cmd::Select { config, private, top, general, .. } => {
            cmd_select(&mut c, config, private, *top, general.as_deref())?
        }
        Cmd::Ingest { pull, source_rank, url, firm, evidence_dir, html, .. } => match (pull, url) {
            (Some(pull), None) => cmd_ingest(&mut c, pull, source_rank.as_deref())?,
            (None, Some(url)) => cmd_ingest_scrape(
                &mut c,
                url,
                firm.as_deref(),
                evidence_dir.as_ref().ok_or("ingest: --evidence-dir is required with --url")?,
                html.as_deref(),
            )?,
            _ => return Err("ingest: pass --pull and --source-rank, or --url and --evidence-dir".into()),
        },
        Cmd::Today { .. } => dispatch_today(&mut c, &cli.cmd)?,
        Cmd::Approve { id, .. } => cmd_approve(&mut c, id)?,
        Cmd::Pack { ledger, confirmations, force, skip_dedupe, reason, .. } => {
            cmd_pack(&mut c, ledger.as_deref(), confirmations.as_deref(), *force, *skip_dedupe, reason.as_deref())?
        }
        Cmd::Confirm { not_yet, followup_days, .. } => cmd_confirm(&mut c, *not_yet, *followup_days)?,
        Cmd::Steer { note, target, .. } => cmd_steer(&mut c, note, target)?,
        Cmd::Status { .. } => cmd_status(&mut c)?,
        Cmd::Why { .. } => dispatch_why(&mut c, &cli.cmd)?,
        Cmd::Apply { .. } => cmd_apply(&mut c)?,
        Cmd::SampleRun { .. }
        | Cmd::Serve { .. }
        | Cmd::Followups { .. }
        | Cmd::Answers { .. }
        | Cmd::Check { .. }
        | Cmd::SelectEval { .. }
        | Cmd::Score { .. }
        | Cmd::Validate { .. }
        | Cmd::Extract { .. }
        | Cmd::OutcomesMigrate { .. }
        | Cmd::Metrics { .. }
        | Cmd::RankingQuality { .. }
        | Cmd::Finder { .. }
        | Cmd::Mcp { .. }
        | Cmd::Acp { .. }
        | Cmd::Cv { .. }
        | Cmd::Dedupe { .. } => {
            unreachable!("handled above")
        }
    }
    Ok(c.out)
}

/// One served line: events out (one JSON per line), or `{"error", "op"}`; never ends the service on a bad line.
fn serve_line(s: &mut Session, items: &[Value], next: &mut usize, line: &str) -> Result<Vec<Value>, Value> {
    let v: Value = serde_json::from_str(line).map_err(|e| json!({"error": format!("bad json: {e}")}))?;
    let op = v["op"].as_str().unwrap_or_default().to_string();
    let err = |e: String| json!({"error": e, "op": op});
    match op.as_str() {
        "replay" => {
            let mut out = vec![];
            while *next < items.len() {
                out.extend(s.step_item(&items[*next]).map_err(err)?);
                *next += 1;
            }
            Ok(out)
        }
        "step" => {
            let item = items.get(*next).ok_or_else(|| err("no more items".into()))?;
            let out = s.step_item(item).map_err(err)?;
            *next += 1;
            Ok(out)
        }
        "act" => s.act(&v["action"], v["t"].as_f64()).map_err(err),
        "status" => {
            let r = s.run();
            let st = json!({"run": r.id, "step": r.step, "status": r.status, "events": s.events().len()});
            Ok(vec![json!({ "status": st })])
        }
        other => Err(json!({"error": format!("unknown op {other}"), "op": other})),
    }
}

/// Serve a scenario session over JSON lines until EOF or `{"op":"quit"}`. Views and adapters subscribe to this.
pub fn serve<R: BufRead, W: Write>(scenario: &Value, input: R, mut out: W) -> Result<(), String> {
    let mut s = Session::from_scenario(scenario)?;
    let items = scenario["items"].as_array().cloned().ok_or("scenario: items[] missing")?;
    let mut next = 0;
    let put = |v: &Value, out: &mut W| -> Result<(), String> {
        writeln!(out, "{v}").and_then(|_| out.flush()).map_err(|e| e.to_string())
    };
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if serde_json::from_str::<Value>(&line).ok().and_then(|v| v["op"].as_str().map(|o| o == "quit")) == Some(true) {
            put(&json!({"bye": true}), &mut out)?;
            return Ok(());
        }
        match serve_line(&mut s, &items, &mut next, &line) {
            Ok(evs) => evs.iter().try_for_each(|e| put(e, &mut out))?,
            Err(e) => put(&e, &mut out)?,
        }
    }
    Ok(())
}

/// Loop commands `serve --loop` accepts. Read-only or human-confirmed steps only; none of them submits anything.
pub const LOOP_OPS: &[&str] =
    &["today", "approve", "why", "prepare", "pack", "apply", "submitted", "confirm", "followups", "status", "steer"];

/// Serve the R1 loop commands over JSON lines until EOF or `{"op":"quit"}`.
/// Each `{"op":"cmd","args":[..]}` runs one command against `home` (events go to the run log as usual)
/// and answers `{"ok": stdout}` or `{"error", "op"}`. A bad line never ends the service.
pub fn serve_loop<R: BufRead, W: Write>(home: &Path, now: Option<&str>, input: R, mut out: W) -> Result<(), String> {
    let put = |v: &Value, out: &mut W| -> Result<(), String> {
        writeln!(out, "{v}").and_then(|_| out.flush()).map_err(|e| e.to_string())
    };
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                put(&json!({"error": format!("bad json: {e}")}), &mut out)?;
                continue;
            }
        };
        let op = v["op"].as_str().unwrap_or_default();
        let reply = match op {
            "quit" => {
                put(&json!({"bye": true}), &mut out)?;
                return Ok(());
            }
            "cmd" => loop_cmd(home, now, &v["args"]),
            other => Err(format!("unknown op {other}")),
        };
        match reply {
            Ok(text) => put(&json!({ "ok": text }), &mut out)?,
            Err(e) => put(&json!({"error": e, "op": op}), &mut out)?,
        }
    }
    Ok(())
}

fn loop_cmd(home: &Path, now: Option<&str>, args: &Value) -> Result<String, String> {
    let args: Vec<&str> = args
        .as_array()
        .ok_or("args: array of strings expected")?
        .iter()
        .map(|a| a.as_str().ok_or("args: array of strings expected"))
        .collect::<Result<_, _>>()?;
    let name = *args.first().ok_or("args: empty")?;
    if !LOOP_OPS.contains(&name) {
        return Err(format!("not a loop command: {name}"));
    }
    if args.iter().any(|a| *a == "--home" || *a == "--now") {
        return Err("--home and --now are set by the service".into());
    }
    let h = home.to_str().ok_or("home: not utf-8")?;
    let mut a = vec!["kanithanj", "--home", h];
    if let Some(n) = now {
        a.extend(["--now", n]);
    }
    a.extend(args);
    run(&a)
}
