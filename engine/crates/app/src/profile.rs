//! Profile graph (session 2): every fact is a claim with evidence. Imports enter as `check`; only you
//! move a claim to `verified` or `rejected`. Corrections add a new claim and supersede the old one.
//! Sources here: the LinkedIn official export (Positions.csv, Skills.csv), GitHub public repos JSON (primary
//! language, topics, and manifests such as package.json / Cargo.toml / pyproject.toml / go.mod when the repo
//! object carries them under `manifests`), and a sourced CV claims table (CLAIMS.md). Every fact enters as check.
use crate::store::{e, now, Store};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// Minimum for leaving first run: one role with title, company and start verified, plus this many verified skills.
pub const MIN_VERIFIED_SKILLS: usize = 5;

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// "Oct 2021" -> "2021-10", "2021" -> "2021", "" -> "" (open-ended).
pub fn month(s: &str) -> Result<String, String> {
    const M: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let s = s.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    let year = |y: &str| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit());
    match parts.as_slice() {
        [y] if year(y) => Ok((*y).to_string()),
        [m, y] if year(y) => {
            let lm = m.to_lowercase();
            let i = M.iter().position(|x| lm.starts_with(x)).ok_or_else(|| format!("unknown month in {s:?}"))?;
            Ok(format!("{y}-{:02}", i + 1))
        }
        _ => Err(format!("unreadable date {s:?}")),
    }
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// id, subject, predicate, value, status, kind, tier
type ClaimRow = (String, String, String, String, String, String, Option<String>);

struct NewClaim {
    subject: String,
    predicate: String,
    value: String,
    kind: &'static str,
    tier: Option<&'static str>,
    locator: String,
    quote: String,
}

/// One row of a `| # | Claim | Source |` table: (number, claim, source). Header and rule rows are skipped.
pub fn cv_row(line: &str) -> Option<(u32, &str, &str)> {
    let cells: Vec<&str> = line.trim().strip_prefix('|')?.strip_suffix('|')?.split('|').map(str::trim).collect();
    let [n, claim, source @ ..] = cells.as_slice() else { return None };
    let n: u32 = n.parse().ok()?;
    (!claim.is_empty()).then_some((n, *claim, source.first().copied().unwrap_or("")))
}

/// Dependency names (as written in manifests) that name a known skill.
const DEPS: &[(&str, &str)] = &[
    ("vue", "Vue"),
    ("nuxt", "Vue"),
    ("react", "React"),
    ("react-dom", "React"),
    ("next", "Next.js"),
    ("svelte", "Svelte"),
    ("@sveltejs/kit", "Svelte"),
    ("typescript", "TypeScript"),
    ("xstate", "XState"),
    ("graphql", "GraphQL"),
    ("pg", "PostgreSQL"),
    ("postgres", "PostgreSQL"),
    ("psycopg", "PostgreSQL"),
    ("psycopg2", "PostgreSQL"),
    ("tokio-postgres", "PostgreSQL"),
    ("redis", "Redis"),
    ("ioredis", "Redis"),
    ("kafkajs", "Kafka"),
    ("rdkafka", "Kafka"),
    ("three", "WebGL"),
    ("tailwindcss", "CSS"),
    ("sass", "CSS"),
    ("vitest", "Testing"),
    ("jest", "Testing"),
    ("mocha", "Testing"),
    ("@playwright/test", "Testing"),
    ("playwright", "Testing"),
    ("pytest", "Testing"),
    ("@modelcontextprotocol/sdk", "MCP"),
    ("mcp", "MCP"),
    ("rmcp", "MCP"),
    ("openai", "LLM"),
    ("@anthropic-ai/sdk", "LLM"),
    ("anthropic", "LLM"),
    ("langchain", "LLM"),
    ("ai", "LLM"),
    ("torch", "Machine learning"),
    ("scikit-learn", "Machine learning"),
    ("tensorflow", "Machine learning"),
    ("rusqlite", "SQL"),
    ("sqlx", "SQL"),
    ("sqlite3", "SQL"),
    ("better-sqlite3", "SQL"),
];

