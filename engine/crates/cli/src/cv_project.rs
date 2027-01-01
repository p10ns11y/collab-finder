//! Public CV projection: keep only allowlisted fields from a private record.
//! Denied keys (phone, email, home path, street address, and their synonyms)
//! are stripped even when they sit under an allowlisted subtree. A custom
//! `--allowlist` cannot weaken the built-in denials. Paths and field names
//! only in errors; values are never printed.
use regex::Regex;
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub const DEFAULT_ALLOWLIST_JSON: &str = include_str!("../../../cv/public-allowlist.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicAllowlist {
    pub fields: Vec<String>,
    pub always_denied: Vec<String>,
}

/// Normalised key names that are always denied, whatever a custom allowlist says.
/// Keep this as alphanumeric lowercase; `normalize_key` maps synonyms and lookalikes here.
fn builtin_denied_normalized() -> &'static [&'static str] {
    &[
        "phone",
        "phonehint",
        "phonenumber",
        "phoneno",
        "phonenr",
        "phonenum",
        "mobile",
        "mobilephone",
        "mobilenumber",
        "mobileno",
        "tel",
        "telephone",
        "telenumber",
        "cell",
        "cellphone",
        "cellnumber",
        "cellno",
        "email",
        "mail",
        "emailaddress",
        "mailaddress",
        "address",
        "street",
        "streetaddress",
        "homeaddress",
        "addr",
        "home",
        "homepath",
        "homedir",
        "homedirectory",
        "private",
        "privatenotes",
        "salary", // pre-push-allow: field name only, not a money claim
    ]
}

/// Canonical names always merged into `always_denied` so a custom file cannot drop them.
fn builtin_denied_names() -> &'static [&'static str] {
    &[
        "phone",
        "phone_hint",
        "phone_number",
        "mobile",
        "tel",
        "telephone",
        "cell",
        "email",
        "mail",
        "home_path",
        "homePath",
        "home",
        "street",
        "address",
        "private_notes",
        "private",
        "salary", // pre-push-allow: field name only, not a money claim
    ]
}

fn fold_lookalike(c: char) -> char {
    // Common Cyrillic and Greek letters that stand in for Latin in lookalike keys.
    match c {
        'а' | 'α' => 'a',
        'е' | 'ё' | 'ε' => 'e',
        'о' | 'ο' => 'o',
        'р' | 'ρ' => 'p',
        'с' => 'c',
        'х' | 'χ' => 'x',
        'у' | 'γ' => 'y',
        'і' | 'ї' | 'ι' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'һ' => 'h',
        'κ' => 'k',
        'τ' => 't',
        'ν' => 'n',
        'υ' => 'u',
        other => other,
    }
}

fn is_format_char(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFEFF
    )
}

/// NFKC, strip format chars, fold lookalikes, case-fold, keep alphanumeric only.
pub fn normalize_key(k: &str) -> String {
    let stripped: String = k.chars().filter(|c| !is_format_char(*c)).collect();
    stripped.nfkc().flat_map(|c| c.to_lowercase()).map(fold_lookalike).filter(|c| c.is_alphanumeric()).collect()
}

fn path_has_glob(path: &str) -> bool {
    path.chars().any(|c| matches!(c, '*' | '?' | '[' | ']'))
}

fn is_builtin_denied_key(k: &str) -> bool {
    let n = normalize_key(k);
    !n.is_empty() && builtin_denied_normalized().contains(&n.as_str())
}

impl PublicAllowlist {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let fields = v
            .get("fields")
            .and_then(Value::as_array)
            .ok_or("allowlist: fields array required")?
            .iter()
            .map(|x| x.as_str().map(str::to_string).ok_or("allowlist: fields must be strings"))
            .collect::<Result<Vec<_>, _>>()?;
        if fields.is_empty() {
            return Err("allowlist: fields must not be empty".into());
        }
        let always_denied = v
            .get("always_denied")
            .and_then(Value::as_array)
            .ok_or("allowlist: always_denied array required")?
            .iter()
            .map(|x| x.as_str().map(str::to_string).ok_or("allowlist: always_denied must be strings"))
            .collect::<Result<Vec<_>, _>>()?;
        let allow = Self { fields, always_denied }.with_builtin_denials();
        for path in &allow.fields {
            if path_has_glob(path) {
                return Err(format!("allowlist fields must be literal paths, not globs ({path})"));
            }
            for part in path.split('.') {
                if allow.denied_key(part) {
                    return Err(format!("allowlist fields must not include a denied key ({path})"));
                }
            }
        }
        Ok(allow)
    }

    fn with_builtin_denials(mut self) -> Self {
        for name in builtin_denied_names() {
            if !self.always_denied.iter().any(|d| normalize_key(d) == normalize_key(name)) {
                self.always_denied.push((*name).to_string());
            }
        }
        self
    }

    pub fn default_list() -> Self {
        let v: Value = serde_json::from_str(DEFAULT_ALLOWLIST_JSON).expect("bundled allowlist is valid JSON");
        Self::from_json(&v).expect("bundled allowlist is valid")
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{}: not JSON: {e}", path.display()))?;
        Self::from_json(&v)
    }

    fn denied_key(&self, k: &str) -> bool {
        if is_builtin_denied_key(k) {
            return true;
        }
        let n = normalize_key(k);
        !n.is_empty() && self.always_denied.iter().any(|d| normalize_key(d) == n)
    }
}

fn at_path<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = v;
    for part in path.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

fn insert_path(root: &mut Value, path: &str, val: Value) {
    let mut parts = path.split('.').peekable();
    let mut cur = root;
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            if let Value::Object(map) = cur {
                map.insert(part.to_string(), val);
            }
            return;
        }
        if !cur.is_object() {
            *cur = Value::Object(Map::new());
        }
        let map = cur.as_object_mut().expect("object");
        cur = map.entry(part.to_string()).or_insert_with(|| Value::Object(Map::new()));
    }
}

fn strip_denied(v: &Value, allow: &PublicAllowlist) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter().filter(|(k, _)| !allow.denied_key(k)).map(|(k, x)| (k.clone(), strip_denied(x, allow))).collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| strip_denied(x, allow)).collect()),
        other => other.clone(),
    }
}

fn denied_at(v: &Value, allow: &PublicAllowlist, path: &str) -> Option<String> {
    match v {
        Value::Object(m) => m.iter().find_map(|(k, x)| {
            let here = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
            if allow.denied_key(k) {
                Some(here)
            } else {
                denied_at(x, allow, &here)
            }
        }),
        Value::Array(a) => a.iter().enumerate().find_map(|(i, x)| denied_at(x, allow, &format!("{path}[{i}]"))),
        _ => None,
    }
}

fn is_home_path_value(s: &str) -> bool {
    let t = s.trim();
    let unix = |prefix: &str| {
        t.starts_with(prefix)
            && t.as_bytes().get(prefix.len()).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'.')
    };
    unix("/Users/") || unix("/home/")
}

static YEAR_RANGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:19|20)\d{2}\s*[\u{2013}\u{2014}/-]\s*(?:19|20)\d{2}\b").unwrap());
static ISO_DATE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:19|20)\d{2}-\d{2}(?:-\d{2})?\b").unwrap());
static DOT_DATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{1,2}[./]\d{1,2}[./](?:19|20)\d{2}\b").unwrap());
static BARE_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:19|20)\d{2}\b").unwrap());
/// International (+) or trunk (0 / 00), then digits and separators. Aligned with verify.py G9.
/// The regex crate has no look-around, so this is a small scanner instead.
static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b[A-Z0-9._%+\-]+@[A-Z0-9.\-]+\.[A-Z]{2,}\b").unwrap());

