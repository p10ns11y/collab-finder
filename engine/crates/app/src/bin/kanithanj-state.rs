//! kanithanj-state: drive and inspect persisted statecharts in a local SQLite file.
//!   kanithanj-state <db> show
//!   kanithanj-state <db> send <instance> <chart> <EVENT> [guard=true ...]
//!   kanithanj-state <db> check          (snapshot == replay for every instance)
//!   kanithanj-state <db> drive <n>      (cycle synthetic events; used by the kill -9 test)
//!   kanithanj-state <db> import-linkedin <export-dir> | import-github <repos.json> | import-cv <CLAIMS.md>
//!   kanithanj-state <db> profile | export | claim <id> <EVENT> | correct <id> <value> | pref <key> <value>
//!   kanithanj-state <db> first-run <EVENT>   (guards read from the database)
//!   kanithanj-state <db> ingest-postings <file>  (JSON lines {url,source,company,title,location,description}
//!                                                or a pull file {"roles":[{co,ats,title,loc,url,desc}]})
//!   kanithanj-state <db> import-checks <posting_check.json> | close-missing <source> <urls-file> | postings
//!   kanithanj-state <db> today [YYYY-MM-DD] [filters-json] [n] | today-last   (Today list, persisted as shown)
//!   kanithanj-state <db> call <operation> [args-json] | ops   (the shared operation table, kanithanj.cli/v1 envelope)
//!   kanithanj-state <db> agui <operation> [args-json] [run-id] (AG-UI events, one per line)
//!   kanithanj-state - parse <jsonl>             (no db: parse {title,description} lines, one JSON line out each)
//! Never submits anything; it only moves chart state.
use kanithanj_app::{bundled, store::Store, CHARTS};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

fn open(db: &str) -> Result<Store, String> {
    let charts = CHARTS.iter().map(|(id, _)| bundled(id)).collect::<Result<Vec<_>, _>>()?;
    Store::open(Path::new(db), "laptop-1", charts)
}

const CYCLE: [&str; 12] = [
    "CMD.KEY",
    "CMD.PLAN",
    "PLAN.READY",
    "CHECK.DONE",
    "READBACK.YES",
    "CMD.APPLIED",
    "NAV.OPEN",
    "NAV.PACK",
    "HELP",
    "HELP.CLOSE",
    "NAV.BACK",
    "NAV.BACK",
];

fn arg(args: &[String], i: usize) -> Result<&str, String> {
    args.get(i).map(String::as_str).ok_or_else(|| format!("missing argument {i}"))
}

fn rows(path: &str) -> Result<Vec<serde_json::Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(a) = v.as_array() {
            return Ok(a.clone());
        }
        if let Some(a) = v["roles"].as_array() {
            return Ok(a
                .iter()
                .map(|r| {
                    json!({"url": r["url"], "source": format!("ats:{}", r["ats"].as_str().unwrap_or("unknown")),
                    "company": r["co"], "title": r["title"], "location": r["loc"], "description": r["desc"]})
                })
                .collect());
        }
    }
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(|e| e.to_string())).collect()
}