fn dep_skill(name: &str) -> Option<&'static str> {
    let n = name.trim().trim_matches('"').to_lowercase();
    DEPS.iter().find(|(d, _)| *d == n).map(|(_, s)| *s)
}

/// Skills a manifest file proves, each with a short reason (the dependency or file that shows it).
pub fn manifest_skills(file: &str, text: &str) -> Vec<(&'static str, String)> {
    let base = file.rsplit('/').next().unwrap_or(file);
    let mut out: Vec<(&'static str, String)> = vec![];
    let mut push = |s: &'static str, why: String| {
        if !out.iter().any(|(x, _)| *x == s) {
            out.push((s, why));
        }
    };
    let mut deps: Vec<String> = vec![];
    match base {
        "package.json" => {
            push("Node.js", "package.json".into());
            push("JavaScript", "package.json".into());
            if let Ok(v) = serde_json::from_str::<Value>(text) {
                for k in ["dependencies", "devDependencies", "peerDependencies"] {
                    deps.extend(v[k].as_object().into_iter().flatten().map(|(d, _)| d.clone()));
                }
            }
        }
        "Cargo.toml" => {
            push("Rust", "Cargo.toml".into());
            deps.extend(toml_deps(text));
        }
        "pyproject.toml" | "requirements.txt" | "setup.py" | "Pipfile" => {
            push("Python", base.into());
            if base == "requirements.txt" {
                deps.extend(
                    text.lines().map(|l| l.split(|c: char| "=<>~![; #".contains(c)).next().unwrap_or("").to_string()),
                );
            } else {
                // dependency names in quotes: "openai>=1", "torch"
                deps.extend(
                    text.split('"')
                        .skip(1)
                        .step_by(2)
                        .map(|d| d.split(|c: char| "=<>~![; ".contains(c)).next().unwrap_or("").to_string()),
                );
                deps.extend(toml_deps(text));
            }
        }
        "go.mod" => {
            push("Go", "go.mod".into());
            deps.extend(
                text.lines()
                    .filter_map(|l| l.split_whitespace().next())
                    .map(|m| m.rsplit('/').next().unwrap_or(m).to_string()),
            );
        }
        "Gemfile" => push("Ruby", "Gemfile".into()),
        "mix.exs" => push("Elixir", "mix.exs".into()),
        "build.gradle" | "build.gradle.kts" | "pom.xml" => {
            push(if base.ends_with(".kts") { "Kotlin" } else { "Java" }, base.into())
        }
        "Package.swift" => push("Swift", "Package.swift".into()),
        "Dockerfile" | "docker-compose.yml" | "compose.yaml" => push("Docker", base.into()),
        _ if file.starts_with(".github/workflows/") => push("CI/CD", file.into()),
        _ => {}
    }
    for d in deps {
        if let Some(s) = dep_skill(&d) {
            push(s, format!("{base} depends on {}", d.trim()));
        }
    }
    out
}

/// Dependency keys of the `[dependencies]`-like tables of a TOML file (`name = ...` lines).
fn toml_deps(text: &str) -> Vec<String> {
    let mut on = false;
    let mut out = vec![];
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            on = l.contains("dependencies");
            continue;
        }
        if on {
            if let Some((k, _)) = l.split_once('=') {
                out.push(k.trim().to_string());
            }
        }
    }
    out
}