fn scrub_safe_dates(s: &str) -> String {
    let s = YEAR_RANGE_RE.replace_all(s, " ");
    let s = ISO_DATE_RE.replace_all(&s, " ");
    let s = DOT_DATE_RE.replace_all(&s, " ");
    BARE_YEAR_RE.replace_all(&s, " ").into_owned()
}

fn phone_boundary_before(chars: &[char], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let prev = chars[i - 1];
    !prev.is_ascii_alphanumeric() && !matches!(prev, '/' | '.' | '+' | '-')
}

fn phone_boundary_after(chars: &[char], j: usize) -> bool {
    chars.get(j).is_none_or(|c| !c.is_ascii_alphanumeric() && *c != '/')
}

fn is_phone_body(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, ' ' | '\u{a0}' | '\t' | '(' | ')' | '.' | '-' | '/')
}

fn is_phone_like_value(s: &str) -> bool {
    let scrubbed = scrub_safe_dates(s);
    let chars: Vec<char> = scrubbed.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let starts_plus = chars[i] == '+';
        let starts_trunk = chars[i] == '0' || (chars[i] == '(' && i + 1 < n && chars[i + 1] == '0');
        if (starts_plus || starts_trunk) && phone_boundary_before(&chars, i) {
            let mut j = i + 1;
            let mut last_digit = if starts_plus { None } else { Some(i) };
            if starts_plus && i + 1 < n && chars[i + 1].is_ascii_digit() {
                last_digit = None; // plus itself is not a digit
            }
            if chars[i].is_ascii_digit() {
                last_digit = Some(i);
            }
            while j < n && is_phone_body(chars[j]) {
                if chars[j].is_ascii_digit() {
                    last_digit = Some(j);
                }
                j += 1;
            }
            if let Some(end_digit) = last_digit {
                let end = end_digit + 1;
                if end > i + 1 && phone_boundary_after(&chars, end) {
                    let digits = chars[i..end].iter().copied().filter(char::is_ascii_digit).count();
                    let min = if starts_plus { 8 } else { 9 };
                    if digits >= min && digits <= 15 {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn normalize_text_for_scan(s: &str) -> String {
    let stripped: String = s.chars().filter(|c| !is_format_char(*c)).collect();
    let nfkc: String = stripped.nfkc().collect();
    let mut out = String::new();
    let mut prev_space = false;
    for c in nfkc.chars() {
        if c.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            prev_space = false;
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_once(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let (Some(h), Some(l)) = (b.get(i + 1).and_then(|c| hex_val(*c)), b.get(i + 2).and_then(|c| hex_val(*c)))
            {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_decode(s: &str) -> String {
    let mut cur = s.to_string();
    for _ in 0..3 {
        let next = percent_decode_once(&cur);
        if next == cur {
            break;
        }
        cur = next;
    }
    cur
}

static AT_BRACKET_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(?:\[at\]|\(at\)|\{at\})\s*").unwrap());
static DOT_BRACKET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*(?:\[dot\]|\(dot\)|\{dot\})\s*").unwrap());
static AT_WORD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+at\s+").unwrap());
static DOT_WORD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+dot\s+").unwrap());
static SPACED_DOT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+\.\s+").unwrap());
static BARE_AT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[^A-Za-z0-9._%+\-])([A-Za-z0-9._%+\-]{1,64})\s+at\s+").unwrap());
static CONTACT_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[\s:;\-])(?:e-?mail|mail|contact|reach(?:\s+me)?|write\s+to)\s*[:;\-]*$").unwrap()
});
static PHONE_LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[^A-Za-z])(phone|tel|mobile|cell|ph)\b[:.\s\-]*").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmailScan {
    Leak,
    WordFormPossible,
    Clean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreetSuffix {
    Gata,
    Vag,
    Grand,
    Torg,
    Alle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KnownAddress {
    stem: String,
    suffix: Option<StreetSuffix>,
    house: String,
    postcode: Option<String>,
}

/// Contact values taken from a private CV source. Callers of `check_public` must
/// pass this explicitly so known-value matching cannot be skipped by accident.
#[derive(Debug, Default, Clone)]
pub struct KnownContacts {
    emails: Vec<String>,
    phones: Vec<String>,
    civics: Vec<String>,
    addresses: Vec<KnownAddress>,
}

impl KnownContacts {
    /// Collect emails, phones, civic numbers and streets from a private record.
    pub fn from_value(v: &Value) -> Self {
        let mut out = Self::default();
        collect_known(v, None, &mut out);
        out
    }

    pub fn is_empty(&self) -> bool {
        self.emails.is_empty() && self.phones.is_empty() && self.civics.is_empty() && self.addresses.is_empty()
    }

    #[cfg(test)]
    fn forms(&self) -> Vec<String> {
        let mut forms = Vec::new();
        for e in &self.emails {
            forms.push(e.clone());
            if let Some((local, domain)) = e.split_once('@') {
                forms.push(format!("{local} at {}", domain.replace('.', " dot ")));
                forms.push(format!("{local} at {}", domain.replace('.', " . ")));
                forms.push(format!("{local}[at]{}", domain.replace('.', "[dot]")));
                forms.push(e.replace('@', "%40"));
            }
        }
        for p in &self.phones {
            forms.push(p.clone());
            forms.push(format!("0{p}"));
            forms.push(format!("46{p}"));
            forms.push(format!("0046{p}"));
            forms.push(format!("+46{p}"));
        }
        for c in &self.civics {
            forms.push(c.clone());
        }
        for a in &self.addresses {
            forms.push(format!("{}{}", a.stem, a.house));
            forms.push(format!("{} {}", a.stem, a.house));
            if let Some(pc) = &a.postcode {
                forms.push(pc.clone());
            }
        }
        forms
    }
}

pub const NO_KNOWN_VALUES_WARN: &str =
    "check-public: --no-known-values set; skipping known-contact matching against the private source";

pub fn missing_known_source_err(blank: bool) -> String {
    if blank {
        "check-public: KANITHANJ_CV_SOURCE is blank; set it to the private CV source, or pass --no-known-values".into()
    } else {
        "check-public: KANITHANJ_CV_SOURCE is unset; set it to the private CV source, or pass --no-known-values".into()
    }
}

fn reveal_bracketed_obfuscation(s: &str) -> String {
    let s = AT_BRACKET_RE.replace_all(s, "@");
    DOT_BRACKET_RE.replace_all(&s, ".").into_owned()
}

fn reveal_word_obfuscation(s: &str) -> String {
    let s = AT_WORD_RE.replace_all(s, "@");
    DOT_WORD_RE.replace_all(&s, ".").into_owned()
}

fn reveal_spaced_dots(s: &str) -> String {
    SPACED_DOT_RE.replace_all(s, ".").into_owned()
}

fn strip_whitespace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn digits_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// National significant digits: strip +46 / 0046 / 46, then a leading trunk 0.
fn national_significant_digits(s: &str) -> String {
    let d = digits_only(s);
    let d = if let Some(rest) = d.strip_prefix("0046") {
        rest.to_string()
    } else if d.starts_with("46") && d.len() >= 11 {
        d[2..].to_string()
    } else if let Some(rest) = d.strip_prefix('0') {
        if d.len() >= 8 {
            rest.to_string()
        } else {
            d
        }
    } else {
        d
    };
    d
}

fn phone_digit_runs(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut j = i;
            let mut digits = String::new();
            while j < chars.len() && (chars[j].is_ascii_digit() || is_phone_body(chars[j]) || chars[j].is_whitespace())
            {
                if chars[j].is_ascii_digit() {
                    digits.push(chars[j]);
                }
                j += 1;
            }
            if digits.len() >= 7 {
                out.push(digits);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn fold_addr_char(c: char) -> char {
    match c {
        'å' | 'Å' | 'ä' | 'Ä' => 'a',
        'ö' | 'Ö' => 'o',
        'é' | 'É' | 'è' | 'È' => 'e',
        other => other,
    }
}

fn expand_suffix_abbreviations(s: &str) -> String {
    // Longer abbreviations first so "gr." is not eaten as "g.".
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        let lower = rest.to_ascii_lowercase();
        let swallowed = if lower.starts_with("gr.") {
            out.push_str(" grand ");
            3
        } else if lower.starts_with("tg.") {
            out.push_str(" torg ");
            3
        } else if lower.starts_with("g.") {
            out.push_str(" gata ");
            2
        } else if lower.starts_with("v.") {
            out.push_str(" vag ");
            2
        } else {
            0
        };
        if swallowed > 0 {
            i += swallowed;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn suffix_from_token(tok: &str) -> Option<StreetSuffix> {
    match tok {
        "gatan" | "gata" | "g" => Some(StreetSuffix::Gata),
        "vagen" | "vag" | "v" => Some(StreetSuffix::Vag),
        "grand" | "granden" | "gr" => Some(StreetSuffix::Grand),
        "torget" | "torg" | "tg" => Some(StreetSuffix::Torg),
        "alle" | "allen" => Some(StreetSuffix::Alle),
        _ => None,
    }
}

fn attached_suffix(tok: &str) -> Option<(String, StreetSuffix)> {
    const ENDS: &[(&str, StreetSuffix)] = &[
        ("gatan", StreetSuffix::Gata),
        ("gata", StreetSuffix::Gata),
        ("vagen", StreetSuffix::Vag),
        ("vag", StreetSuffix::Vag),
        ("granden", StreetSuffix::Grand),
        ("grand", StreetSuffix::Grand),
        ("torget", StreetSuffix::Torg),
        ("torg", StreetSuffix::Torg),
        ("allen", StreetSuffix::Alle),
        ("alle", StreetSuffix::Alle),
    ];
    for (end, suf) in ENDS {
        if tok.len() > end.len() && tok.ends_with(end) {
            return Some((tok[..tok.len() - end.len()].to_string(), *suf));
        }
    }
    None
}

fn normalize_addr_text(s: &str) -> String {
    let folded: String = normalize_text_for_scan(s).chars().map(fold_addr_char).collect();
    let expanded = expand_suffix_abbreviations(&folded.to_lowercase());
    let mut out = String::new();
    for c in expanded.chars() {
        if c.is_alphanumeric() || c.is_whitespace() {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    let mut tokens = Vec::new();
    for tok in out.split_whitespace() {
        if let Some((stem, suf)) = attached_suffix(tok) {
            if !stem.is_empty() {
                tokens.push(stem);
            }
            tokens.push(
                match suf {
                    StreetSuffix::Gata => "gata",
                    StreetSuffix::Vag => "vag",
                    StreetSuffix::Grand => "grand",
                    StreetSuffix::Torg => "torg",
                    StreetSuffix::Alle => "alle",
                }
                .to_string(),
            );
        } else {
            tokens.push(tok.to_string());
        }
    }
    tokens.join(" ")
}

fn is_house_token(tok: &str) -> Option<(String, Option<char>)> {
    let b = tok.as_bytes();
    if b.is_empty() || !b[0].is_ascii_digit() {
        return None;
    }
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let house = tok[..i].to_string();
    if i == b.len() {
        return Some((house, None));
    }
    if i + 1 == b.len() && b[i].is_ascii_alphabetic() {
        return Some((house, Some(tok[i..].chars().next().expect("letter"))));
    }
    None
}

fn take_postcode(tokens: &[String], i: usize) -> Option<(String, usize)> {
    if i >= tokens.len() {
        return None;
    }
    if tokens[i].len() == 5 && tokens[i].bytes().all(|c| c.is_ascii_digit()) {
        return Some((tokens[i].clone(), 1));
    }
    if i + 1 < tokens.len()
        && tokens[i].len() == 3
        && tokens[i].bytes().all(|c| c.is_ascii_digit())
        && tokens[i + 1].len() == 2
        && tokens[i + 1].bytes().all(|c| c.is_ascii_digit())
    {
        return Some((format!("{}{}", tokens[i], tokens[i + 1]), 2));
    }
    None
}

fn street_from_tokens(tokens: &[String]) -> Option<(String, Option<StreetSuffix>)> {
    if tokens.is_empty() {
        return None;
    }
    if let Some(suf) = suffix_from_token(tokens.last()?) {
        let stem: String =
            tokens[..tokens.len() - 1].iter().flat_map(|t| t.chars()).filter(|c| c.is_alphabetic()).collect();
        if !stem.is_empty() {
            return Some((stem, Some(suf)));
        }
    }
    if tokens.len() == 1 {
        if let Some((stem, suf)) = attached_suffix(&tokens[0]) {
            if !stem.is_empty() {
                return Some((stem, Some(suf)));
            }
        }
    }
    let stem: String = tokens.iter().flat_map(|t| t.chars()).filter(|c| c.is_alphabetic()).collect();
    if stem.is_empty() {
        None
    } else {
        Some((stem, None))
    }
}

fn extract_addresses(s: &str) -> Vec<KnownAddress> {
    let tokens: Vec<String> = normalize_addr_text(s).split_whitespace().map(str::to_string).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if let Some((_, eat)) = take_postcode(&tokens, i) {
            i += eat;
            continue;
        }
        if let Some((house, _)) = is_house_token(&tokens[i]) {
            let mut start = i;
            while start > 0
                && is_house_token(&tokens[start - 1]).is_none()
                && take_postcode(&tokens, start - 1).is_none()
                && i - (start - 1) <= 6
            {
                start -= 1;
            }
            if start < i {
                if let Some((stem, suffix)) = street_from_tokens(&tokens[start..i]) {
                    let postcode = take_postcode(&tokens, i + 1).map(|(p, _)| p);
                    out.push(KnownAddress { stem, suffix, house, postcode });
                }
            }
        }
        i += 1;
    }
    out
}

fn parse_known_address(s: &str) -> Option<KnownAddress> {
    extract_addresses(s).into_iter().next()
}

fn address_matches(known: &KnownAddress, cand: &KnownAddress) -> bool {
    if known.stem != cand.stem || known.house != cand.house {
        return false;
    }
    if known.suffix.is_some() && cand.suffix.is_some() && known.suffix != cand.suffix {
        return false;
    }
    if let (Some(k), Some(c)) = (&known.postcode, &cand.postcode) {
        if k != c {
            return false;
        }
    }
    true
}

fn known_address_in(s: &str, known: &KnownAddress) -> bool {
    extract_addresses(s).iter().any(|c| address_matches(known, c))
}

/// NFKC, percent-decode, reveal at/dot (word, bracketed, spaced-literal), lowercase.
fn deobfuscate_text(s: &str) -> String {
    let s = normalize_text_for_scan(s);
    let s = percent_decode(&s);
    let s = reveal_bracketed_obfuscation(&s);
    let s = reveal_word_obfuscation(&s);
    reveal_spaced_dots(&s).to_ascii_lowercase()
}

fn canonical_emails_in(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let decoded = percent_decode(&normalize_text_for_scan(s));
    let views = [decoded.to_ascii_lowercase(), deobfuscate_text(s), strip_whitespace(&deobfuscate_text(s))];
    for view in &views {
        for m in EMAIL_RE.find_iter(view) {
            let e = m.as_str().to_ascii_lowercase();
            if !out.contains(&e) {
                out.push(e);
            }
        }
    }
    out
}

fn is_email_contact_key(n: &str) -> bool {
    matches!(n, "email" | "mail" | "emailaddress" | "mailaddress")
}

fn is_phone_contact_key(n: &str) -> bool {
    builtin_denied_normalized().contains(&n)
        && matches!(
            n,
            "phone"
                | "phonehint"
                | "phonenumber"
                | "phoneno"
                | "phonenr"
                | "phonenum"
                | "mobile"
                | "mobilephone"
                | "mobilenumber"
                | "mobileno"
                | "tel"
                | "telephone"
                | "telenumber"
                | "cell"
                | "cellphone"
                | "cellnumber"
                | "cellno"
        )
}

fn is_street_contact_key(n: &str) -> bool {
    matches!(n, "address" | "street" | "streetaddress" | "homeaddress" | "addr")
}

fn is_civic_contact_key(n: &str) -> bool {
    matches!(
        n,
        "civic"
            | "civicnumber"
            | "civicno"
            | "personnummer"
            | "personnumber"
            | "personalnumber"
            | "nationalid"
            | "ssn"
            | "personnr"
            | "personalid"
            | "personid"
            | "idnummer"
    )
}

fn push_unique(dst: &mut Vec<String>, v: String) {
    if !v.is_empty() && !dst.contains(&v) {
        dst.push(v);
    }
}

fn collect_known(v: &Value, key: Option<&str>, out: &mut KnownContacts) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                collect_known(x, Some(k.as_str()), out);
            }
        }
        Value::Array(a) => {
            for x in a {
                collect_known(x, key, out);
            }
        }
        Value::String(s) => {
            if let Some(k) = key {
                let n = normalize_key(k);
                if is_email_contact_key(&n) {
                    for e in canonical_emails_in(s) {
                        push_unique(&mut out.emails, e);
                    }
                }
                if is_phone_contact_key(&n) {
                    let d = national_significant_digits(s);
                    if d.len() >= 7 {
                        push_unique(&mut out.phones, d);
                    }
                }
                if is_civic_contact_key(&n) {
                    let d = digits_only(s);
                    if d.len() >= 7 {
                        push_unique(&mut out.civics, d);
                    }
                }
                if is_street_contact_key(&n) {
                    if let Some(a) = parse_known_address(s) {
                        if a.house.is_empty() {
                            // A street with no house number is too weak to deny on.
                        } else if !out.addresses.contains(&a) {
                            out.addresses.push(a);
                        }
                    }
                }
            }
            // Literal emails stored under other private keys (e.g. notes) are also known values.
            if !key.is_some_and(|k| is_email_contact_key(&normalize_key(k))) {
                for e in EMAIL_RE.find_iter(s) {
                    push_unique(&mut out.emails, e.as_str().to_ascii_lowercase());
                }
            }
        }
        Value::Number(n) => {
            if let Some(k) = key {
                let norm = normalize_key(k);
                if let Some(d0) = phone_digits_from_number(n) {
                    let d = national_significant_digits(&d0);
                    if d.len() >= 7 {
                        if is_phone_contact_key(&norm) {
                            push_unique(&mut out.phones, d);
                        } else if is_civic_contact_key(&norm) {
                            push_unique(&mut out.civics, d);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn load_known_from_env() -> Result<KnownContacts, String> {
    match std::env::var("KANITHANJ_CV_SOURCE") {
        Ok(raw) => {
            let path = raw.trim();
            if path.is_empty() {
                return Err(missing_known_source_err(true));
            }
            let bytes = std::fs::read(path)
                .map_err(|e| format!("check-public: cannot read KANITHANJ_CV_SOURCE ({})", e.kind()))?;
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|_| "check-public: KANITHANJ_CV_SOURCE is not JSON".to_string())?;
            Ok(KnownContacts::from_value(&v))
        }
        Err(_) => Err(missing_known_source_err(false)),
    }
}

fn known_value_leak(s: &str, known: &KnownContacts) -> Option<ValueLeak> {
    let lower = normalize_text_for_scan(s).to_ascii_lowercase();
    let deob = deobfuscate_text(s);
    let stripped = strip_whitespace(&deob);
    for e in &known.emails {
        if lower.contains(e) || deob.contains(e) || stripped.contains(e) {
            return Some(ValueLeak::Email);
        }
    }
    for run in phone_digit_runs(s) {
        let nsd = national_significant_digits(&run);
        if known.phones.iter().any(|d| !d.is_empty() && nsd == *d) {
            return Some(ValueLeak::Phone);
        }
    }
    let digits = digits_only(s);
    for d in &known.civics {
        if !d.is_empty() && digits.contains(d) {
            return Some(ValueLeak::Civic);
        }
    }
    for a in &known.addresses {
        if known_address_in(s, a) {
            return Some(ValueLeak::Address);
        }
    }
    None
}

fn is_dns_label(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 63 || !b[0].is_ascii_alphanumeric() || !b[b.len() - 1].is_ascii_alphanumeric() {
        return false;
    }
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_letter_tld(s: &str) -> bool {
    let n = s.len();
    (2..=24).contains(&n) && s.chars().all(|c| c.is_ascii_alphabetic())
}

struct SplitDomain {
    used_spaced_dot: bool,
}

/// Parse labels joined by a real `.`, a spaced `.`, or the word `dot`.
fn split_word_or_dot_domain(s: &str) -> Option<SplitDomain> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut labels: Vec<&str> = Vec::new();
    let mut used_spaced_dot = false;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
            i += 1;
        }
        if i == start {
            break;
        }
        labels.push(&s[start..i]);
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            continue;
        }
        let rest = &s[i..];
        if let Some(m) = DOT_WORD_RE.find(rest) {
            if m.start() == 0 {
                i += m.end();
                continue;
            }
        }
        if let Some(m) = SPACED_DOT_RE.find(rest) {
            if m.start() == 0 {
                used_spaced_dot = true;
                i += m.end();
                continue;
            }
        }
        break;
    }
    if labels.len() < 2 || !labels.iter().all(|l| is_dns_label(l)) || !is_letter_tld(labels.last()?) {
        return None;
    }
    Some(SplitDomain { used_spaced_dot })
}

fn strong_word_form_context(prefix: &str) -> bool {
    let p = prefix.trim_end();
    if CONTACT_LABEL_RE.is_match(p) {
        return true;
    }
    let Some(c) = p.chars().last() else {
        return false;
    };
    if !matches!(c, ':' | ';' | '-') {
        return false;
    }
    let prev = p[..p.len() - c.len_utf8()].chars().last();
    if c == '-' {
        // List dash, not a hyphen inside a token (co-founder).
        return prev.is_none_or(|x| x.is_whitespace() || matches!(x, ':' | ';'));
    }
    true
}

fn labeled_phone_digits(s: &str) -> bool {
    for m in PHONE_LABEL_RE.find_iter(s) {
        let mut digits = 0usize;
        for c in s[m.end()..].chars() {
            if c.is_ascii_digit() {
                digits += 1;
                if digits >= 7 {
                    return true;
                }
            } else if is_phone_body(c) || c.is_whitespace() {
                continue;
            } else {
                break;
            }
        }
    }
    false
}

fn scan_email_value(s: &str) -> EmailScan {
    let normalized = normalize_text_for_scan(s);
    let decoded = percent_decode(&normalized);
    if EMAIL_RE.is_match(&normalized) || EMAIL_RE.is_match(&decoded) || EMAIL_RE.is_match(&strip_whitespace(&decoded)) {
        return EmailScan::Leak;
    }
    let bracketed = reveal_bracketed_obfuscation(&decoded);
    if bracketed != decoded {
        let revealed = reveal_spaced_dots(&reveal_word_obfuscation(&bracketed));
        if EMAIL_RE.is_match(&bracketed)
            || EMAIL_RE.is_match(&revealed)
            || EMAIL_RE.is_match(&strip_whitespace(&revealed))
        {
            return EmailScan::Leak;
        }
    }
    let mut warn = false;
    for caps in BARE_AT_RE.captures_iter(&decoded) {
        let local_start = caps.get(2).expect("local").start();
        let prefix = &decoded[..local_start];
        let after_at = &decoded[caps.get(0).expect("match").end()..];
        let Some(domain) = split_word_or_dot_domain(after_at) else {
            continue;
        };
        if domain.used_spaced_dot || strong_word_form_context(prefix) {
            return EmailScan::Leak;
        }
        warn = true;
    }
    if warn {
        EmailScan::WordFormPossible
    } else {
        EmailScan::Clean
    }
}

fn email_warn(path: &str) {
    eprintln!("check-public: word-form email possible at {path}");
}

fn is_leap_year(y: u32) -> bool {
    y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))
}

fn days_in_month(y: u32, m: u32) -> Option<u32> {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(y) { 29 } else { 28 }),
        _ => None,
    }
}

fn is_plausible_date_digits(d: &str) -> bool {
    if d.len() == 8 {
        if let (Ok(y), Ok(m), Ok(day)) = (d[0..4].parse::<u32>(), d[4..6].parse::<u32>(), d[6..8].parse::<u32>()) {
            return (1900..=2099).contains(&y) && days_in_month(y, m).is_some_and(|max| (1..=max).contains(&day));
        }
    }
    if d.len() == 6 {
        if let (Ok(y), Ok(m)) = (d[0..4].parse::<u32>(), d[4..6].parse::<u32>()) {
            return (1950..=2100).contains(&y) && (1..=12).contains(&m);
        }
    }
    false
}

fn phone_digits_from_number(n: &serde_json::Number) -> Option<String> {
    if let Some(i) = n.as_u64() {
        return Some(i.to_string());
    }
    if let Some(i) = n.as_i64() {
        return Some(i.unsigned_abs().to_string());
    }
    let f = n.as_f64()?;
    if !f.is_finite() {
        return None;
    }
    let a = f.abs();
    if a.fract() == 0.0 && (1e7..1e16).contains(&a) {
        return Some(format!("{a:.0}"));
    }
    None
}

fn is_phone_like_number(n: &serde_json::Number) -> bool {
    let Some(d) = phone_digits_from_number(n) else {
        return false;
    };
    let len = d.len();
    (8..=15).contains(&len) && !is_plausible_date_digits(&d)
}

enum ValueLeak {
    Phone,
    Email,
    HomePath,
    Address,
    Civic,
}

fn value_leak_in(s: &str, known: &KnownContacts) -> Option<ValueLeak> {
    if is_home_path_value(s) {
        return Some(ValueLeak::HomePath);
    }
    if let Some(kind) = known_value_leak(s, known) {
        return Some(kind);
    }
    if labeled_phone_digits(s) {
        return Some(ValueLeak::Phone);
    }
    if is_phone_like_value(s) {
        return Some(ValueLeak::Phone);
    }
    match scan_email_value(s) {
        EmailScan::Leak => Some(ValueLeak::Email),
        EmailScan::WordFormPossible | EmailScan::Clean => None,
    }
}

fn string_email_warning(s: &str, known: &KnownContacts) -> bool {
    known_value_leak(s, known).is_none() && scan_email_value(s) == EmailScan::WordFormPossible
}

fn scan_tree(v: &Value, path: &str, known: &KnownContacts) -> (Vec<(String, ValueLeak)>, Vec<String>) {
    let mut denies = Vec::new();
    let mut warnings = Vec::new();
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let here = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                let (d, w) = scan_tree(x, &here, known);
                denies.extend(d);
                warnings.extend(w);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                let (d, w) = scan_tree(x, &format!("{path}[{i}]"), known);
                denies.extend(d);
                warnings.extend(w);
            }
        }
        Value::String(s) => {
            if let Some(kind) = value_leak_in(s, known) {
                denies.push((path.to_string(), kind));
            } else if string_email_warning(s, known) {
                warnings.push(path.to_string());
            }
        }
        Value::Number(n) => {
            let digits = phone_digits_from_number(n).map(|d| national_significant_digits(&d)).unwrap_or_default();
            if known.phones.iter().any(|d| !d.is_empty() && digits == *d) {
                denies.push((path.to_string(), ValueLeak::Phone));
            } else if known.civics.iter().any(|d| !d.is_empty() && digits.contains(d)) {
                denies.push((path.to_string(), ValueLeak::Civic));
            } else if is_phone_like_number(n) {
                denies.push((path.to_string(), ValueLeak::Phone));
            }
        }
        _ => {}
    }
    (denies, warnings)
}

fn leak_err(at: &str, kind: ValueLeak) -> String {
    match kind {
        ValueLeak::Phone => format!("public projection would contain a phone-like value at {at}"),
        ValueLeak::Email => format!("public projection would contain an email value at {at}"),
        ValueLeak::HomePath => format!("public projection would contain a home path at {at}"),
        ValueLeak::Address => format!("public projection would contain a private address value at {at}"),
        ValueLeak::Civic => format!("public projection would contain a civic-number value at {at}"),
    }
}

fn emit_email_warnings(paths: &[String]) {
    for path in paths {
        email_warn(path);
    }
}

/// Keep only allowlisted fields, then strip any remaining denied keys and refuse leaked values.
pub fn project_public(cv: &Value, allow: &PublicAllowlist) -> Result<Value, String> {
    project_public_with_known(cv, allow, &KnownContacts::from_value(cv))
}

fn project_public_with_known(cv: &Value, allow: &PublicAllowlist, known: &KnownContacts) -> Result<Value, String> {
    let mut out = Value::Object(Map::new());
    for path in &allow.fields {
        if let Some(val) = at_path(cv, path) {
            insert_path(&mut out, path, val.clone());
        }
    }
    let out = strip_denied(&out, allow);
    if let Some(at) = denied_at(&out, allow, "") {
        return Err(format!("public projection still has a denied field at {at}"));
    }
    let (denies, warnings) = scan_tree(&out, "", known);
    emit_email_warnings(&warnings);
    if let Some((at, kind)) = denies.into_iter().next() {
        return Err(leak_err(&at, kind));
    }
    Ok(out)
}

/// Pretty JSON plus a trailing newline, same shape as `cv release` public.json.
pub fn encode_public(v: &Value) -> Result<Vec<u8>, String> {
    let mut b = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    b.push(b'\n');
    Ok(b)
}

fn check_public_with_known(file: &Path, allow: &PublicAllowlist, known: &KnownContacts) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{}: not JSON: {e}", file.display()))?;
    let projected = project_public_with_known(&v, allow, known)?;
    if v != projected {
        return Err(format!("{}: contains fields that are not on the public allowlist", file.display()));
    }
    Ok(())
}

/// Exit 0 when `file` is a JSON object that equals the public projection of itself
/// (only allowlisted fields, no denied keys, no phone, email or home-path strings).
/// `known` must be supplied by the caller; there is no silent empty default.
pub fn check_public(file: &Path, allow: &PublicAllowlist, known: &KnownContacts) -> Result<(), String> {
    check_public_with_known(file, allow, known)
}

pub fn cmd_project(source: &Path, out: &Path, allowlist: Option<&Path>) -> Result<String, String> {
    let allow = match allowlist {
        Some(p) => PublicAllowlist::load(p)?,
        None => PublicAllowlist::default_list(),
    };
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let cv = crate::cv_release::parse_cv(&bytes)?;
    let known = KnownContacts::from_value(&cv);
    let public = project_public_with_known(&cv, &allow, &known)?;
    let encoded = encode_public(&public)?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    std::fs::write(out, encoded).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("wrote {}\n", out.display()))
}