fn s<'a>(v: &'a serde_json::Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn run(args: &[String]) -> Result<String, String> {
    if args.first().map(String::as_str) == Some("-") && args.get(1).map(String::as_str) == Some("parse") {
        let mut o = String::new();
        for r in rows(arg(args, 2)?)? {
            let p = kanithanj_app::posting::parse(s(&r, "title"), s(&r, "description"));
            o += &json!({"url": r["url"], "parsed": p}).to_string();
            o.push('\n');
        }
        return Ok(o);
    }
    let db = args.first().ok_or("usage: kanithanj-state <db> <show|send|check|drive>")?;
    let mut st = open(db)?;
    let out = match args.get(1).map(String::as_str) {
        Some("show") => {
            let mut o = format!("schema v{}  clean_shutdown_before_open={}\n", st.schema_version()?, st.was_clean());
            for (id, chart, seq, s) in st.instances()? {
                o += &format!("{id:<14} {chart:<6} seq={seq:<5} {}\n", s.value.join("  "));
                for (k, v) in &s.history {
                    o += &format!("{:<14} history {k} -> {}\n", "", v.join(", "));
                }
            }
            o
        }
        Some("send") => {
            let (inst, chart, ev) = match &args[2..] {
                [a, b, c, ..] => (a, b, c),
                _ => return Err("send <instance> <chart> <EVENT> [guard=true ...]".into()),
            };
            let g: BTreeMap<String, bool> =
                args[5..].iter().filter_map(|x| x.split_once('=').map(|(k, v)| (k.to_string(), v == "true"))).collect();
            st.ensure(inst, chart, json!({}))?;
            match st.send(inst, ev, json!({}), &mut |n| g.get(n).copied().unwrap_or(false))? {
                Some(s) => format!("{} -> {}\n", s.before.join("  "), s.after.value.join("  ")),
                None => format!("{ev}: not handled in this state (nothing saved)\n"),
            }
        }
        Some("check") => {
            let mut o = String::new();
            for (id, _, seq, s) in st.instances()? {
                let r = st.replay(&id)?;
                if r != s {
                    return Err(format!("{id}: snapshot differs from replay at seq {seq}"));
                }
                o += &format!("{id} ok seq={seq}\n");
            }
            o
        }
        Some("drive") => {
            let n: usize = args.get(2).and_then(|x| x.parse().ok()).unwrap_or(100);
            st.ensure("app", "app", json!({}))?;
            st.send("app", "BOOT", json!({}), &mut |_| true)?;
            st.send("app", "FIRST_RUN.DONE", json!({}), &mut |_| true)?;
            for i in 0..n {
                let ev = CYCLE[i % CYCLE.len()];
                st.send("app", ev, json!({ "tick": i }), &mut |g| g != "needsReadback" || i.is_multiple_of(2))?;
                st.save_draft("cmdline", Some("app"), &format!(":steer synthetic {i}"))?;
            }
            format!("drove {n}\n")
        }
        Some("import-linkedin") => format!("{} claims added\n", st.import_linkedin(Path::new(arg(args, 2)?))?),
        Some("import-github") => format!("{} claims added\n", st.import_github(Path::new(arg(args, 2)?))?),
        Some("import-cv") => format!("{} claims added\n", st.import_cv(Path::new(arg(args, 2)?))?),
        Some("profile") => serde_json::to_string_pretty(&st.profile_view()?).map_err(|e| e.to_string())? + "\n",
        Some("export") => serde_json::to_string_pretty(&st.export_verified()?).map_err(|e| e.to_string())? + "\n",
        Some("claim") => match st.claim_event(arg(args, 2)?, arg(args, 3)?)? {
            Some(s) => format!("{s}\n"),
            None => return Err(format!("{} not allowed for {}", arg(args, 3)?, arg(args, 2)?)),
        },
        Some("correct") => format!("{}\n", st.correct(arg(args, 2)?, arg(args, 3)?)?),
        Some("pref") => {
            st.set_pref(arg(args, 2)?, arg(args, 3)?)?;
            "ok\n".into()
        }
        Some("first-run") => {
            let g = st.first_run_guards()?;
            st.ensure("first_run", "first_run", json!({}))?;
            match st.send("first_run", arg(args, 2)?, json!({}), &mut |n| g.get(n).copied().unwrap_or(false))? {
                Some(s) => format!("{}\n", s.after.value.join("  ")),
                None => return Err(format!("{} not allowed now (guards: {g:?})", arg(args, 2)?)),
            }
        }
        Some("ingest-postings") => {
            let (mut new, mut merged) = (0, 0);
            for r in rows(arg(args, 2)?)? {
                let p = kanithanj_app::postings::Incoming {
                    url: s(&r, "url"), source: s(&r, "source"), company: s(&r, "company"),
                    title: s(&r, "title"), location: s(&r, "location"), description: s(&r, "description"),
                };
                if p.url.is_empty() {
                    continue;
                }
                let (id, m) = st.ingest_posting(&p)?;
                if m { merged += 1 } else { new += 1 }
                let posted = s(&r, "posted_at");
                if !posted.is_empty() {
                    st.set_posted(id, posted)?;
                }
            }
            format!("{new} new, {merged} merged into existing postings\n")
        }
        Some("import-checks") => {
            let mut n = BTreeMap::<String, usize>::new();
            for r in rows(arg(args, 2)?)? {
                // Count what each check found, and how many postings end up closed; unmatched URLs are reported.
                match st.record_check(s(&r, "url"), s(&r, "status"), s(&r, "evidence"))? {
                    Some(posting) => {
                        *n.entry(format!("check:{}", s(&r, "status"))).or_default() += 1;
                        *n.entry(format!("posting:{posting}")).or_default() += 1;
                    }
                    None => *n.entry("no matching posting".into()).or_default() += 1,
                }
            }
            format!("{n:?}\n")
        }
        Some("close-missing") => {
            let urls: Vec<String> = std::fs::read_to_string(arg(args, 3)?).map_err(|e| e.to_string())?.lines().map(str::to_string).collect();
            format!("{} closed\n", st.close_missing(arg(args, 2)?, &urls)?)
        }
        Some("today") => {
            let day = args.get(2).cloned().unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());
            let f: kanithanj_app::today::Filters = match args.get(3) {
                Some(j) => serde_json::from_str(j).map_err(|e| format!("filters: {e}"))?,
                None => Default::default(),
            };
            let n: usize = match args.get(4) {
                Some(x) => x.parse().map_err(|_| format!("n must be a positive whole number, got {x:?}"))?,
                None => 20,
            };
            envelope("today", st.build_today(&f, n, &day)?)
        }
        Some("today-last") => envelope("today-last", json!(st.last_today()?)),
        Some("match") => {
            let id: i64 = arg(args, 2)?.parse().map_err(|_| "match <posting-id>".to_string())?;
            envelope("match", st.match_one(id)?)
        }
        Some("filters") => envelope("filters", json!(kanithanj_app::today::Filters::default())),
        // The shared operation table (same dispatch as kanithanj-mcp and kanithanj-acp).
        Some("call") => {
            let op = arg(args, 2)?;
            let a: serde_json::Value = match args.get(3) {
                Some(j) => serde_json::from_str(j).map_err(|e| format!("arguments: {e}"))?,
                None => json!({}),
            };
            envelope(op, kanithanj_app::api::call(&mut st, op, &a)?)
        }
        Some("ops") => envelope("ops", kanithanj_app::api::describe()),
        // AG-UI events for one operation, one JSON event per line (exit 1 if the run errored).
        Some("agui") => {
            let a: serde_json::Value = match args.get(3) {
                Some(j) => serde_json::from_str(j).map_err(|e| format!("arguments: {e}"))?,
                None => json!({}),
            };
            let (r, ev) = kanithanj_app::api::call_events(&mut st, arg(args, 2)?, &a, args.get(4).map_or("run", String::as_str));
            let out: String = ev.iter().map(|e| format!("{e}\n")).collect();
            if r.is_err() {
                print!("{out}");
                st.close()?;
                std::process::exit(1);
            }
            out
        }
        Some("postings") => serde_json::to_string_pretty(&st.postings()?).map_err(|e| e.to_string())? + "\n",
        _ => return Err("usage: kanithanj-state <db> <show|send|check|drive|import-linkedin|import-github|import-cv|profile|export|claim|correct|pref|first-run|ingest-postings|import-checks|close-missing|postings|today|today-last|match|filters|call|ops|agui>".into()),
    };
    st.close()?;
    Ok(out)
}

/// Versioned output schema for the machine-facing commands: contract/schemas/cli-*.schema.json.
pub const CLI_SCHEMA: &str = "kanithanj.cli/v1";
const JSON_COMMANDS: [&str; 6] = ["today", "today-last", "match", "filters", "call", "ops"];

fn envelope(command: &str, data: serde_json::Value) -> String {
    json!({"schema": CLI_SCHEMA, "command": command, "ok": true, "data": data}).to_string() + "\n"
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(o) => print!("{o}"),
        Err(e) => {
            if let Some(c) = args.get(1).filter(|c| JSON_COMMANDS.contains(&c.as_str())) {
                let c = if c == "call" { args.get(2).unwrap_or(c) } else { c };
                println!("{}", json!({"schema": CLI_SCHEMA, "command": c, "ok": false, "error": e}));
            }
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