/// Skills a GitHub topic names (`reactjs`, `typescript`, `ai-agents`): hyphens read as spaces.
pub fn topic_skills(topic: &str) -> Vec<&'static str> {
    let t = topic.replace('-', " ");
    let mut out = crate::matching::skills_in(&t);
    for (k, s) in [("reactjs", "React"), ("nextjs", "Next.js"), ("nodejs", "Node.js"), ("vuejs", "Vue")] {
        if t.split_whitespace().any(|w| w == k) && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

impl Store {
    fn add_source(&mut self, id: &str, kind: &str, digest: &str) -> Result<bool, String> {
        let n = self
            .conn
            .execute(
                "INSERT OR IGNORE INTO source(id,kind,sha256,added_at) VALUES(?1,?2,?3,?4)",
                params![id, kind, digest, now()],
            )
            .map_err(e)?;
        Ok(n == 1)
    }

    /// Insert claims (idempotent by id) and move each new one missing -> check through its chart.
    fn add_claims(&mut self, source: &str, rule: &str, claims: Vec<NewClaim>) -> Result<usize, String> {
        let mut added = 0;
        for c in claims {
            let id = format!("{}:{}", c.subject, c.predicate);
            let n = self
                .conn
                .execute(
                    "INSERT OR IGNORE INTO claim(id,subject,predicate,value,status,updated_at,kind,tier) VALUES(?1,?2,?3,?4,'missing',?5,?6,?7)",
                    params![id, c.subject, c.predicate, c.value, now(), c.kind, c.tier],
                )
                .map_err(e)?;
            if n == 0 {
                // Resume a claim left in `missing` by an interrupted import; anything else is never touched
                // (rejected and superseded stay final).
                let st: String =
                    self.conn.query_row("SELECT status FROM claim WHERE id=?1", [&id], |r| r.get(0)).map_err(e)?;
                if st != "missing" {
                    continue;
                }
                if self.evidence_count(&id)? > 0 {
                    self.ensure(&format!("claim:{id}"), "claim", json!({}))?;
                    self.claim_event(&id, "EVIDENCE.ADDED")?;
                    added += 1;
                    continue;
                }
            }
            self.conn
                .execute(
                    "INSERT INTO evidence(claim_id,source_id,locator,quote,rule) VALUES(?1,?2,?3,?4,?5)",
                    params![id, source, c.locator, c.quote, rule],
                )
                .map_err(e)?;
            self.ensure(&format!("claim:{id}"), "claim", json!({}))?;
            self.claim_event(&id, "EVIDENCE.ADDED")?;
            added += 1;
        }
        Ok(added)
    }

    /// Import a LinkedIn official export folder (Positions.csv, Skills.csv). Re-importing the same files is a no-op.
    pub fn import_linkedin(&mut self, dir: &Path) -> Result<usize, String> {
        let pos = std::fs::read_to_string(dir.join("Positions.csv")).map_err(|x| format!("Positions.csv: {x}"))?;
        let skills = std::fs::read_to_string(dir.join("Skills.csv")).unwrap_or_default();
        let digest = sha(format!("{pos}\u{0}{skills}").as_bytes());
        let src = format!("linkedin:{}", &digest[..12]);
        // Always walk the claims: existing ones are skipped, so re-import is a no-op, and a claim left
        // in `missing` by an interrupted import is resumed (see `add_claims`).
        self.add_source(&src, "linkedin", &digest)?;
        let mut claims = vec![];
        for (row, r) in crate::csv::records(&pos) {
            let get = |k: &str| r.get(k).cloned().unwrap_or_default();
            let (company, title, start, end) =
                (get("Company Name"), get("Title"), month(&get("Started On"))?, month(&get("Finished On"))?);
            if company.is_empty() || title.is_empty() {
                continue;
            }
            let subject = format!("role:{}:{}:{}", slug(&company), slug(&title), start);
            let fin = get("Finished On");
            let quote = format!(
                "{company}, {title}, {} to {}",
                get("Started On"),
                if fin.trim().is_empty() { "present" } else { fin.trim() }
            );
            let loc = format!("Positions.csv row {row}");
            for (p, v) in
                [("company", company.clone()), ("title", title.clone()), ("start", start.clone()), ("end", end.clone())]
            {
                claims.push(NewClaim {
                    subject: subject.clone(),
                    predicate: p.into(),
                    value: v,
                    kind: "role",
                    tier: None,
                    locator: loc.clone(),
                    quote: quote.clone(),
                });
            }
        }
        for (row, r) in crate::csv::records(&skills) {
            let name = r.get("Name").cloned().unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            claims.push(NewClaim {
                subject: format!("skill:{}", slug(&name)),
                predicate: "declared".into(),
                value: name.trim().to_string(),
                kind: "skill",
                tier: Some("declared"),
                locator: format!("Skills.csv row {row}"),
                quote: name.clone(),
            });
        }
        self.add_claims(&src, "linkedin-csv/1", claims)
    }

    /// Import a GitHub `users/<name>/repos` JSON array. Forks and archived repos are skipped.
    pub fn import_github(&mut self, file: &Path) -> Result<usize, String> {
        let raw = std::fs::read(file).map_err(|x| format!("{}: {x}", file.display()))?;
        let repos: Value = serde_json::from_slice(&raw).map_err(e)?;
        let digest = sha(&raw);
        let src = format!("github:{}", &digest[..12]);
        // Always walk the claims: existing ones are skipped, so re-import is a no-op, and a claim left
        // in `missing` by an interrupted import is resumed (see `add_claims`).
        self.add_source(&src, "github", &digest)?;
        let mut claims = vec![];
        for r in repos.as_array().ok_or("expected a JSON array of repos")? {
            if r["fork"] == true || r["archived"] == true || r["private"] == true {
                continue;
            }
            let (Some(name), Some(url)) = (r["name"].as_str(), r["html_url"].as_str()) else { continue };
            let subject = format!("project:{}", slug(name));
            let quote = format!("{url} ({})", r["language"].as_str().unwrap_or("no language"));
            claims.push(NewClaim {
                subject: subject.clone(),
                predicate: "repo".into(),
                value: url.to_string(),
                kind: "project",
                tier: None,
                locator: url.to_string(),
                quote: quote.clone(),
            });
            let lang = r["language"].as_str();
            if let Some(lang) = lang {
                claims.push(NewClaim {
                    subject: subject.clone(),
                    predicate: "language".into(),
                    value: lang.to_string(),
                    kind: "project",
                    tier: Some("proven"),
                    locator: url.to_string(),
                    quote,
                });
            }
            // Beyond the primary language: manifests (proven: the code depends on it) and topics (declared).
            let mut seen: Vec<String> = lang.map(slug).into_iter().collect();
            let manifests = r["manifests"].as_object();
            for (file, text) in manifests.into_iter().flatten() {
                let Some(text) = text.as_str() else { continue };
                for (skill, why) in manifest_skills(file, text) {
                    if seen.contains(&slug(skill)) {
                        continue;
                    }
                    seen.push(slug(skill));
                    claims.push(NewClaim {
                        subject: subject.clone(),
                        predicate: format!("uses:{}", slug(skill)),
                        value: skill.to_string(),
                        kind: "project",
                        tier: Some("proven"),
                        locator: format!("{url} {file}"),
                        quote: format!("{file}: {why}"),
                    });
                }
            }
            for t in r["topics"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                for skill in topic_skills(t) {
                    if seen.contains(&slug(skill)) {
                        continue;
                    }
                    seen.push(slug(skill));
                    claims.push(NewClaim {
                        subject: subject.clone(),
                        predicate: format!("uses:{}", slug(skill)),
                        value: skill.to_string(),
                        kind: "project",
                        tier: Some("declared"),
                        locator: format!("{url} topics"),
                        quote: format!("topic: {t}"),
                    });
                }
            }
        }
        self.add_claims(&src, "github-repos/2", claims)
    }

    /// Import a sourced CV claims table (`| # | Claim | Source / evidence |`, as in CLAIMS.md). Each row becomes a
    /// `cv:<n>` statement claim with its source as evidence, plus one declared skill claim per known skill named in
    /// the claim text. Everything enters as check: found, not confirmed. Re-importing the same file is a no-op.
    pub fn import_cv(&mut self, file: &Path) -> Result<usize, String> {
        let raw = std::fs::read_to_string(file).map_err(|x| format!("{}: {x}", file.display()))?;
        let digest = sha(raw.as_bytes());
        let src = format!("cv:{}", &digest[..12]);
        self.add_source(&src, "cv", &digest)?;
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("CLAIMS.md").to_string();
        let mut claims = vec![];
        for (line_no, line) in raw.lines().enumerate() {
            let Some((n, claim, source)) = cv_row(line) else { continue };
            let subject = format!("cv:{n}");
            let locator = format!("{name} row {n} (line {})", line_no + 1);
            let quote = format!("{claim} | {source}");
            claims.push(NewClaim {
                subject: subject.clone(),
                predicate: "statement".into(),
                value: claim.to_string(),
                kind: "cv",
                tier: None,
                locator: locator.clone(),
                quote: quote.clone(),
            });
            for skill in crate::matching::skills_in(claim) {
                claims.push(NewClaim {
                    subject: subject.clone(),
                    predicate: format!("uses:{}", slug(skill)),
                    value: skill.to_string(),
                    kind: "skill",
                    tier: Some("declared"),
                    locator: locator.clone(),
                    quote: quote.clone(),
                });
            }
        }
        if claims.is_empty() {
            return Err(format!("{}: no claims table rows (| # | Claim | Source |)", file.display()));
        }
        self.add_claims(&src, "cv-claims/1", claims)
    }

    fn evidence_count(&self, id: &str) -> Result<i64, String> {
        self.conn.query_row("SELECT count(*) FROM evidence WHERE claim_id=?1", [id], |r| r.get(0)).map_err(e)
    }

    /// Send a claim event (VERIFY, REJECT, REOPEN, SUPERSEDE, EVIDENCE.ADDED). The claim row's status
    /// changes in the same transaction as the chart. Returns the new status, or None if not allowed.
    pub fn claim_event(&mut self, id: &str, event: &str) -> Result<Option<String>, String> {
        let has = self.evidence_count(id)? > 0;
        let step = self.send_with(
            &format!("claim:{id}"),
            event,
            json!({}),
            &mut |g| match g {
                "hasEvidence" => has,
                // No application table yet: nothing is submitted, so reopening is always allowed.
                "notInSubmittedApplication" => true,
                _ => false,
            },
            &mut |tx, st| {
                let status = st.after.value[0].trim_start_matches("claim.").to_string();
                tx.execute("UPDATE claim SET status=?2, updated_at=?3 WHERE id=?1", params![id, status, now()])
                    .map_err(e)?;
                Ok(())
            },
        )?;
        Ok(step.map(|s| s.after.value[0].trim_start_matches("claim.").to_string()))
    }

    /// Your correction: a new verified claim from source `you`, and the old one superseded (kept).
    pub fn correct(&mut self, id: &str, value: &str) -> Result<String, String> {
        let (subject, predicate, kind, tier): (String, String, String, Option<String>) = self
            .conn
            .query_row("SELECT subject, predicate, kind, tier FROM claim WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .map_err(|x| format!("claim {id}: {x}"))?;
        self.add_source("you", "you", "")?;
        let n: i64 = self
            .conn
            .query_row(
                "SELECT count(*) FROM claim WHERE subject=?1 AND predicate LIKE ?2",
                params![subject, format!("{predicate}%")],
                |r| r.get(0),
            )
            .map_err(e)?;
        let new_id = format!("{subject}:{predicate}#{n}");
        self.conn
            .execute(
                "INSERT INTO claim(id,subject,predicate,value,status,updated_at,kind,tier,replaces) VALUES(?1,?2,?3,?4,'missing',?5,?6,?7,?8)",
                params![new_id, subject, predicate, value, now(), kind, tier, id],
            )
            .map_err(e)?;
        self.conn
            .execute(
                "INSERT INTO evidence(claim_id,source_id,locator,quote,rule) VALUES(?1,'you',?2,?3,'typed/1')",
                params![new_id, now(), value],
            )
            .map_err(e)?;
        self.ensure(&format!("claim:{new_id}"), "claim", json!({}))?;
        self.claim_event(&new_id, "EVIDENCE.ADDED")?;
        self.claim_event(&new_id, "VERIFY")?;
        self.claim_event(id, "SUPERSEDE")?;
        Ok(new_id)
    }

    pub fn set_pref(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO pref(key,value,updated_at) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                params![key, value, now()],
            )
            .map_err(e)?;
        Ok(())
    }

    fn pref(&self, key: &str) -> Result<Option<String>, String> {
        self.conn.query_row("SELECT value FROM pref WHERE key=?1", [key], |r| r.get(0)).optional().map_err(e)
    }

    /// Guards for the first-run chart, read from the database.
    pub fn first_run_guards(&self) -> Result<BTreeMap<String, bool>, String> {
        let parsed: i64 = self
            .conn
            .query_row("SELECT count(*) FROM source WHERE kind IN ('linkedin','github','cv')", [], |r| r.get(0))
            .map_err(e)?;
        let ex = self.export_verified()?;
        let role_ok = ex["roles"].as_array().is_some_and(|r| r.iter().any(|x| x["start"].is_string()));
        let skills = ex["skills"].as_array().map_or(0, Vec::len);
        let prefs = self.pref("work_rights")?.is_some() && self.pref("salary_floor")?.is_some();
        Ok(BTreeMap::from([
            ("atLeastOneSourceParsed".into(), parsed > 0),
            ("noBlockingConflicts".into(), true),
            ("minProfileVerified".into(), role_ok && skills >= MIN_VERIFIED_SKILLS),
            ("prefsComplete".into(), prefs),
        ]))
    }

    fn claims(&self, sql_where: &str) -> Result<Vec<ClaimRow>, String> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT id, subject, predicate, value, status, kind, tier FROM claim {sql_where} ORDER BY subject, rowid"))
            .map_err(e)?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map_err(e)?;
        rows.collect::<Result<_, _>>().map_err(e)
    }

    /// Only verified facts, for the scorer. `check` claims are left out, so they score 0.
    pub fn export_verified(&self) -> Result<Value, String> {
        let mut roles: BTreeMap<String, serde_json::Map<String, Value>> = BTreeMap::new();
        let mut skills: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
        for (_, subject, pred, value, _, kind, tier) in self.claims("WHERE status='verified'")? {
            match kind.as_str() {
                "role" => {
                    roles.entry(subject).or_default().insert(pred, Value::String(value));
                }
                "skill" => {
                    skills.entry(slug(&value)).or_insert((value, "declared"));
                }
                "project" if (pred == "language" || pred.starts_with("uses:")) && tier.as_deref() == Some("proven") => {
                    skills.insert(slug(&value), (value, "proven"));
                }
                "project" if pred.starts_with("uses:") => {
                    skills.entry(slug(&value)).or_insert((value, "declared"));
                }
                _ => {}
            }
        }
        let roles: Vec<Value> = roles
            .into_values()
            .filter(|r| r.contains_key("company") && r.contains_key("title"))
            .map(|mut r| {
                if r.get("end").and_then(Value::as_str) == Some("") {
                    r.insert("end".into(), Value::Null);
                }
                Value::Object(r)
            })
            .collect();
        let pending: i64 =
            self.conn.query_row("SELECT count(*) FROM claim WHERE status='check'", [], |r| r.get(0)).map_err(e)?;
        Ok(json!({
            "roles": roles,
            "skills": skills.into_values().map(|(n, t)| json!({"name": n, "tier": t})).collect::<Vec<_>>(),
            "pending_check": pending,
        }))
    }

    /// Everything the confirm screen shows: claims grouped by entity, with evidence.
    pub fn profile_view(&self) -> Result<Value, String> {
        let mut ev = self
            .conn
            .prepare("SELECT source_id, locator, quote FROM evidence WHERE claim_id=?1 ORDER BY id")
            .map_err(e)?;
        let mut groups: Vec<Value> = vec![];
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for (id, subject, pred, value, status, kind, tier) in self.claims("")? {
            *counts.entry(status.clone()).or_default() += 1;
            let evidence: Vec<Value> = ev
                .query_map([&id], |r| Ok(json!({"source": r.get::<_, String>(0)?, "locator": r.get::<_, String>(1)?, "quote": r.get::<_, String>(2)?})))
                .map_err(e)?
                .collect::<Result<_, _>>()
                .map_err(e)?;
            let claim = json!({"id": id, "predicate": pred, "value": value, "status": status, "tier": tier, "evidence": evidence});
            match groups.last_mut() {
                Some(g) if g["subject"] == subject.as_str() => {
                    g["claims"].as_array_mut().into_iter().for_each(|a| a.push(claim.clone()))
                }
                _ => groups.push(json!({"subject": subject, "kind": kind, "claims": [claim]})),
            }
        }
        Ok(json!({"entities": groups, "counts": counts}))
    }
}