pub fn cmd_check_public(file: &Path, allowlist: Option<&Path>, no_known_values: bool) -> Result<String, String> {
    let allow = match allowlist {
        Some(p) => PublicAllowlist::load(p)?,
        None => PublicAllowlist::default_list(),
    };
    let known = if no_known_values {
        eprintln!("{NO_KNOWN_VALUES_WARN}");
        KnownContacts::default()
    } else {
        load_known_from_env()?
    };
    check_public(file, &allow, &known)?;
    Ok(format!("public ok: {}\n", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn private_record() -> Value {
        json!({
            "schema": 1,
            "source": "/tmp/fixture-cv/private.json",
            "person": {
                "name": "Alex Example",
                "headline": "Engineer",
                "location": "Example City",
                "citizenship": "Exampleland",
                "email": "alex@example.com",
                "phone": "+1 555 0199",
                "home_path": "/tmp/fixture-cv/private.json",
                "private_notes": "do not publish",
                "links": [{"label": "site", "url": "https://example.com", "kind": "site"}]
            },
            "summary": { "default": "Builds things." },
            "skills": [{"group": "Lang", "items": ["Rust"]}],
            "experience": [{
                "id": "exp.a",
                "title": "Engineer",
                "org": "Example Co",
                "from": "2021-10",
                "to": "2022-12",
                "contact": { "phone": "+1 555 0199" }
            }],
            "education": [{"degree": "BSc", "institution": "Example University"}],
            "publications": [],
            "secret_flag": true
        })
    }

    fn write_json(dir: &Path, name: &str, v: &Value) -> std::path::PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, serde_json::to_vec_pretty(v).unwrap()).unwrap();
        p
    }

    fn custom_allowlist(dir: &Path, fields: &[&str], always_denied: &[&str]) -> std::path::PathBuf {
        write_json(
            dir,
            "allowlist.json",
            &json!({
                "fields": fields,
                "always_denied": always_denied,
            }),
        )
    }

    #[test]
    fn bundled_allowlist_parses_and_excludes_phone_and_email() {
        let a = PublicAllowlist::default_list();
        assert!(a.fields.iter().any(|f| f == "person.name"));
        assert!(!a.fields.iter().any(|f| f.contains("email")));
        assert!(!a.fields.iter().any(|f| f.contains("phone")));
        assert!(a.always_denied.iter().any(|f| f == "phone"));
        assert!(a.always_denied.iter().any(|f| f == "email"));
        assert!(!a.fields.iter().any(|f| f == "source"));
    }

    #[test]
    fn projection_keeps_allowlisted_fields_and_drops_the_rest() {
        let p = project_public(&private_record(), &PublicAllowlist::default_list()).unwrap();
        let s = serde_json::to_string(&p).unwrap();
        assert_eq!(p["person"]["name"], "Alex Example");
        assert!(p["person"].get("email").is_none());
        assert_eq!(p["experience"][0]["org"], "Example Co");
        assert!(p["person"].get("phone").is_none());
        assert!(p["person"].get("home_path").is_none());
        assert!(p["person"].get("private_notes").is_none());
        assert!(p.get("secret_flag").is_none());
        assert!(p.get("source").is_none());
        assert!(!s.contains("phone"));
        assert!(!s.contains("555"));
        assert!(!s.contains("do not publish"));
        assert!(!s.contains("secret_flag"));
        assert!(!s.contains("alex@example.com"));
    }

    #[test]
    fn projection_refuses_a_home_path_under_an_allowlisted_field() {
        let mut v = private_record();
        v["person"]["location"] = json!(format!("/{}/fixture/cv", "Users"));
        let e = project_public(&v, &PublicAllowlist::default_list()).unwrap_err();
        assert!(e.contains("home path"), "{e}");
        assert!(!e.contains("someone"), "must not print the path value");
        assert!(!e.contains("fixture/cv"), "must not print the path value");
    }

    #[test]
    fn check_public_accepts_a_projection_and_rejects_extra_fields() {
        let allow = PublicAllowlist::default_list();
        let public = project_public(&private_record(), &allow).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let ok = tmp.path().join("public.json");
        std::fs::write(&ok, encode_public(&public).unwrap()).unwrap();
        check_public(&ok, &allow, &KnownContacts::default()).unwrap();
        let bad = tmp.path().join("extra.json");
        std::fs::write(&bad, encode_public(&private_record()).unwrap()).unwrap();
        assert!(check_public(&bad, &allow, &KnownContacts::default()).is_err());
    }

    #[test]
    fn cmd_project_writes_only_the_public_file() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("private.json");
        std::fs::write(&src, serde_json::to_vec_pretty(&private_record()).unwrap()).unwrap();
        let out = tmp.path().join("out/public.json");
        let msg = cmd_project(&src, &out, None).unwrap();
        assert!(msg.contains("public.json"));
        let written: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(written, project_public(&private_record(), &PublicAllowlist::default_list()).unwrap());
        check_public(&out, &PublicAllowlist::default_list(), &KnownContacts::default()).unwrap();
    }

    fn assert_check_rejects(v: &Value, allow: &PublicAllowlist, needle: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("public.json");
        std::fs::write(&p, serde_json::to_vec_pretty(v).unwrap()).unwrap();
        let e = check_public(&p, allow, &KnownContacts::default()).unwrap_err();
        assert!(e.to_lowercase().contains(needle), "{e}");
        assert!(!e.contains("555"), "must not print a value");
        assert!(!e.contains('@') || !e.contains("example.com"), "must not print an email value");
    }

    #[test]
    fn custom_allowlist_cannot_allow_builtin_private_fields() {
        let tmp = tempfile::tempdir().unwrap();
        // Empty always_denied, and an attempt to allow person.phone / person.email / street.
        for fields in [
            vec!["person.name", "person.phone"],
            vec!["person.name", "person.email"],
            vec!["person.name", "person.street"],
            vec!["person.name", "person.address"],
            vec!["person.name", "person.home_path"],
        ] {
            let e = PublicAllowlist::from_json(&json!({
                "fields": fields,
                "always_denied": [],
            }))
            .unwrap_err();
            assert!(e.contains("denied key"), "{fields:?}: {e}");
        }
        // Even if load were bypassed, check-public must still deny a phone key.
        let allow = PublicAllowlist { fields: vec!["person".into()], always_denied: vec![] }.with_builtin_denials();
        let mut v = json!({"person": {"name": "Alex Example", "phone": "+1 555 0100"}});
        // project strips phone; a file that still has it is not public.
        assert!(allow.denied_key("phone"));
        assert!(allow.denied_key("email"));
        let projected = project_public(&v, &allow).unwrap();
        assert!(projected["person"].get("phone").is_none());
        let file = write_json(tmp.path(), "leaked.json", &v);
        assert!(check_public(&file, &allow, &KnownContacts::default()).is_err());
        v["person"]["phone"] = json!(null);
        v["person"]["email"] = json!("alex@example.com");
        let file = write_json(tmp.path(), "email.json", &v);
        assert!(check_public(&file, &allow, &KnownContacts::default()).is_err());
    }

    #[test]
    fn check_public_denies_synonym_keys_at_any_depth() {
        let allow = PublicAllowlist::default_list();
        let synonyms = [
            "mobile",
            "tel",
            "telephone",
            "cell",
            "phone_number",
            "e-mail",
            "mail",
            "address",
            "home",
            "TEL",
            "Telephone",
            "Mobile",
        ];
        for key in synonyms {
            let mut v = project_public(&private_record(), &allow).unwrap();
            v["experience"][0][key] = json!("hidden");
            assert_check_rejects(&v, &allow, "not on the public allowlist");
        }
    }

    #[test]
    fn check_public_denies_lookalike_and_nested_keys() {
        let allow = PublicAllowlist::default_list();
        let mut v = project_public(&private_record(), &allow).unwrap();
        // Cyrillic o in "phone"
        let lookalike = format!("ph{}ne", '\u{043E}');
        v["experience"][0][&lookalike] = json!("hidden");
        assert_check_rejects(&v, &allow, "not on the public allowlist");

        let mut v = project_public(&private_record(), &allow).unwrap();
        // Zero-width space between letters
        let zwsp = format!("ph{}one", '\u{200B}');
        v["experience"][0][&zwsp] = json!("hidden");
        assert_check_rejects(&v, &allow, "not on the public allowlist");

        let mut v = project_public(&private_record(), &allow).unwrap();
        v["experience"][0]["meta"] = json!({"office": {"telephone": "hidden"}});
        assert_check_rejects(&v, &allow, "not on the public allowlist");
    }

    #[test]
    fn custom_allowlist_still_denies_nested_synonyms_when_always_denied_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let path = custom_allowlist(tmp.path(), &["schema", "person.name", "experience"], &[]);
        let allow = PublicAllowlist::load(&path).unwrap();
        let mut v = json!({
            "schema": 1,
            "person": {"name": "Alex Example"},
            "experience": [{"title": "Engineer", "mobile": "hidden"}]
        });
        assert_check_rejects(&v, &allow, "not on the public allowlist");
        v["experience"][0] = json!({"title": "Engineer"});
        let file = write_json(tmp.path(), "ok.json", &v);
        check_public(&file, &allow, &KnownContacts::default()).unwrap();
    }

    #[test]
    fn check_public_scans_allowlisted_string_values() {
        let allow = PublicAllowlist::default_list();
        let base = project_public(&private_record(), &allow).unwrap();

        let mut v = base.clone();
        v["person"]["location"] = json!("+1 555 0100 Example City");
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["person"]["location"] = json!("+1-555-0100 Example City");
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["person"]["location"] = json!("+1.555.0100 Example City");
        assert_check_rejects(&v, &allow, "phone-like");

        let se = format!("+{} 70 000 00 00 Example City", "46");
        let mut v = base.clone();
        v["person"]["location"] = json!(se);
        assert_check_rejects(&v, &allow, "phone-like");

        let se_trunk = format!("0{}-000 00 00 Example City", "70");
        let mut v = base.clone();
        v["person"]["location"] = json!(se_trunk);
        assert_check_rejects(&v, &allow, "phone-like");

        let se_dots = format!("0{}.{}.{}.{}", "70", "000", "00", "00");
        let mut v = base.clone();
        v["person"]["location"] = json!(format!("{se_dots} Example City"));
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["person"]["location"] = json!("Example City alex@example.com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["experience"][0]["org"] = json!(format!("/{}/fixture/cv", "Users"));
        assert_check_rejects(&v, &allow, "home path");
    }

    #[test]
    fn check_public_allows_years_and_date_ranges() {
        let allow = PublicAllowlist::default_list();
        let mut v = project_public(&private_record(), &allow).unwrap();
        v["person"]["location"] = json!("Example City, 2019-2024");
        v["experience"][0]["from"] = json!("2021-10");
        v["experience"][0]["to"] = json!("2022-12");
        v["summary"] = json!({"default": "Built things in 2020 and 13.11.2020, then 2020-11-13."});
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "dates.json", &v);
        check_public(&p, &allow, &KnownContacts::default()).unwrap();
    }

    fn assert_output_hides_known(text: &str, source: &Value) {
        let lower = text.to_lowercase();
        let digits = digits_only(text);
        let known = KnownContacts::from_value(source);
        for form in known.forms() {
            let f = form.to_lowercase();
            if f.chars().filter(|c| c.is_alphanumeric()).count() < 7 {
                continue;
            }
            assert!(!lower.contains(&f), "known form leaked in output");
            let fd = national_significant_digits(&form);
            if fd.len() >= 7 {
                assert!(!digits.contains(&fd), "known digits leaked in output");
            }
        }
    }

    fn assert_check_rejects_known(v: &Value, allow: &PublicAllowlist, source: &Value, needle: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "public.json", v);
        let e = check_public(&p, allow, &KnownContacts::from_value(source)).unwrap_err();
        assert_output_hides_known(&e, source);
        assert!(e.to_lowercase().contains(needle), "{e}");
        assert!(!e.contains("555"), "must not print a value");
        assert!(!e.contains('@') || !e.contains("example.com"), "must not print an email value");
    }

    fn assert_warns_at(v: &Value, allow: &PublicAllowlist, path: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "public.json", v);
        check_public(&p, allow, &KnownContacts::default()).unwrap();
        let (denies, warns) = scan_tree(v, "", &KnownContacts::default());
        assert!(denies.is_empty(), "unexpected deny at {:?}", denies.iter().map(|(p, _)| p).collect::<Vec<_>>());
        assert!(warns.iter().any(|w| w == path), "expected warning at {path}, got {warns:?}");
    }

    #[test]
    fn check_public_detects_obfuscated_emails_in_allowlisted_strings() {
        let allow = PublicAllowlist::default_list();
        let base = project_public(&private_record(), &allow).unwrap();

        let mut v = base.clone();
        v["person"]["location"] = json!("Example City alex%40example.com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("Example City ALEX%40EXAMPLE.COM");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!(format!("Example City alex{}example.com", '\u{FF20}'));
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("Example City alex[at]example[dot]com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("alex [at] example [dot] com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("jane [at] example [dot] co [dot] uk");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!(format!("jane@example.{}", "co.uk"));
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("alex[at]example\n[dot]com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["summary"] = json!({"default": "See alex@example\n.com"});
        assert_check_rejects(&v, &allow, "email");
    }

    #[test]
    fn check_public_warns_on_prose_word_form_emails() {
        let allow = PublicAllowlist::default_list();
        let base = project_public(&private_record(), &allow).unwrap();
        for prose in [
            "lead at Data dot World",
            "mentor at PyData dot org",
            "Senior engineer at Spotify dot com",
            "speaker at PyCon dot SE 2024",
            "worked at Acme dot com startup",
        ] {
            let mut v = base.clone();
            v["person"]["location"] = json!(prose);
            assert_warns_at(&v, &allow, "person.location");
            assert_eq!(scan_email_value(prose), EmailScan::WordFormPossible, "{prose}");
        }
        assert_eq!(scan_email_value("Worked at Example Co, 2019-2024"), EmailScan::Clean);
        assert_eq!(scan_email_value("Data at Scale"), EmailScan::Clean);
        let mut v = base.clone();
        v["person"]["location"] = json!("Worked at Example Co, 2019-2024");
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "prose.json", &v);
        check_public(&p, &allow, &KnownContacts::default()).unwrap();
    }

    #[test]
    fn check_public_denies_strong_word_form_and_labeled_phones() {
        let allow = PublicAllowlist::default_list();
        let base = project_public(&private_record(), &allow).unwrap();

        let mut v = base.clone();
        v["person"]["location"] = json!("jane at example . com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["summary"] = json!({"default": "- Built widgets; reach jane at example dot com"});
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("contact jane at example dot com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("CONTACT JANE AT EXAMPLE DOT COM");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("contact jane at example\ndot com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("contact jane at example dot co dot uk");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["location"] = json!("reach me: alex at example dot com");
        assert_check_rejects(&v, &allow, "email");

        let mut v = base.clone();
        v["person"]["headline"] = json!("Phone: 20210412");
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["person"]["headline"] = json!("tel 20210412");
        assert_check_rejects(&v, &allow, "phone-like");
    }

    #[test]
    fn check_public_denies_known_fixture_contacts_in_prose() {
        let allow = PublicAllowlist::default_list();
        let source = private_record();
        let base = project_public(&source, &allow).unwrap();

        // Mid-prose word form of the fixture email: warn without known values, deny with them.
        let mut v = base.clone();
        v["summary"] = json!({"default": "Built widgets with alex at example dot com during 2024."});
        assert_warns_at(&v, &allow, "summary.default");
        assert_check_rejects_known(&v, &allow, &source, "email");

        let mut v = base.clone();
        v["summary"] = json!({"default": "Built widgets with alex@example.com during 2024."});
        assert_check_rejects_known(&v, &allow, &source, "email");

        let mut v = base.clone();
        v["summary"] = json!({"default": "Built widgets with alex at example . com during 2024."});
        assert_check_rejects_known(&v, &allow, &source, "email");

        let mut v = base.clone();
        v["summary"] = json!({"default": "The office line was 15550199 during 2024."});
        assert_check_rejects_known(&v, &allow, &source, "phone-like");
        // Without known values, a date-shaped or bare digit run is not enough.
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "digits.json", &v);
        check_public(&p, &allow, &KnownContacts::default()).unwrap();
    }

    #[test]
    fn yyyymm_exemption_is_month_01_12_and_years_1950_2100() {
        assert!(is_plausible_date_digits("195001"));
        assert!(is_plausible_date_digits("210012"));
        assert!(!is_plausible_date_digits("194912"));
        assert!(!is_plausible_date_digits("210013"));
        assert!(!is_plausible_date_digits("210100"));
        assert!(!is_plausible_date_digits("189912"));
        assert!(is_plausible_date_digits("202110"));
    }

    #[test]
    fn check_public_denies_rewritten_known_addresses() {
        let allow = PublicAllowlist::default_list();
        let mut source = private_record();
        source["person"]["street"] = json!("Examplegatan 12");
        let base = project_public(&source, &allow).unwrap();
        for prose in ["Exampleg. 12", "examplegatan 12a", "Example gatan 12", "EXAMPLEGATAN  12"] {
            let mut v = base.clone();
            v["person"]["location"] = json!(prose);
            assert_check_rejects_known(&v, &allow, &source, "address");
        }
        let mut v = base.clone();
        v["person"]["location"] = json!("Examplegatan");
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "street-only.json", &v);
        check_public(&p, &allow, &KnownContacts::from_value(&source)).unwrap();
        let mut v = base.clone();
        v["person"]["location"] = json!("Examplegatan 14");
        let p = write_json(tmp.path(), "other-number.json", &v);
        check_public(&p, &allow, &KnownContacts::from_value(&source)).unwrap();

        source["person"]["street"] = json!("Examplegatan 12, 123 45");
        let mut v = base.clone();
        v["person"]["location"] = json!("Examplegatan 12, 12345");
        assert_check_rejects_known(&v, &allow, &source, "address");
    }

    #[test]
    fn check_public_denies_equivalent_known_phones() {
        let allow = PublicAllowlist::default_list();
        let mut source = private_record();
        source["person"]["phone"] = json!(format!("070-555 01 {}", "99"));
        let base = project_public(&source, &allow).unwrap();
        for prose in [
            format!("the line is +{} 70 555 01 {}", "46", "99"),
            format!("the line is 00{}705550199", "46"),
            format!("the line is {}705550199", "46"),
        ] {
            let mut v = base.clone();
            v["person"]["location"] = json!(prose);
            assert_check_rejects_known(&v, &allow, &source, "phone");
        }
    }

    #[test]
    fn missing_known_source_errors_mention_the_flag_and_no_values() {
        let unset = missing_known_source_err(false);
        let blank = missing_known_source_err(true);
        assert!(unset.contains("KANITHANJ_CV_SOURCE") && unset.contains("unset"));
        assert!(unset.contains("--no-known-values"));
        assert!(blank.contains("KANITHANJ_CV_SOURCE") && blank.contains("blank"));
        assert!(blank.contains("--no-known-values"));
        assert_output_hides_known(&unset, &private_record());
        assert_output_hides_known(&blank, &private_record());
        assert!(NO_KNOWN_VALUES_WARN.contains("--no-known-values"));
        assert_output_hides_known(NO_KNOWN_VALUES_WARN, &private_record());
    }

    #[test]
    fn check_public_scans_numeric_scalars_for_phone_shapes() {
        let allow = PublicAllowlist::default_list();
        let base = project_public(&private_record(), &allow).unwrap();

        let mut v = base.clone();
        v["person"]["headline"] = json!(15550100999u64);
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["person"]["headline"] = json!(15550100999.0);
        assert_check_rejects(&v, &allow, "phone-like");

        let mut v = base.clone();
        v["experience"][0]["from"] = json!(202110);
        v["experience"][0]["to"] = json!(202212);
        v["person"]["headline"] = json!(20201113);
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "dates-as-numbers.json", &v);
        check_public(&p, &allow, &KnownContacts::default()).unwrap();

        // Real calendar dates only: Feb 30 and Apr 31 are not dates, so they stay phone-shaped.
        let mut v = base.clone();
        v["person"]["headline"] = json!(20210230);
        assert_check_rejects(&v, &allow, "phone-like");
        let mut v = base.clone();
        v["person"]["headline"] = json!(20210431);
        assert_check_rejects(&v, &allow, "phone-like");
        let mut v = base.clone();
        v["person"]["headline"] = json!(20200229);
        let tmp = tempfile::tempdir().unwrap();
        let p = write_json(tmp.path(), "leap-day.json", &v);
        check_public(&p, &allow, &KnownContacts::default()).unwrap();
    }

    #[test]
    fn allowlist_rejects_glob_characters_in_field_paths() {
        for path in ["person.*", "person.?", "person.[name]", "*"] {
            let e = PublicAllowlist::from_json(&json!({
                "fields": [path],
                "always_denied": [],
            }))
            .unwrap_err();
            assert!(e.contains("glob"), "{path}: {e}");
            assert!(e.contains(path), "{e}");
        }
    }

    #[test]
    fn synthetic_fixture_projects_and_passes_check_public() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cv/fixtures/cv.synthetic.json");
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let allow = PublicAllowlist::default_list();
        let public = project_public(&v, &allow).unwrap();
        assert!(public["person"].get("email").is_none());
        let tmp = tempfile::tempdir().unwrap();
        let out = write_json(tmp.path(), "public.json", &public);
        // encode_public pretty-prints; rewrite so equality holds
        std::fs::write(&out, encode_public(&public).unwrap()).unwrap();
        check_public(&out, &allow, &KnownContacts::default()).unwrap();
    }
}
