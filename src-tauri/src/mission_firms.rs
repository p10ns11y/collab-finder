//! Mission firms — multi-source hunt with query-keyed append cache.
//!
//! Sources: Greenhouse, Lever, Ashby, JobTech (Sweden), Tesla local dump.
//! Cache: each distinct query+firms key is fetched once; later Pulls reuse the pool;
//! a new query fetches and **appends** leads into the saved pool.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const GH_BASE: &str = "https://boards-api.greenhouse.io/v1/boards";
const LEVER_BASE: &str = "https://api.lever.co/v0/postings";
const ASHBY_BASE: &str = "https://api.ashbyhq.com/posting-api/job-board";
const JOBSEARCH_BASE: &str = "https://jobsearch.api.jobtechdev.se";
const TESLA_CAREERS_STATE: &str = "https://www.tesla.com/cua-api/apps/careers/state";
const SEARCH_CACHE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy)]
enum FirmSource {
    Greenhouse { board: &'static str },
    Lever { site: &'static str },
    Ashby { board: &'static str },
    JobTech { org_number: &'static str },
    TeslaLocal,
}

#[derive(Debug, Clone, Copy)]
struct FirmDef {
    id: &'static str,
    label: &'static str,
    source: FirmSource,
    /// Tesla-style mixed software↔hardware gate.
    mixed_sw_hw_only: bool,
}

/// Curated mission / Nordic / EU / physical-AI boards (public career APIs).
const FIRM_REGISTRY: &[FirmDef] = &[
    FirmDef {
        id: "spacexai",
        label: "SpaceXAI",
        source: FirmSource::Greenhouse { board: "xai" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "tesla",
        label: "Tesla",
        source: FirmSource::TeslaLocal,
        mixed_sw_hw_only: true,
    },
    FirmDef {
        id: "einride",
        label: "Einride",
        source: FirmSource::JobTech {
            org_number: "5590748926",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "ericsson",
        label: "Ericsson",
        source: FirmSource::JobTech {
            org_number: "5560566258",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "saab",
        label: "Saab",
        source: FirmSource::JobTech {
            org_number: "5560360793",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "klarna",
        label: "Klarna",
        source: FirmSource::JobTech {
            org_number: "5567370431",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "volvo_cars",
        label: "Volvo Cars",
        source: FirmSource::JobTech {
            org_number: "5560743089",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "volvo_group",
        label: "Volvo Group",
        source: FirmSource::JobTech {
            org_number: "5560295197",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "atlas_copco",
        label: "Atlas Copco",
        source: FirmSource::JobTech {
            org_number: "5560142720",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "sandvik",
        label: "Sandvik",
        source: FirmSource::JobTech {
            org_number: "5560003468",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "abb",
        label: "ABB",
        source: FirmSource::JobTech {
            org_number: "5591930903",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "hexagon",
        label: "Hexagon",
        source: FirmSource::JobTech {
            org_number: "5561904771",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "epiroc",
        label: "Epiroc",
        source: FirmSource::JobTech {
            org_number: "5560779018",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "spotify",
        label: "Spotify",
        source: FirmSource::Lever { site: "spotify" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "wolt",
        label: "Wolt",
        source: FirmSource::Greenhouse { board: "wolt" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "gitlab",
        label: "GitLab",
        source: FirmSource::Greenhouse { board: "gitlab" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "waymo",
        label: "Waymo",
        source: FirmSource::Greenhouse { board: "waymo" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "figure",
        label: "Figure",
        source: FirmSource::Greenhouse { board: "figureai" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "agility",
        label: "Agility",
        source: FirmSource::Greenhouse {
            board: "agilityrobotics",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "pi",
        label: "Physical Int.",
        source: FirmSource::Ashby {
            board: "physicalintelligence",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "onex",
        label: "1X",
        source: FirmSource::Ashby { board: "1x" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "hive",
        label: "Hive",
        source: FirmSource::Greenhouse { board: "hive" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "deepmind",
        label: "DeepMind",
        source: FirmSource::Greenhouse { board: "deepmind" },
        mixed_sw_hw_only: false,
    },
];

const PRODUCT_FIRM_EXTRAS: &[FirmDef] = &[
    FirmDef {
        id: "linear",
        label: "Linear",
        source: FirmSource::Ashby { board: "linear" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "stripe",
        label: "Stripe",
        source: FirmSource::Greenhouse { board: "stripe" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "modal",
        label: "Modal",
        source: FirmSource::Ashby { board: "modal" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "elevenlabs",
        label: "ElevenLabs",
        source: FirmSource::Ashby {
            board: "elevenlabs",
        },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "intercom",
        label: "Intercom",
        source: FirmSource::Greenhouse { board: "intercom" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "enode",
        label: "Enode",
        source: FirmSource::Ashby { board: "enode" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "railway",
        label: "Railway",
        source: FirmSource::Ashby { board: "railway" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "pleo",
        label: "Pleo",
        source: FirmSource::Ashby { board: "pleo" },
        mixed_sw_hw_only: false,
    },
    FirmDef {
        id: "doctolib",
        label: "Doctolib",
        source: FirmSource::Greenhouse { board: "doctolib" },
        mixed_sw_hw_only: false,
    },
];

/// Operator overlay — `~/.config/collab-finder/packs/mission-firms.json` (gitignored).
#[derive(Debug, Deserialize)]
struct PackFirmFile {
    #[serde(default)]
    aliases: HashMap<String, String>,
    #[serde(default)]
    firms: Vec<PackFirmRow>,
}

#[derive(Debug, Deserialize)]
struct PackFirmRow {
    id: String,
    label: String,
    source: String,
    token: String,
    #[serde(default)]
    mixed_sw_hw_only: bool,
    #[serde(default)]
    score_bonus: Option<f64>,
    #[serde(default)]
    score_reason: Option<String>,
}

fn intern_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn pack_source(kind: &str, token: &'static str) -> Option<FirmSource> {
    match kind {
        "greenhouse" => Some(FirmSource::Greenhouse { board: token }),
        "lever" => Some(FirmSource::Lever { site: token }),
        "ashby" => Some(FirmSource::Ashby { board: token }),
        "jobtech" => Some(FirmSource::JobTech { org_number: token }),
        "tesla" => Some(FirmSource::TeslaLocal),
        _ => None,
    }
}

fn load_pack_firms() -> (
    Vec<&'static FirmDef>,
    HashMap<String, String>,
    HashMap<String, (f64, String)>,
) {
    let Some(text) = crate::operator_pack::read_text("mission-firms.json") else {
        return (Vec::new(), HashMap::new(), HashMap::new());
    };
    let Ok(file) = serde_json::from_str::<PackFirmFile>(&text) else {
        return (Vec::new(), HashMap::new(), HashMap::new());
    };
    let aliases = file.aliases;
    let mut bonus = HashMap::new();
    let mut firms = Vec::new();
    for row in file.firms {
        if let (Some(score_bonus), Some(score_reason)) = (row.score_bonus, row.score_reason.clone())
        {
            bonus.insert(row.id.clone(), (score_bonus, score_reason));
        }
        let token = intern_str(row.token);
        let Some(source) = pack_source(&row.source, token) else {
            continue;
        };
        if FIRM_REGISTRY.iter().any(|f| f.id == row.id)
            || PRODUCT_FIRM_EXTRAS.iter().any(|f| f.id == row.id)
        {
            continue;
        }
        let def = FirmDef {
            id: intern_str(row.id),
            label: intern_str(row.label),
            source,
            mixed_sw_hw_only: row.mixed_sw_hw_only,
        };
        firms.push(Box::leak(Box::new(def)) as &'static FirmDef);
    }
    (firms, aliases, bonus)
}

fn pack_layer() -> &'static (
    Vec<&'static FirmDef>,
    HashMap<String, String>,
    HashMap<String, (f64, String)>,
) {
    static LAYER: std::sync::OnceLock<(
        Vec<&'static FirmDef>,
        HashMap<String, String>,
        HashMap<String, (f64, String)>,
    )> = std::sync::OnceLock::new();
    LAYER.get_or_init(load_pack_firms)
}

fn all_firm_defs() -> Vec<&'static FirmDef> {
    let mut out: Vec<&'static FirmDef> = FIRM_REGISTRY.iter().collect();
    out.extend(PRODUCT_FIRM_EXTRAS.iter());
    out.extend(pack_layer().0.iter().copied());
    out
}

fn firm_by_id(id: &str) -> Option<&'static FirmDef> {
    let key = id.trim().to_ascii_lowercase();
    let key = match key.as_str() {
        "xai" => "spacexai",
        "figureai" => "figure",
        "agilityrobotics" => "agility",
        "physicalintelligence" => "pi",
        "1x" => "onex",
        "volvo" | "volvocars" => "volvo_cars",
        "volvoab" | "volvo_ab" | "abvolvo" => "volvo_group",
        "atlas" | "atlascopco" => "atlas_copco",
        other => other,
    };
    let pack_alias = pack_layer().1.get(key).map(|s| s.as_str()).unwrap_or(key);
    all_firm_defs().into_iter().find(|f| f.id == pack_alias)
}

pub fn default_firm_ids() -> Vec<String> {
    let configured = crate::rank_config::load().default_firms;
    if !configured.is_empty() {
        return configured;
    }
    all_firm_defs()
        .into_iter()
        .filter(|firm| !crate::product_lane::PRODUCT_ONLY_IDS.contains(&firm.id))
        .map(|f| f.id.to_string())
        .collect()
}

/// All registered firm ids + labels for the frontend chip list.
pub fn registry_chips() -> Vec<(String, String)> {
    all_firm_defs()
        .into_iter()
        .map(|f| (f.id.to_string(), f.label.to_string()))
        .collect()
}

fn parse_firm_ids(raw: &[String]) -> Vec<&'static FirmDef> {
    let mut out = Vec::new();
    for s in raw {
        if let Some(def) = firm_by_id(s) {
            if !out.iter().any(|d: &&FirmDef| d.id == def.id) {
                out.push(def);
            }
        }
    }
    // Only fill defaults when the caller sent no firms. A Next-10 rail of
    // unknown ids must not silently replay the default (stored) set.
    if out.is_empty() && raw.iter().all(|s| s.trim().is_empty()) {
        for id in default_firm_ids() {
            if let Some(def) = firm_by_id(&id) {
                out.push(def);
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionFirmLead {
    pub firm_id: String,
    pub firm_label: String,
    pub source: String,
    pub external_id: String,
    pub title: String,
    pub location: String,
    pub absolute_url: String,
    pub department: Option<String>,
    pub rank_score: f64,
    pub rank_reasons: Vec<String>,
    pub texas_match: bool,
    pub terafab_adjacent: bool,
    pub already_in_db: bool,
    pub opportunity_id: Option<i64>,
}

impl MissionFirmLead {
    pub fn cache_key(&self) -> String {
        format!("{}:{}:{}", self.source, self.firm_id, self.external_id)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MissionFirmFilter {
    pub q: Option<String>,
    pub firms: Vec<String>,
    pub texas_only: bool,
    pub terafab_bias: bool,
    pub limit: Option<usize>,
    /// Force network even if this query was cached (optional; default false).
    pub force_refresh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SearchPoolCache {
    version: u32,
    /// `normalized_query|firm1,firm2,...` already fetched from network.
    fetched_query_keys: HashSet<String>,
    /// Deduped leads across all searches.
    leads: HashMap<String, MissionFirmLead>,
}

fn http_client() -> Result<reqwest::Client, String> {
    crate::tls::client_builder()
        .user_agent("collab-finder/mission-firms")
        .build()
        .map_err(|e| e.to_string())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn normalize_query(q: Option<&str>) -> String {
    q.unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn query_cache_key(filter: &MissionFirmFilter, firms: &[&FirmDef]) -> String {
    let q = normalize_query(filter.q.as_deref());
    let mut ids: Vec<&str> = firms.iter().map(|f| f.id).collect();
    ids.sort_unstable();
    format!("{q}|{}", ids.join(","))
}

fn search_pool_path() -> Option<PathBuf> {
    let dir = crate::app_dirs::app_data_dir()
        .ok()?
        .join("mission_firms_cache");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("search_pool.json"))
}

fn load_search_pool() -> SearchPoolCache {
    let Some(path) = search_pool_path() else {
        return SearchPoolCache {
            version: SEARCH_CACHE_VERSION,
            ..Default::default()
        };
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return SearchPoolCache {
            version: SEARCH_CACHE_VERSION,
            ..Default::default()
        };
    };
    serde_json::from_str(&text).unwrap_or(SearchPoolCache {
        version: SEARCH_CACHE_VERSION,
        ..Default::default()
    })
}

fn save_search_pool(cache: &SearchPoolCache) {
    let Some(path) = search_pool_path() else {
        return;
    };
    if let Ok(text) = serde_json::to_string_pretty(cache) {
        let _ = std::fs::write(path, text);
    }
}

const TERAFAB_TERMS: &[&str] = &[
    "terafab",
    "tera fab",
    "semiconductor",
    "silicon",
    "wafer",
    "dram",
    "memory process",
    "process integration",
    "lithograph",
    "cleanroom",
    "yield",
    "fab ",
    " fab",
    "asic",
    "soc ",
];

const TEXAS_TERMS: &[&str] = &[
    "texas",
    " tx",
    "tx,",
    "austin",
    "starbase",
    "brownsville",
    "bastrop",
    "grimes",
    "houston",
    "dallas",
    "plano",
    "lewisville",
];

const PHYSICAL_AI_TERMS: &[&str] = &[
    "autonomous",
    "autonomi",
    "robot",
    "robotik",
    "vehicle software",
    "fordon",
    "freight",
    "perception",
    "lidar",
    "motion planning",
    "motion control",
    "controls engineer",
    "control systems",
    "embedded",
    "realtime",
    "real-time",
    "physical ai",
    "humanoid",
];

/// Title tokens aligned with the operator CV packet / stack (Pull relevance boost).
const PROFILE_BOOST_TERMS: &[&str] = &[
    "typescript",
    "rust",
    "react",
    "python",
    "fullstack",
    "full stack",
    "full-stack",
    "software engineer",
    "software development",
    "backend",
    "platform",
    "integration",
    "integrations",
    "public api",
    "agent",
    "agentic",
    "tauri",
    "playwright",
    "staff",
    "senior",
    "infrastructure",
    "devops",
    "fdse",
    "forward deployed",
];

fn cv_packet_is_stub(packet: &str) -> bool {
    packet.contains("Configure your CV summary")
}

/// Pull a few noun-like tokens from the operator CV packet for title boost (not full CV-rank).
fn extract_packet_boost_terms(packet: &str) -> Vec<String> {
    if cv_packet_is_stub(packet) {
        return Vec::new();
    }
    let packet_lower = packet.to_ascii_lowercase();
    let mut terms: Vec<String> = PROFILE_BOOST_TERMS
        .iter()
        .filter(|term| packet_lower.contains(*term))
        .map(|term| (*term).to_string())
        .collect();
    for token in packet_lower.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
        let t = token.trim_matches('-').trim();
        if t.len() < 4 || t.len() > 24 {
            continue;
        }
        if !t.chars().any(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        if terms.iter().any(|existing| existing == t) {
            continue;
        }
        if PROFILE_BOOST_TERMS.contains(&t) {
            continue;
        }
        terms.push(t.to_string());
        if terms.len() >= PROFILE_BOOST_TERMS.len() + 6 {
            break;
        }
    }
    terms
}

fn profile_boost_terms() -> &'static [String] {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Vec<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let packet = crate::operator_pack::cv_packet();
        let mut terms: Vec<String> = PROFILE_BOOST_TERMS
            .iter()
            .map(|term| (*term).to_string())
            .collect();
        for extra in extract_packet_boost_terms(&packet) {
            if !terms.iter().any(|existing| existing == &extra) {
                terms.push(extra);
            }
        }
        terms
    })
}

fn profile_title_boost(title: &str) -> (f64, Option<String>) {
    let packet = crate::operator_pack::cv_packet();
    if cv_packet_is_stub(&packet) {
        return (0.0, None);
    }
    let hay = title.to_ascii_lowercase();
    let hits = profile_boost_terms()
        .iter()
        .filter(|term| hay.contains(term.as_str()))
        .count();
    if hits == 0 {
        return (0.0, None);
    }
    (4.0 * hits as f64, Some(format!("profile_hits:{hits}")))
}

const NON_SOFTWARE_TERMS: &[&str] = &[
    "sales",
    "account executive",
    "account manager",
    "business development",
    "recruiter",
    "recruiting",
    "talent acquisition",
    "human resources",
    "people partner",
    "people operations",
    "marketing",
    "brand manager",
    "copywriter",
    "legal counsel",
    "general counsel",
    "attorney",
    "paralegal",
    "export control",
    "exportkontroll",
    "procurement",
    "purchasing",
    "sourcing manager",
    "logistics",
    "warehouse",
    "inventory",
    "facilities",
    "fleet",
    "finance",
    "financial",
    "treasury",
    "treasurer",
    "accountant",
    "accounting",
    "bookkeep",
    "payroll",
    "financial controller",
    "finance controller",
    "group controller",
    "business controller",
    "project manager",
    "program manager",
    "projektledare",
    "nursing",
    "nurse",
    "chef",
    "cook",
    "driver",
    "mechanical engineer",
    "mechanical design",
    "electrical engineer",
    "electrical design",
    "electrician",
    "försäljning",
    "säljare",
    "ekonomi",
    "redovisning",
    "inköp",
    "upphandling",
    "lager",
    "rekrytering",
    "rekryterare",
    "sjuksköterska",
    "kock",
    "förare",
    "mekaniker",
    "elektriker",
    "fastighet",
    "jurist",
    "marknadsföring",
];

const PROFILE_SENIORITY_ONLY: &[&str] = &["staff", "senior"];

fn title_has_software_signal(title_lower: &str) -> bool {
    profile_boost_terms().iter().any(|term| {
        !PROFILE_SENIORITY_ONLY.contains(&term.as_str()) && title_lower.contains(term.as_str())
    })
}

fn profile_mismatch_penalty(title: &str) -> (f64, Option<String>) {
    let title_lower = title.to_ascii_lowercase();
    if title_has_software_signal(&title_lower) {
        return (0.0, None);
    }
    if let Some(hit) = NON_SOFTWARE_TERMS
        .iter()
        .find(|t| title_lower.contains(**t))
    {
        return (-36.0, Some(format!("profile_mismatch:non_sw:{hit}")));
    }
    (-10.0, Some("profile_mismatch:ambiguous".into()))
}

fn location_is_texas(loc: &str) -> bool {
    let hay = format!(" {} ", loc.to_ascii_lowercase());
    TEXAS_TERMS.iter().any(|t| hay.contains(t))
}

fn title_terafab_adjacent(title: &str) -> bool {
    let hay = title.to_ascii_lowercase();
    TERAFAB_TERMS.iter().any(|t| hay.contains(t.trim()))
}

fn title_physical_ai(title: &str) -> bool {
    let hay = title.to_ascii_lowercase();
    PHYSICAL_AI_TERMS.iter().any(|t| hay.contains(*t))
}

fn query_tokens(query: Option<&str>) -> Vec<String> {
    let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    q.split(|c: char| c.is_whitespace() || c == '|' || c == ',')
        .map(|t| {
            t.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                .to_ascii_lowercase()
        })
        .filter(|t| t.len() >= 2 && t != "or" && t != "and" && t != "not")
        .collect()
}

fn title_query(query: Option<&str>) -> Option<String> {
    if crate::product_lane::is_product_lane_query(query) {
        return crate::product_lane::extra_query(query);
    }
    let trimmed = query.unwrap_or("").trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn query_matches(title: &str, location: &str, query: Option<&str>) -> bool {
    if crate::product_lane::is_product_lane_query(query) && !engineering_title(title) {
        return false;
    }
    let tokens = query_tokens(title_query(query).as_deref());
    if tokens.is_empty() {
        return true;
    }
    let hay = format!("{title} {location}").to_ascii_lowercase();
    tokens.iter().any(|t| hay.contains(t))
}

fn engineering_title(title: &str) -> bool {
    let hay = format!(" {} ", title.to_ascii_lowercase());
    [
        " engineer ",
        " engineers ",
        " developer ",
        " developers ",
        " fde ",
        " forward deployed ",
    ]
    .iter()
    .any(|token| hay.contains(token))
}

fn profile_term_hits(title: &str) -> usize {
    let hay = format!(" {} ", title.to_ascii_lowercase());
    PROFILE_BOOST_TERMS
        .iter()
        .filter(|term| hay.contains(&format!(" {term} ")))
        .count()
}

pub fn is_mixed_software_hardware(title: &str, department: &str) -> bool {
    let hay = format!(" {title} {department} ").to_ascii_lowercase();
    const HYBRID: &[&str] = &[
        "firmware",
        "embedded",
        "mechatronic",
        "autopilot",
        "autonomy",
        "autonomous",
        "robotics software",
        "software, robotics",
        "controls software",
        "control systems",
        "perception",
        "sensor fusion",
        "vehicle software",
        "fullstack",
        "full stack",
        "systems software",
        "silicon software",
        "asic",
        "soc ",
        "fpga",
        "hardware-in-the-loop",
        "motor control",
        "battery software",
        "power electronics software",
        "diagnostics software",
        "test software",
        "automation software",
        "humanoid",
    ];
    if HYBRID.iter().any(|t| hay.contains(t)) {
        return true;
    }
    const SOFTWARE: &[&str] = &[
        "software",
        "firmware",
        "developer",
        "sde ",
        " swe",
        "swe ",
        "backend",
        "frontend",
        "fullstack",
        "ml ",
        "machine learning",
        "ai ",
        " artificial",
        "data engineer",
        "devops",
        "platform engineer",
        "infrastructure engineer",
        "simulation",
        "algorithm",
    ];
    const HARDWARE: &[&str] = &[
        "hardware",
        "mechanical",
        "electrical",
        "electronics",
        "silicon",
        "semiconductor",
        "manufacturing",
        "process engineer",
        "battery",
        "motor",
        "vehicle",
        "sensor",
        "optics",
        "pcb",
        "robotics",
        "mechatronic",
        "thermal",
        "powertrain",
        "cell engineering",
        "factory",
        "production engineer",
        "test engineer",
        "validation engineer",
        "reliability",
    ];
    let has_sw = SOFTWARE.iter().any(|t| hay.contains(t));
    let has_hw = HARDWARE.iter().any(|t| hay.contains(t));
    has_sw && has_hw
}

fn apply_qualify_prior(firm: &FirmDef, score: &mut f64, reasons: &mut Vec<String>) {
    let prior = qualify_prior_delta(firm);
    if prior != 0 {
        *score += prior as f64;
        reasons.push(format!("qualify_prior:{prior}"));
    }
}

/// Firm-weight prior from a logged stage. Zero when no prior file exists.
fn qualify_prior_delta(firm: &FirmDef) -> i32 {
    let mut keys = vec![firm.id.to_string(), firm.label.to_string()];
    if firm.id == "spacexai" {
        keys.push("xai".to_string());
    }
    crate::qualify_policy::first_weight(&keys)
}

fn score_lead(
    firm: &FirmDef,
    title: &str,
    location: &str,
    query: Option<&str>,
    terafab_bias: bool,
) -> (f64, Vec<String>, bool, bool) {
    if crate::product_lane::is_product_lane_query(query) {
        return score_product_lead(firm, title, location, query);
    }
    score_industrial_lead(firm, title, location, query, terafab_bias)
}

fn score_product_lead(
    firm: &FirmDef,
    title: &str,
    location: &str,
    query: Option<&str>,
) -> (f64, Vec<String>, bool, bool) {
    let (mut score, mut reasons) = crate::product_lane::score(
        firm.id,
        title,
        crate::product_lane::extra_query(query).as_deref(),
    );
    let class = crate::america_eu::classify(crate::product_lane::us_employer(firm.id), location);
    apply_product_geo(&mut score, &mut reasons, class);
    apply_product_profile(&mut score, &mut reasons, title);
    (
        score,
        reasons,
        location_is_texas(location),
        title_terafab_adjacent(title),
    )
}

const UNKNOWN_LOCATION_PENALTY: f64 = 40.0;

fn apply_product_geo(
    score: &mut f64,
    reasons: &mut Vec<String>,
    class: crate::america_eu::AmericaEuClass,
) {
    match class.place {
        crate::america_eu::GeoPlace::Europe => {
            if class.america_quota {
                reasons.push("america_eu".into());
            }
        }
        crate::america_eu::GeoPlace::KnownNonEu => {
            *score -= 100.0;
            reasons.push("not_stockholm_workable".into());
        }
        crate::america_eu::GeoPlace::Unknown => {
            *score -= UNKNOWN_LOCATION_PENALTY;
            reasons.push("unknown_location".into());
        }
    }
}

fn apply_product_profile(score: &mut f64, reasons: &mut Vec<String>, title: &str) {
    if engineering_title(title) {
        let hits = profile_term_hits(title);
        if hits > 0 {
            *score += 4.0 * hits as f64;
            reasons.push(format!("profile_hits:{hits}"));
        }
        return;
    }
    *score -= 100.0;
    reasons.push("not_engineering".into());
}

fn score_industrial_lead(
    firm: &FirmDef,
    title: &str,
    location: &str,
    query: Option<&str>,
    terafab_bias: bool,
) -> (f64, Vec<String>, bool, bool) {
    let mut score = 10.0_f64;
    let mut reasons = Vec::new();
    let texas = location_is_texas(location);
    let terafab = title_terafab_adjacent(title);
    let physical = title_physical_ai(title);

    if let Some((bonus, reason)) = pack_layer().2.get(firm.id) {
        score += *bonus;
        reasons.push(reason.clone());
    } else {
        match firm.id {
            "spacexai" => {
                score += 48.0;
                reasons.push("firm:spacexai".into());
            }
            "tesla" => {
                score += 36.0;
                reasons.push("firm:tesla_mixed_sw_hw".into());
            }
            "saab" => {
                score += 28.0;
                reasons.push("firm:saab_defence_ai".into());
            }
            "abb" | "atlas_copco" | "volvo_group" | "sandvik" => {
                score += 26.0;
                reasons.push("firm:fortress_industrial".into());
            }
            "ericsson" | "hexagon" | "epiroc" => {
                score += 20.0;
                reasons.push("firm:sweden_infra".into());
            }
            "einride" => {
                score += 8.0;
                reasons.push("firm:einride_venture".into());
            }
            "waymo" => {
                score += 28.0;
                reasons.push("firm:physical_ai_peer".into());
            }
            "figure" | "agility" | "pi" | "onex" => {
                score += 10.0;
                reasons.push("firm:venture_robotics".into());
            }
            "spotify" | "klarna" | "wolt" | "gitlab" | "hive" => {
                score -= 16.0;
                reasons.push("firm:theater_saas".into());
            }
            "volvo_cars" => {
                let loc = location.to_ascii_lowercase();
                if loc.contains("stockholm") {
                    score += 4.0;
                    reasons.push("firm:volvo_cars_stockholm_watch".into());
                } else {
                    score += 12.0;
                    reasons.push("firm:nordic_auto".into());
                }
            }
            _ => {
                score += 12.0;
                reasons.push(format!("firm:{}", firm.id));
            }
        }
    }

    if let Some(dur) = crate::firm_durability::score_for_id(firm.id) {
        if dur.admitted {
            score += (dur.total as f64) * 0.25;
            reasons.push(format!("durability:{}", dur.total));
        } else {
            score -= 24.0;
            reasons.push(format!(
                "durability_exclude:{}",
                dur.exclude_reason.as_deref().unwrap_or("?")
            ));
        }
    }

    if texas {
        score += 12.0;
        reasons.push("geo:texas".into());
    }
    if physical {
        score += 14.0;
        reasons.push("theme:physical_ai".into());
    }
    if terafab {
        score += if terafab_bias { 24.0 } else { 12.0 };
        reasons.push("theme:terafab_adjacent".into());
    }

    let tokens = query_tokens(query);
    if !tokens.is_empty() {
        let hay = format!("{title} {location}").to_ascii_lowercase();
        let hits = tokens.iter().filter(|t| hay.contains(t.as_str())).count();
        if hits > 0 {
            score += 8.0 * hits as f64;
            reasons.push(format!("query_hits:{hits}"));
        } else if matches!(firm.source, FirmSource::JobTech { .. }) {
            reasons.push("query:soft_swedish".into());
        } else {
            score -= 6.0;
            reasons.push("query:weak".into());
        }
    }

    apply_qualify_prior(firm, &mut score, &mut reasons);

    let (profile_boost, profile_reason) = profile_title_boost(title);
    score += profile_boost;
    if let Some(reason) = profile_reason {
        reasons.push(reason);
    }

    let (mismatch_penalty, mismatch_reason) = profile_mismatch_penalty(title);
    score += mismatch_penalty;
    if let Some(reason) = mismatch_reason {
        reasons.push(reason);
    }

    (score, reasons, texas, terafab)
}

fn finish_lead(
    firm: &FirmDef,
    source: &str,
    external_id: String,
    title: String,
    location: String,
    absolute_url: String,
    department: Option<String>,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    if firm.mixed_sw_hw_only
        && !is_mixed_software_hardware(&title, department.as_deref().unwrap_or(""))
    {
        return None;
    }
    let soft_jobtech = matches!(firm.source, FirmSource::JobTech { .. });
    if !soft_jobtech && !query_matches(&title, &location, filter.q.as_deref()) {
        return None;
    }
    let (rank_score, rank_reasons, texas_match, terafab_adjacent) = score_lead(
        firm,
        &title,
        &location,
        filter.q.as_deref(),
        filter.terafab_bias,
    );
    if rank_reasons
        .iter()
        .any(|reason| reason == "not_stockholm_workable")
    {
        return None;
    }
    let is_bridge_se = matches!(firm.source, FirmSource::JobTech { .. });
    if filter.texas_only && !texas_match && !is_bridge_se {
        return None;
    }
    Some(MissionFirmLead {
        firm_id: firm.id.into(),
        firm_label: firm.label.into(),
        source: source.into(),
        external_id,
        title,
        location,
        absolute_url,
        department,
        rank_score,
        rank_reasons,
        texas_match,
        terafab_adjacent,
        already_in_db: false,
        opportunity_id: None,
    })
}

async fn fetch_greenhouse_jobs(
    client: &reqwest::Client,
    board: &str,
) -> Result<Vec<Value>, String> {
    let url = format!("{GH_BASE}/{board}/jobs");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Greenhouse {board}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Greenhouse {board} HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Greenhouse {board} JSON: {e}"))?;
    Ok(body
        .get("jobs")
        .and_then(|j| j.as_array())
        .cloned()
        .unwrap_or_default())
}

async fn fetch_lever_jobs(client: &reqwest::Client, site: &str) -> Result<Vec<Value>, String> {
    let url = format!("{LEVER_BASE}/{site}?mode=json");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Lever {site}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Lever {site} HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Lever {site} JSON: {e}"))?;
    Ok(body.as_array().cloned().unwrap_or_default())
}

async fn fetch_ashby_jobs(client: &reqwest::Client, board: &str) -> Result<Vec<Value>, String> {
    let url = format!("{ASHBY_BASE}/{board}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Ashby {board}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Ashby {board} HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Ashby {board} JSON: {e}"))?;
    Ok(body
        .get("jobs")
        .and_then(|j| j.as_array())
        .cloned()
        .unwrap_or_default())
}

async fn fetch_jobtech_employer(
    client: &reqwest::Client,
    org_number: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let url = format!(
        "{JOBSEARCH_BASE}/search?limit={limit}&employer={}",
        urlencoding::encode(org_number)
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("JobTech: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("JobTech HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("JobTech JSON: {e}"))?;
    Ok(body
        .get("hits")
        .and_then(|h| h.as_array())
        .cloned()
        .unwrap_or_default())
}

fn lead_from_greenhouse(
    firm: &FirmDef,
    job: &Value,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    let id = job.get("id").map(|v| match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    })?;
    if id.is_empty() {
        return None;
    }
    let title = job.get("title")?.as_str()?.trim().to_string();
    let location = job
        .get("location")
        .and_then(|l| l.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let absolute_url = job.get("absolute_url")?.as_str()?.trim().to_string();
    if absolute_url.is_empty() {
        return None;
    }
    let department = job
        .get("departments")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|d| d.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    finish_lead(
        firm,
        "greenhouse",
        id,
        title,
        location,
        absolute_url,
        department,
        filter,
    )
}

fn lead_from_lever(
    firm: &FirmDef,
    job: &Value,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    let id = job.get("id")?.as_str()?.to_string();
    let title = job.get("text")?.as_str()?.trim().to_string();
    let cats = job.get("categories");
    let location = cats
        .and_then(|c| c.get("location"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let department = cats
        .and_then(|c| c.get("team").or_else(|| c.get("department")))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let absolute_url = job
        .get("hostedUrl")
        .or_else(|| job.get("applyUrl"))
        .and_then(|v| v.as_str())?
        .to_string();
    finish_lead(
        firm,
        "lever",
        id,
        title,
        location,
        absolute_url,
        department,
        filter,
    )
}

fn lead_from_ashby(
    firm: &FirmDef,
    job: &Value,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    let id = job
        .get("id")
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .filter(|s| !s.is_empty())?;
    let title = job.get("title")?.as_str()?.trim().to_string();
    let location = job
        .get("location")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let department = job
        .get("department")
        .or_else(|| job.get("team"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let absolute_url = job
        .get("jobUrl")
        .or_else(|| job.get("applyUrl"))
        .and_then(|v| v.as_str())?
        .to_string();
    finish_lead(
        firm,
        "ashby",
        id,
        title,
        location,
        absolute_url,
        department,
        filter,
    )
}

fn lead_from_jobtech(
    firm: &FirmDef,
    hit: &Value,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    let ad_id = hit.get("id").map(|v| match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    })?;
    if ad_id.is_empty() {
        return None;
    }
    let title = hit
        .get("headline")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .trim()
        .to_string();
    let municipality = hit
        .get("workplace_address")
        .and_then(|a| a.get("municipality"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let location = if municipality.is_empty() {
        "Sweden".into()
    } else {
        format!("{municipality}, Sweden")
    };
    let absolute_url = hit
        .get("webpage_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://arbetsformedlingen.se/platsbanken/annonser/{ad_id}"));
    let department = hit
        .get("occupation")
        .and_then(|o| o.get("label"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    finish_lead(
        firm,
        "jobtech",
        ad_id,
        title,
        location,
        absolute_url,
        department,
        filter,
    )
}

fn tesla_json_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("data/mission-firms/tesla.jobs.json"));
        out.push(cwd.join("data/mission-firms/tesla.jobs.sample.json"));
        out.push(cwd.join("../data/mission-firms/tesla.jobs.json"));
        out.push(cwd.join("../data/mission-firms/tesla.jobs.sample.json"));
    }
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../data/mission-firms/tesla.jobs.json");
    out.push(p.clone());
    p.set_file_name("tesla.jobs.sample.json");
    out.push(p);
    out
}

fn extract_tesla_listings(root: &Value) -> Vec<Value> {
    for key in ["listings", "results", "jobs", "data", "positions"] {
        if let Some(arr) = root.get(key).and_then(|v| v.as_array()) {
            return arr.clone();
        }
    }
    root.as_array().cloned().unwrap_or_default()
}

fn read_tesla_json_file(path: &std::path::Path) -> Result<Vec<Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let root: Value = serde_json::from_str(&text).map_err(|e| format!("Tesla JSON: {e}"))?;
    Ok(extract_tesla_listings(&root))
}

pub async fn load_tesla_listings(client: &reqwest::Client) -> Result<Vec<Value>, String> {
    match client
        .get(TESLA_CAREERS_STATE)
        .header("Accept", "application/json")
        .header("Referer", "https://www.tesla.com/careers/search/")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(root) = resp.json::<Value>().await {
                let listings = extract_tesla_listings(&root);
                if !listings.is_empty() {
                    return Ok(listings);
                }
            }
        }
        _ => {}
    }
    for path in tesla_json_candidates() {
        if path.is_file() {
            let listings = read_tesla_json_file(&path)?;
            if !listings.is_empty() {
                return Ok(listings);
            }
        }
    }
    Err(
        "Tesla careers API blocked. Save cua-api/state JSON to data/mission-firms/tesla.jobs.json or keep sample."
            .into(),
    )
}

fn tesla_field(job: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = job
            .get(*k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_string());
        }
    }
    None
}

fn lead_from_tesla(
    firm: &FirmDef,
    job: &Value,
    filter: &MissionFirmFilter,
) -> Option<MissionFirmLead> {
    let title = tesla_field(job, &["title", "t", "jobTitle", "name"])?;
    let location = tesla_field(job, &["location", "l", "loc", "city"]).unwrap_or_default();
    let department = tesla_field(job, &["department", "dp", "team", "family"]);
    let id = job
        .get("id")
        .map(|v| match v {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.clone(),
            _ => String::new(),
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("tesla-{}", title.chars().take(24).collect::<String>()));
    let absolute_url = tesla_field(job, &["absolute_url", "url", "applyUrl", "jobUrl"])
        .unwrap_or_else(|| {
            format!(
                "https://www.tesla.com/careers/search/?query={}",
                urlencoding::encode(&title)
            )
        });
    finish_lead(
        firm,
        "tesla",
        id,
        title,
        location,
        absolute_url,
        department,
        filter,
    )
}

fn map_fetched_jobs(
    result: Result<Vec<Value>, String>,
    firm_id: &str,
    source: &str,
    map_one: impl Fn(Value) -> Option<MissionFirmLead>,
) -> Vec<MissionFirmLead> {
    match result {
        Ok(jobs) => jobs.into_iter().filter_map(map_one).collect(),
        Err(error) => {
            eprintln!("[mission_firms] {firm_id} {source} skip: {error}");
            Vec::new()
        }
    }
}

async fn fetch_firm_leads(
    client: &reqwest::Client,
    firm: &FirmDef,
    filter: &MissionFirmFilter,
) -> Vec<MissionFirmLead> {
    match firm.source {
        FirmSource::Greenhouse { board } => map_fetched_jobs(
            fetch_greenhouse_jobs(client, board).await,
            firm.id,
            "greenhouse",
            |job| lead_from_greenhouse(firm, &job, filter),
        ),
        FirmSource::Lever { site } => map_fetched_jobs(
            fetch_lever_jobs(client, site).await,
            firm.id,
            "lever",
            |job| lead_from_lever(firm, &job, filter),
        ),
        FirmSource::Ashby { board } => map_fetched_jobs(
            fetch_ashby_jobs(client, board).await,
            firm.id,
            "ashby",
            |job| lead_from_ashby(firm, &job, filter),
        ),
        FirmSource::JobTech { org_number } => map_fetched_jobs(
            fetch_jobtech_employer(client, org_number, 100).await,
            firm.id,
            "jobtech",
            |hit| lead_from_jobtech(firm, &hit, filter),
        ),
        FirmSource::TeslaLocal => {
            map_fetched_jobs(load_tesla_listings(client).await, firm.id, "tesla", |job| {
                lead_from_tesla(firm, &job, filter)
            })
        }
    }
}

fn merge_firm_buckets(
    mut buckets: Vec<Vec<MissionFirmLead>>,
    limit: usize,
) -> Vec<MissionFirmLead> {
    if buckets.is_empty() {
        return Vec::new();
    }
    for bucket in &mut buckets {
        bucket.sort_by(|a, b| {
            b.rank_score
                .partial_cmp(&a.rank_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.external_id.cmp(&b.external_id))
        });
    }
    let firm_count = buckets.iter().filter(|b| !b.is_empty()).count().max(1);
    let per_firm = (limit / firm_count).clamp(5, 35);
    let mut out = Vec::new();
    let mut leftovers = Vec::new();
    for bucket in buckets {
        let mut iter = bucket.into_iter();
        for lead in iter.by_ref().take(per_firm) {
            out.push(lead);
        }
        leftovers.extend(iter);
    }
    leftovers.sort_by(|a, b| {
        b.rank_score
            .partial_cmp(&a.rank_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for lead in leftovers {
        if out.len() >= limit {
            break;
        }
        out.push(lead);
    }
    out.sort_by(|a, b| {
        b.rank_score
            .partial_cmp(&a.rank_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.firm_id.cmp(&b.firm_id))
            .then_with(|| a.external_id.cmp(&b.external_id))
    });
    out
}

fn leads_from_pool_for_filter(
    pool: &SearchPoolCache,
    firms: &[&FirmDef],
    filter: &MissionFirmFilter,
) -> Vec<Vec<MissionFirmLead>> {
    let firm_ids: HashSet<&str> = firms.iter().map(|f| f.id).collect();
    let mut by_firm: HashMap<String, Vec<MissionFirmLead>> = HashMap::new();
    for lead in pool.leads.values() {
        if !firm_ids.contains(lead.firm_id.as_str()) {
            continue;
        }
        let soft = lead.source == "jobtech";
        if !soft && !query_matches(&lead.title, &lead.location, filter.q.as_deref()) {
            continue;
        }
        if filter.texas_only && !lead.texas_match && !soft {
            continue;
        }
        // Re-score lightly for current terafab_bias / query
        let mut scored = lead.clone();
        if let Some(def) = firm_by_id(&lead.firm_id) {
            let (rank_score, rank_reasons, texas_match, terafab_adjacent) = score_lead(
                def,
                &lead.title,
                &lead.location,
                filter.q.as_deref(),
                filter.terafab_bias,
            );
            scored.rank_score = rank_score;
            scored.rank_reasons = rank_reasons;
            scored.texas_match = texas_match;
            scored.terafab_adjacent = terafab_adjacent;
        }
        if scored
            .rank_reasons
            .iter()
            .any(|reason| reason == "not_stockholm_workable")
        {
            continue;
        }
        by_firm
            .entry(lead.firm_id.clone())
            .or_default()
            .push(scored);
    }
    by_firm.into_values().collect()
}

fn firms_for_filter(filter: &MissionFirmFilter) -> Vec<&'static FirmDef> {
    let blank = filter.firms.iter().all(|firm| firm.trim().is_empty());
    if blank && crate::product_lane::is_product_lane_query(filter.q.as_deref()) {
        return crate::product_lane::FIRM_IDS
            .iter()
            .filter_map(|id| firm_by_id(id))
            .collect();
    }
    parse_firm_ids(&filter.firms)
}

/// Read `search_pool.json` and filter/score leads — no HTTP, no pool mutation.
pub fn list_cached_mission_leads(filter: &MissionFirmFilter) -> Vec<MissionFirmLead> {
    let firms = firms_for_filter(filter);
    let key = query_cache_key(filter, &firms);
    let pool = load_search_pool();
    eprintln!(
        "[mission_firms] list cached for query key `{key}` ({} leads in pool)",
        pool.leads.len()
    );
    let buckets = leads_from_pool_for_filter(&pool, &firms, filter);
    let limit = filter.limit.unwrap_or(100).clamp(1, 250);
    merge_firm_buckets(buckets, limit)
}

pub async fn search_mission_firms(
    filter: &MissionFirmFilter,
) -> Result<Vec<MissionFirmLead>, String> {
    let firms = firms_for_filter(filter);
    let key = query_cache_key(filter, &firms);
    let mut pool = load_search_pool();
    pool.version = SEARCH_CACHE_VERSION;

    if filter.force_refresh {
        let client = http_client()?;
        eprintln!(
            "[mission_firms] fetch+append for query key `{key}` (pool had {} leads)",
            pool.leads.len()
        );
        for firm in &firms {
            let fetched = fetch_firm_leads(&client, firm, filter).await;
            for lead in fetched {
                pool.leads.insert(lead.cache_key(), lead);
            }
        }
        pool.fetched_query_keys.insert(key.clone());
        let _ = now_secs();
        save_search_pool(&pool);
    } else if pool.fetched_query_keys.contains(&key) {
        eprintln!(
            "[mission_firms] cache hit for query key `{key}` ({} leads in pool)",
            pool.leads.len()
        );
    } else {
        eprintln!(
            "[mission_firms] cache-only filter for query key `{key}` ({} leads in pool, no fetch)",
            pool.leads.len()
        );
    }

    let buckets = leads_from_pool_for_filter(&pool, &firms, filter);
    let limit = filter.limit.unwrap_or(100).clamp(1, 250);
    Ok(merge_firm_buckets(buckets, limit))
}

pub fn mark_already_in_db(leads: &mut [MissionFirmLead], known: &[(String, i64)]) {
    for lead in leads.iter_mut() {
        if let Some((_, id)) = known.iter().find(|(url, _)| url == &lead.absolute_url) {
            lead.already_in_db = true;
            lead.opportunity_id = Some(*id);
        }
    }
}

pub async fn fetch_greenhouse_job_jd(
    board: &str,
    job_id: &str,
) -> Result<(String, String, String, String), String> {
    let client = http_client()?;
    let url = format!("{GH_BASE}/{board}/jobs/{}", urlencoding::encode(job_id));
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Greenhouse job: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Greenhouse job HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Greenhouse job JSON: {e}"))?;
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Role")
        .to_string();
    let location = body
        .get("location")
        .and_then(|l| l.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let absolute_url = body
        .get("absolute_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let content_html = body
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let content_text = strip_html_light(&content_html);
    let jd = format!(
        "# {title}\nLocation: {location}\nURL: {absolute_url}\nBoard: {board}\nJob id: {job_id}\n\n{content_text}"
    );
    Ok((title, location, absolute_url, jd))
}

pub async fn fetch_lever_job_jd(
    site: &str,
    job_id: &str,
) -> Result<(String, String, String, String), String> {
    let client = http_client()?;
    let url = format!("{LEVER_BASE}/{site}/{}", urlencoding::encode(job_id));
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Lever job: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Lever job HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Lever job JSON: {e}"))?;
    let title = body
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("Role")
        .to_string();
    let location = body
        .get("categories")
        .and_then(|c| c.get("location"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let absolute_url = body
        .get("hostedUrl")
        .or_else(|| body.get("applyUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let desc = body
        .get("descriptionPlain")
        .or_else(|| body.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let jd = format!(
        "# {title}\nLocation: {location}\nURL: {absolute_url}\nLever: {site}\nId: {job_id}\n\n{desc}"
    );
    Ok((title, location, absolute_url, jd))
}

pub async fn fetch_ashby_job_jd(
    board: &str,
    job_id: &str,
    absolute_url_hint: Option<&str>,
) -> Result<(String, String, String, String), String> {
    let client = http_client()?;
    let jobs = fetch_ashby_jobs(&client, board).await?;
    let job = jobs
        .iter()
        .find(|j| {
            let id = j.get("id").map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            });
            id.as_deref() == Some(job_id)
        })
        .ok_or_else(|| format!("Ashby job {job_id} not on board {board}"))?;
    let title = job
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Role")
        .to_string();
    let location = job
        .get("location")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let absolute_url = job
        .get("jobUrl")
        .or_else(|| job.get("applyUrl"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| absolute_url_hint.map(|s| s.to_string()))
        .unwrap_or_default();
    let desc = job
        .get("descriptionPlain")
        .or_else(|| job.get("descriptionHtml"))
        .and_then(|v| v.as_str())
        .map(strip_html_light)
        .unwrap_or_default();
    let jd = format!(
        "# {title}\nLocation: {location}\nURL: {absolute_url}\nAshby: {board}\nId: {job_id}\n\n{desc}"
    );
    Ok((title, location, absolute_url, jd))
}

pub fn resolve_tesla_job_for_import(
    external_id: &str,
    absolute_url_hint: Option<&str>,
) -> Result<(String, String, String, String), String> {
    let mut listings = None;
    for path in tesla_json_candidates() {
        if path.is_file() {
            listings = Some(read_tesla_json_file(&path)?);
            break;
        }
    }
    let listings = listings.ok_or_else(|| {
        "Tesla listing file missing — save cua-api/state JSON to data/mission-firms/tesla.jobs.json"
            .to_string()
    })?;
    let job = listings
        .iter()
        .find(|j| {
            let id = j.get("id").map(|v| match v {
                Value::Number(n) => n.to_string(),
                Value::String(s) => s.clone(),
                _ => String::new(),
            });
            id.as_deref() == Some(external_id)
        })
        .ok_or_else(|| format!("Tesla job id {external_id} not in local dump"))?;
    let title = tesla_field(job, &["title", "t", "jobTitle", "name"])
        .unwrap_or_else(|| "Tesla role".into());
    let location = tesla_field(job, &["location", "l", "loc", "city"]).unwrap_or_default();
    let url = tesla_field(job, &["absolute_url", "url", "applyUrl", "jobUrl"])
        .or_else(|| {
            absolute_url_hint
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| {
            format!(
                "https://www.tesla.com/careers/search/?query={}",
                urlencoding::encode(&title)
            )
        });
    let desc =
        tesla_field(job, &["description", "content", "jobDescription", "d"]).unwrap_or_default();
    let dept = tesla_field(job, &["department", "dp", "team"]).unwrap_or_default();
    let jd = format!(
        "# {title}\nCompany: Tesla\nDepartment: {dept}\nLocation: {location}\nURL: {url}\nId: {external_id}\n\n{desc}"
    );
    Ok((title, "Tesla".into(), url, jd))
}

/// Resolve Greenhouse board token for a firm id (import path).
pub fn greenhouse_board_for_firm(firm_id: &str) -> Option<&'static str> {
    match firm_by_id(firm_id)?.source {
        FirmSource::Greenhouse { board } => Some(board),
        _ => None,
    }
}

pub fn lever_site_for_firm(firm_id: &str) -> Option<&'static str> {
    match firm_by_id(firm_id)?.source {
        FirmSource::Lever { site } => Some(site),
        _ => None,
    }
}

pub fn ashby_board_for_firm(firm_id: &str) -> Option<&'static str> {
    match firm_by_id(firm_id)?.source {
        FirmSource::Ashby { board } => Some(board),
        _ => None,
    }
}

pub fn firm_label(firm_id: &str) -> String {
    firm_by_id(firm_id)
        .map(|f| f.label.to_string())
        .unwrap_or_else(|| firm_id.to_string())
}

fn strip_html_light(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_reject_does_not_lower_spacexai_prior_specific_feedback_does() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::qualify_policy::set_test_dir(None);
            }
        }
        let _reset = Reset;
        let tmp = tempfile::tempdir().expect("temp");
        crate::qualify_policy::set_test_dir(Some(tmp.path().to_path_buf()));
        crate::qualify_policy::apply_logged_outcome(
            17,
            Some("xAI"),
            Some("rejected"),
            Some("paper reject"),
        )
        .expect("prior");
        let firm = firm_by_id("spacexai").expect("firm");
        assert_eq!(qualify_prior_delta(firm), 0);
        crate::qualify_policy::apply_logged_outcome(
            17,
            Some("xAI"),
            Some("rejected"),
            Some("feedback: not a fit for the staff role; lacking production experience the panel asked about"),
        )
        .expect("specific prior");
        assert_eq!(qualify_prior_delta(firm), -8);
    }

    #[test]
    fn extract_packet_boost_terms_skips_stub() {
        assert!(extract_packet_boost_terms("Configure your CV summary").is_empty());
    }

    #[test]
    fn extract_packet_boost_terms_picks_nouns() {
        let terms = extract_packet_boost_terms(
            "Senior TypeScript engineer; Rust systems; Playwright automation.",
        );
        assert!(terms.iter().any(|t| t.contains("typescript")));
        assert!(terms.iter().any(|t| t.contains("rust")));
    }

    #[test]
    fn packet_boost_terms_match_title() {
        let terms = extract_packet_boost_terms("Senior kubernetes platform engineer");
        let hay = "platform engineer kubernetes".to_ascii_lowercase();
        let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
        assert!(hits >= 1);
    }

    #[test]
    fn query_key_stable() {
        let firms = parse_firm_ids(&["einride".into(), "spacexai".into()]);
        let filter = MissionFirmFilter {
            q: Some("  AutonomOUS  ".into()),
            firms: vec!["einride".into(), "spacexai".into()],
            ..Default::default()
        };
        let k = query_cache_key(&filter, &firms);
        assert_eq!(k, "autonomous|einride,spacexai");
    }

    #[test]
    fn append_pool_dedupes_by_cache_key() {
        let mut pool = SearchPoolCache {
            version: 1,
            fetched_query_keys: HashSet::new(),
            leads: HashMap::new(),
        };
        let lead = MissionFirmLead {
            firm_id: "spacexai".into(),
            firm_label: "SpaceXAI".into(),
            source: "greenhouse".into(),
            external_id: "1".into(),
            title: "SWE".into(),
            location: "PA".into(),
            absolute_url: "https://example.test/1".into(),
            department: None,
            rank_score: 10.0,
            rank_reasons: vec![],
            texas_match: false,
            terafab_adjacent: false,
            already_in_db: false,
            opportunity_id: None,
        };
        let key = lead.cache_key();
        pool.leads.insert(key.clone(), lead.clone());
        pool.leads.insert(key, {
            let mut l2 = lead;
            l2.title = "SWE updated".into();
            l2
        });
        assert_eq!(pool.leads.len(), 1);
        assert_eq!(pool.leads.values().next().unwrap().title, "SWE updated");
    }

    #[test]
    fn merge_keeps_swedish_when_spacexai_dominates() {
        let mut spacexai = Vec::new();
        for i in 0..50 {
            spacexai.push(MissionFirmLead {
                firm_id: "spacexai".into(),
                firm_label: "SpaceXAI".into(),
                source: "greenhouse".into(),
                external_id: format!("x{i}"),
                title: format!("Role {i}"),
                location: "Palo Alto, CA".into(),
                absolute_url: format!("https://example.test/x/{i}"),
                department: None,
                rank_score: 90.0,
                rank_reasons: vec![],
                texas_match: false,
                terafab_adjacent: false,
                already_in_db: false,
                opportunity_id: None,
            });
        }
        let ericsson = vec![MissionFirmLead {
            firm_id: "ericsson".into(),
            firm_label: "Ericsson".into(),
            source: "jobtech".into(),
            external_id: "e1".into(),
            title: "Baseband Developer".into(),
            location: "Stockholm, Sweden".into(),
            absolute_url: "https://example.test/e/1".into(),
            department: None,
            rank_score: 30.0,
            rank_reasons: vec![],
            texas_match: false,
            terafab_adjacent: false,
            already_in_db: false,
            opportunity_id: None,
        }];
        let merged = merge_firm_buckets(vec![spacexai, ericsson], 20);
        assert!(merged.iter().any(|l| l.firm_id == "ericsson"));
    }

    #[test]
    fn tesla_keeps_mixed_sw_hw_only() {
        assert!(is_mixed_software_hardware(
            "Firmware Engineer, Vehicle Controls",
            "Vehicle Software"
        ));
        assert!(!is_mixed_software_hardware(
            "Backend Software Engineer",
            "Cloud Services"
        ));
    }

    #[test]
    fn registry_resolves_aliases() {
        assert_eq!(firm_by_id("xai").unwrap().id, "spacexai");
        assert_eq!(firm_by_id("1x").unwrap().id, "onex");
        assert!(firm_by_id("spotify").is_some());
        assert!(firm_by_id("volvo_cars").is_some());
    }

    #[test]
    fn unknown_firm_list_does_not_replay_defaults() {
        let parsed = parse_firm_ids(&["not_a_real_firm".into()]);
        assert!(parsed.is_empty());
        let defaults = parse_firm_ids(&[]);
        assert!(!defaults.is_empty());
    }

    #[test]
    fn list_cached_filters_pool_without_query_key_gate() {
        let mut pool = SearchPoolCache {
            version: 1,
            fetched_query_keys: HashSet::new(),
            leads: HashMap::new(),
        };
        let lead = MissionFirmLead {
            firm_id: "ericsson".into(),
            firm_label: "Ericsson".into(),
            source: "jobtech".into(),
            external_id: "e1".into(),
            title: "Rust Platform Engineer".into(),
            location: "Stockholm".into(),
            absolute_url: "https://example.test/e/1".into(),
            department: None,
            rank_score: 30.0,
            rank_reasons: vec![],
            texas_match: false,
            terafab_adjacent: false,
            already_in_db: false,
            opportunity_id: None,
        };
        pool.leads.insert(lead.cache_key(), lead);
        let firms = parse_firm_ids(&["ericsson".into()]);
        let filter = MissionFirmFilter {
            q: Some("rust".into()),
            firms: vec!["ericsson".into()],
            ..Default::default()
        };
        let key = query_cache_key(&filter, &firms);
        assert!(!pool.fetched_query_keys.contains(&key));
        let buckets = leads_from_pool_for_filter(&pool, &firms, &filter);
        let out = merge_firm_buckets(buckets, 100);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Rust Platform Engineer");
    }

    #[test]
    fn product_lane_query_keeps_titles_and_skips_default_firm_ids() {
        assert!(query_matches(
            "Senior Fullstack Engineer",
            "Europe",
            Some("lane:product")
        ));
        assert!(!query_matches(
            "Account Executive",
            "London",
            Some("lane:product")
        ));
        assert!(!query_matches(
            "Senior Fullstack Engineer",
            "Europe",
            Some("lane:product typescript")
        ));
        assert!(query_matches(
            "Senior TypeScript Engineer",
            "Europe",
            Some("lane:product typescript")
        ));
        let tmp = tempfile::tempdir().expect("temp");
        let ids = {
            let _lock = crate::operator_pack::lock_test_fixtures();
            crate::rank_config::set_test_config(None);
            crate::rank_config::set_test_dir(Some(tmp.path().to_path_buf()));
            default_firm_ids()
        };
        assert!(ids.iter().any(|id| id == "spacexai"));
        assert!(ids.iter().any(|id| id == "spotify"));
        assert!(!ids.iter().any(|id| id == "linear"));
        assert!(!ids.iter().any(|id| id == "doctolib"));
        assert_eq!(firm_by_id("linear").unwrap().label, "Linear");
        assert_eq!(firm_by_id("elevenlabs").unwrap().id, "elevenlabs");
        assert!(ashby_board_for_firm("modal").is_some());
        assert!(greenhouse_board_for_firm("intercom").is_some());
    }

    #[test]
    fn product_lane_does_not_take_fortress_or_durability_hits() {
        let tmp = tempfile::tempdir().expect("temp");
        let packs = tmp.path().join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::write(
            packs.join("universe.json"),
            r#"{"algorithm_version":"v1","scored_at":"2026-10-03T00:00:00Z","firms":[
                {"id":"abb","name":"ABB","hq":"CH","depth_geo":"europe","product_class":"industrial","theater_saas":false,"product_moat":4,"ai_tsunami":3,"fortress":4,"hiring_signal":3,"spacexai_vector":2},
                {"id":"spotify","name":"Spotify","hq":"SE","depth_geo":"sweden","product_class":"audio","theater_saas":true,"product_moat":4,"ai_tsunami":3,"fortress":3,"hiring_signal":3,"spacexai_vector":1}
            ]}"#,
        )
        .unwrap();
        let _lock = crate::operator_pack::lock_test_fixtures();
        crate::rank_config::set_test_config(None);
        crate::operator_pack::set_test_packs_dir(Some(packs));
        crate::rank_config::set_test_dir(Some(tmp.path().to_path_buf()));

        let abb = firm_by_id("abb").unwrap();
        let (default_score, default_reasons, _, _) =
            score_lead(abb, "Senior Software Engineer", "Zurich", None, false);
        assert!(default_reasons
            .iter()
            .any(|reason| reason == "firm:fortress_industrial"));
        assert!(default_reasons
            .iter()
            .any(|reason| reason.starts_with("durability:")));

        let (product_score, product_reasons, texas, terafab) = score_lead(
            abb,
            "Semiconductor Engineer",
            "Austin, TX",
            Some("lane:product"),
            true,
        );
        assert_eq!(product_score, -100.0);
        assert!(product_reasons
            .iter()
            .any(|reason| reason == "not_stockholm_workable"));
        assert!(product_reasons.iter().all(|reason| {
            reason != "america_eu"
                && reason != "not_engineering"
                && !reason.starts_with("profile_hits:")
        }));
        assert!(texas);
        assert!(terafab);
        assert!(product_reasons.iter().all(|reason| {
            !reason.contains("fortress")
                && !reason.starts_with("durability")
                && reason != "geo:texas"
                && reason != "theme:terafab_adjacent"
                && reason != "firm:theater_saas"
        }));
        assert!(product_score < default_score);

        let spotify = firm_by_id("spotify").unwrap();
        let (_, saas_reasons, _, _) = score_lead(
            spotify,
            "Senior Fullstack Engineer",
            "Stockholm",
            None,
            false,
        );
        assert!(saas_reasons
            .iter()
            .any(|reason| reason == "firm:theater_saas"));
        assert!(saas_reasons
            .iter()
            .any(|reason| reason.starts_with("durability_exclude")));
        let (lane_score, lane_reasons, _, _) = score_lead(
            spotify,
            "Senior Fullstack Engineer",
            "Stockholm",
            Some("lane:product"),
            false,
        );
        assert_eq!(lane_score, 113.0);
        assert!(lane_reasons.iter().any(|reason| reason == "product_team"));
        assert!(lane_reasons.iter().any(|reason| reason == "eu_moat:GDPR"));
        assert!(lane_reasons.iter().any(|reason| reason == "profile_hits:2"));
        assert!(lane_reasons.iter().all(|reason| reason != "america_eu"));
        assert!(lane_reasons.iter().all(|reason| {
            !reason.contains("fortress")
                && !reason.starts_with("durability")
                && reason != "firm:theater_saas"
        }));
    }

    #[test]
    fn product_lane_scores_engineering_titles_and_stockholm_work() {
        let stripe = firm_by_id("stripe").unwrap();
        let (london, london_reasons, _, _) = score_lead(
            stripe,
            "Senior Software Engineer",
            "London",
            Some("lane:product"),
            false,
        );
        let (onsite, onsite_reasons, _, _) = score_lead(
            stripe,
            "Senior Software Engineer",
            "San Francisco, CA",
            Some("lane:product"),
            false,
        );
        let (exec, exec_reasons, _, _) = score_lead(
            stripe,
            "Account Executive",
            "London",
            Some("lane:product"),
            false,
        );
        let (fullstack, fullstack_reasons, _, _) = score_lead(
            stripe,
            "Senior Fullstack Engineer",
            "London",
            Some("lane:product"),
            false,
        );
        assert_eq!(london, 113.0);
        assert_eq!(onsite, 13.0);
        assert!(london > onsite);
        assert!(london_reasons.iter().any(|reason| reason == "america_eu"));
        assert!(london_reasons
            .iter()
            .any(|reason| reason == "profile_hits:2"));
        assert!(onsite_reasons
            .iter()
            .any(|reason| reason == "not_stockholm_workable"));
        assert!(onsite_reasons.iter().all(|reason| reason != "america_eu"));
        assert_eq!(exec, 5.0);
        assert!(exec_reasons
            .iter()
            .any(|reason| reason == "not_engineering"));
        assert!(exec_reasons.iter().any(|reason| reason == "america_eu"));
        assert_eq!(fullstack, 113.0);
        assert!(fullstack > exec);
        assert!(fullstack_reasons
            .iter()
            .any(|reason| reason == "profile_hits:2"));
        assert!(query_matches(
            "Senior Fullstack Engineer",
            "London",
            Some("lane:product")
        ));
        assert!(query_matches(
            "Backend Developer",
            "London",
            Some("lane:product")
        ));
        assert!(query_matches("FDE", "London", Some("lane:product")));
        assert!(query_matches(
            "Forward Deployed Specialist",
            "London",
            Some("lane:product")
        ));
        assert!(!query_matches(
            "Account Executive",
            "London",
            Some("lane:product")
        ));

        let open = firms_for_filter(&MissionFirmFilter {
            q: Some("lane:product".into()),
            ..Default::default()
        });
        let ids: Vec<&str> = open.iter().map(|firm| firm.id).collect();
        assert_eq!(ids, crate::product_lane::FIRM_IDS);
        let stripe_only = firms_for_filter(&MissionFirmFilter {
            q: Some("lane:product".into()),
            firms: vec!["stripe".into()],
            ..Default::default()
        });
        assert_eq!(stripe_only.len(), 1);
        assert_eq!(stripe_only[0].id, "stripe");
        let unknown = firms_for_filter(&MissionFirmFilter {
            q: Some("lane:product".into()),
            firms: vec!["not-a-real-firm".into()],
            ..Default::default()
        });
        assert!(unknown.is_empty());
    }

    #[test]
    fn product_lane_keeps_unknown_locations_and_drops_known_non_eu() {
        let filter = MissionFirmFilter {
            q: Some("lane:product".into()),
            ..Default::default()
        };
        let railway = firm_by_id("railway").unwrap();
        let (global, global_reasons, _, _) = score_lead(
            railway,
            "Senior Software Engineer",
            "Global",
            Some("lane:product"),
            false,
        );
        assert_eq!(global, 68.0);
        assert!(global_reasons
            .iter()
            .any(|reason| reason == "unknown_location"));
        assert!(global_reasons
            .iter()
            .all(|reason| reason != "not_stockholm_workable"));
        let stripe = firm_by_id("stripe").unwrap();
        let (london, _, _, _) = score_lead(
            stripe,
            "Senior Software Engineer",
            "London",
            Some("lane:product"),
            false,
        );
        assert!(london > global);
        let kept = finish_lead(
            railway,
            "ashby",
            "global".into(),
            "Senior Software Engineer".into(),
            "Global".into(),
            "https://example.test/railway".into(),
            None,
            &filter,
        )
        .expect("unknown location stays");
        assert_eq!(kept.rank_score, 68.0);
        assert!(finish_lead(
            firm_by_id("elevenlabs").unwrap(),
            "ashby",
            "uk".into(),
            "Senior Software Engineer".into(),
            "United Kingdom".into(),
            "https://example.test/eleven".into(),
            None,
            &filter,
        )
        .is_some());
        assert!(finish_lead(
            firm_by_id("pleo").unwrap(),
            "ashby",
            "pleo".into(),
            "Senior Software Engineer".into(),
            "UK".into(),
            "https://example.test/pleo".into(),
            None,
            &filter,
        )
        .is_some());
        assert!(finish_lead(
            firm_by_id("doctolib").unwrap(),
            "ashby",
            "nantes".into(),
            "Senior Software Engineer".into(),
            "Nantes".into(),
            "https://example.test/doctolib".into(),
            None,
            &filter,
        )
        .is_some());
        let gitlab = finish_lead(
            firm_by_id("gitlab").unwrap(),
            "greenhouse",
            "uk".into(),
            "Senior Software Engineer".into(),
            "Remote, United Kingdom".into(),
            "https://example.test/gitlab".into(),
            None,
            &filter,
        )
        .expect("united kingdom stays");
        assert!(gitlab
            .rank_reasons
            .iter()
            .any(|reason| reason == "america_eu"));
        assert!(finish_lead(
            stripe,
            "greenhouse",
            "ohio".into(),
            "Senior Software Engineer".into(),
            "Dublin, Ohio, United States".into(),
            "https://example.test/ohio".into(),
            None,
            &filter,
        )
        .is_none());
        assert!(finish_lead(
            stripe,
            "greenhouse",
            "eindhoven".into(),
            "Senior Software Engineer".into(),
            "Eindhoven, NL".into(),
            "https://example.test/eindhoven".into(),
            None,
            &filter,
        )
        .is_some_and(|lead| {
            lead.rank_reasons
                .iter()
                .any(|reason| reason == "america_eu")
                && lead
                    .rank_reasons
                    .iter()
                    .all(|reason| reason != "not_stockholm_workable")
        }));
        assert!(finish_lead(
            stripe,
            "greenhouse",
            "kiel".into(),
            "Senior Software Engineer".into(),
            "Kiel, DE".into(),
            "https://example.test/kiel".into(),
            None,
            &filter,
        )
        .is_some_and(|lead| {
            lead.rank_reasons
                .iter()
                .any(|reason| reason == "unknown_location")
        }));
        assert!(finish_lead(
            stripe,
            "greenhouse",
            "wilmington".into(),
            "Senior Software Engineer".into(),
            "Wilmington, DE".into(),
            "https://example.test/wilmington".into(),
            None,
            &filter,
        )
        .is_none());
    }
}
