//! Posting parsing (session 3). Rules only, no SI: headings first, then words inside a bullet override.
//! Fields we can't read are left unknown (`None` / "unknown"); salary is `stated` or `absent`, never estimated.
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Required,
    Nice,
    Unclassified,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Req {
    pub text: String,
    /// The heading the item sat under (the evidence for its class).
    pub heading: String,
    pub class: Class,
    pub years: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Salary {
    pub min: f64,
    pub max: f64,
    pub currency: String,
    pub period: String,
    pub sek_year_min: f64,
    pub sek_year_max: f64,
    pub quote: String,
    pub rates_as_of: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parsed {
    pub requirements: Vec<Req>,
    pub years_min: Option<u32>,
    pub seniority: &'static str,
    pub visa: &'static str,
    pub visa_quote: Option<String>,
    pub salary: Option<Salary>,
    pub salary_status: &'static str,
}

/// SEK per unit, dated. Update the table and the date together.
pub const RATES_AS_OF: &str = "2026-10-01";
pub const RATES: &[(&str, f64)] =
    &[("SEK", 1.0), ("USD", 10.6), ("EUR", 11.3), ("GBP", 13.0), ("NOK", 1.0), ("DKK", 1.5), ("CHF", 12.0)];

const REQ_HEAD: &[&str] = &[
    "requirement",
    "qualification",
    "what you'll need",
    "what you will need",
    "what you need",
    "you have",
    "you bring",
    "must have",
    "must-have",
    "looking for",
    "about you",
    "who you are",
    "you should have",
    "you'll have",
    "you will have",
    "your profile",
    "your background",
    "skills",
    "experience you",
    "what we expect",
    "you are",
    "you're",
];
const NICE_HEAD: &[&str] = &[
    "nice to have",
    "nice-to-have",
    "bonus",
    "preferred",
    "plus",
    "would be great",
    "extra credit",
    "great to have",
    "good to have",
    "even better",
    "not required",
    "meritorious",
    "meriterande",
    "desirable",
    "an advantage",
    "added plus",
];
const OTHER_HEAD: &[&str] = &[
    "what you'll do",
    "what you will do",
    "responsibilit",
    "about us",
    "about the",
    "benefit",
    "perks",
    "we offer",
    "what we offer",
    "why join",
    "the role",
    "your role",
    "the team",
    "how we work",
    "compensation",
    "salary",
    "location",
    "our ",
    "life at",
    "hiring process",
    "interview",
    "equal opportunit",
    "diversity",
    "in this role",
    "day to day",
    "what you'll work on",
    "the impact",
];
const NICE_WORDS: &[&str] = &[
    "ideally",
    "a plus",
    "nice to have",
    "nice-to-have",
    "bonus",
    "preferred",
    "preferably",
    "is an advantage",
    "would be great",
    "is a bonus",
    "is meritorious",
    "not required",
];

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

fn bullet(line: &str) -> Option<&str> {
    static B: OnceLock<Regex> = OnceLock::new();
    re(&B, r"^\s*(?:[-*•·▪◦‣–]|\d{1,2}[.)])\s+(.*)$").captures(line).map(|c| c.get(1).map_or("", |m| m.as_str()))
}

/// A heading line: short, no full stop at the end, not a bullet. Returns its class (None = some other section).
fn heading(line: &str) -> Option<Option<Class>> {
    let t = line.trim().trim_matches(|c: char| c == '#' || c == '*' || c.is_whitespace());
    if t.is_empty() || t.len() > 70 || bullet(line).is_some() || t.ends_with('.') || t.ends_with(',') {
        return None;
    }
    let l = t.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| l.contains(x));
    let colon = t.ends_with(':') || t.ends_with('?');
    let upper = t.chars().any(char::is_alphabetic) && t.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
    let short = t.split_whitespace().count() <= 7;
    if !(colon || upper || short) {
        return None;
    }
    if has(NICE_HEAD) {
        Some(Some(Class::Nice))
    } else if has(OTHER_HEAD) {
        Some(None)
    } else if has(REQ_HEAD) {
        Some(Some(Class::Required))
    } else if colon || upper {
        Some(None)
    } else {
        None
    }
}

pub fn years(text: &str) -> Option<u32> {
    static Y: OnceLock<Regex> = OnceLock::new();
    let r = re(&Y, r"(?i)\b(\d{1,2})\s*\+?\s*(?:(?:-|–|to)\s*\d{1,2}\s*)?\+?\s*(?:years?|yrs?)\b");
    r.captures(text).and_then(|c| c[1].parse().ok()).filter(|&y| (1..=25).contains(&y))
}

/// Requirement items: bullets (or plain lines) under a requirements or nice-to-have heading.
pub fn requirements(desc: &str) -> Vec<Req> {
    let mut out = vec![];
    let mut section: Option<Class> = None;
    let mut head = String::new();
    let mut bullets = false;
    for line in desc.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(h) = heading(line) {
            section = h;
            head = line.trim().to_string();
            bullets = false;
            continue;
        }
        let Some(base) = section else { continue };
        let text = match bullet(line) {
            Some(b) => {
                bullets = true;
                b.trim()
            }
            // Prose after a list, or a long paragraph, ends the section.
            None if bullets || line.len() > 160 || line.trim_end().ends_with('!') => {
                section = None;
                continue;
            }
            None => line.trim(),
        };
        if text.len() < 3 {
            continue;
        }
        let l = text.to_lowercase();
        let class = if NICE_WORDS.iter().any(|w| l.contains(w)) {
            Class::Nice
        } else if base == Class::Nice && (l.contains("must ") || l.contains("required")) && !l.contains("not required")
        {
            Class::Unclassified
        } else {
            base
        };
        out.push(Req { text: text.to_string(), heading: head.clone(), class, years: years(text) });
    }
    out
}

pub fn seniority(title: &str, years_min: Option<u32>) -> &'static str {
    let t = format!(" {} ", title.to_lowercase().replace([',', '(', ')', '/', '-'], " "));
    let has = |w: &str| t.contains(&format!(" {w} "));
    if has("principal") || has("distinguished") {
        "principal"
    } else if has("staff") {
        "staff"
    } else if has("lead")
        || has("head")
        || has("director")
        || t.contains(" engineering manager ")
        || t.contains(" manager of ")
    {
        "lead"
    } else if has("senior") || has("sr") || has("sr.") || has("iii") {
        "senior"
    } else if has("junior") || has("jr") || has("intern") || has("graduate") || has("entry") {
        "junior"
    } else if has("mid") || has("ii") {
        "mid"
    } else {
        match years_min {
            Some(y) if y >= 8 => "staff",
            Some(y) if y >= 5 => "senior",
            Some(y) if y >= 2 => "mid",
            Some(_) => "junior",
            None => "unknown",
        }
    }
}

const VISA_NO: &[&str] = &[
    "unable to sponsor",
    "cannot sponsor",
    "can't sponsor",
    "can not sponsor",
    "not able to sponsor",
    "no visa sponsorship",
    "does not sponsor",
    "do not sponsor",
    "don't sponsor",
    "will not sponsor",
    "won't sponsor",
    "not offer visa",
    "not offer sponsorship",
    "sponsorship is not available",
    "sponsorship is not provided",
    "without sponsorship",
    "without the need for sponsorship",
    "without requiring sponsorship",
    "not provide visa",
    "not provide sponsorship",
    "unable to offer visa",
    "no sponsorship",
    "must have the right to work",
    "must already have the right to work",
    "must be authorized to work",
    "must be authorised to work",
    "must have a valid work permit",
    "must be eligible to work",
    "existing right to work",
];
const VISA_YES: &[&str] = &[
    "visa sponsorship is available",
    "visa sponsorship available",
    "we sponsor visas",
    "we offer visa sponsorship",
    "will sponsor",
    "sponsorship provided",
    "visa support",
    "relocation and visa",
    "visa and relocation",
    "we can sponsor",
    "able to sponsor",
    "offer visa sponsorship",
    "provide visa sponsorship",
    "sponsor work visas",
    "help with your visa",
    "work permit support",
    "do sponsor visas",
    "we sponsor",
    "sponsorship is available",
    "can provide sponsorship",
    "eligible for visa sponsorship",
];

/// yes / no / unknown with the phrase that decided it. "No" phrases win over "yes" phrases.
pub fn visa(desc: &str) -> (&'static str, Option<String>) {
    let l = desc.to_lowercase();
    let find = |xs: &[&str]| xs.iter().find(|x| l.contains(*x)).map(|x| x.to_string());
    if let Some(p) = find(VISA_NO) {
        return ("no", Some(p));
    }
    if let Some(p) = find(VISA_YES) {
        return ("yes", Some(p));
    }
    ("unknown", None)
}

fn amount(num: &str, k: Option<&str>) -> Option<f64> {
    let digits: String = num.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut v: f64 = digits.parse().ok()?;
    // "150.000" (European thousands) vs "150.5k"
    if num.contains('.') && k.is_none() && num.rsplit('.').next().is_some_and(|d| d.len() == 3) {
        v = num.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()?;
    }
    if k.is_some_and(|k| k.eq_ignore_ascii_case("k")) {
        v *= 1000.0;
    }
    Some(v)
}

/// The first stated pay range or figure, converted to SEK per year with the dated rate table.
pub fn salary(desc: &str) -> Option<Salary> {
    static S: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &S,
        r"(?ix)
        (?P<pre>\$|€|£|USD|EUR|GBP|SEK|NOK|DKK|CHF)\s?
        (?P<a>\d{1,3}(?:[,.\s]\d{3})*(?:\.\d+)?)\s?(?P<ak>k)?
        (?:\s*(?:-|–|—|to)\s*(?:\$|€|£|USD|EUR|GBP|SEK|NOK|DKK|CHF)?\s?(?P<b>\d{1,3}(?:[,.\s]\d{3})*(?:\.\d+)?)\s?(?P<bk>k)?)?
        (?P<post>\s?(?:USD|EUR|GBP|SEK|kr|NOK|DKK|CHF))?
        (?P<per>\s*(?:/|per|an|a)\s*(?:year|yr|annum|month|mo|hour|hr))?",
    );
    static SUF: OnceLock<Regex> = OnceLock::new();
    let suf = re(
        &SUF,
        r"(?ix)
        (?P<a>\d{1,3}(?:[\s.,]\d{3})+|\d{2,3})\s?(?P<ak>k)?
        (?:\s*(?:-|–|—|to)\s*(?P<b>\d{1,3}(?:[\s.,]\d{3})+|\d{2,3})\s?(?P<bk>k)?)?
        \s?(?P<post>SEK|kr|NOK|DKK|EUR|USD|GBP|CHF)\b
        (?P<per>\s*(?:/|per|an|a|i)\s*(?:year|yr|annum|month|mo|månad|hour|hr|timme))?",
    );
    for caps in r.captures_iter(desc).chain(suf.captures_iter(desc)) {
        let cur = |s: &str| match s.trim().to_uppercase().as_str() {
            "$" | "USD" => "USD",
            "€" | "EUR" => "EUR",
            "£" | "GBP" => "GBP",
            "KR" | "SEK" => "SEK",
            x => RATES.iter().find(|(c, _)| *c == x).map_or("", |(c, _)| c),
        };
        let currency = caps.name("pre").or(caps.name("post")).map_or("", |m| cur(m.as_str()));
        if currency.is_empty() {
            continue;
        }
        let bk = caps.name("bk").map(|m| m.as_str());
        let ak = caps.name("ak").map(|m| m.as_str()).or(bk);
        let Some(a) = amount(&caps["a"], ak) else { continue };
        let b = caps.name("b").and_then(|m| amount(m.as_str(), bk)).unwrap_or(a);
        let per = caps.name("per").map_or(String::new(), |m| m.as_str().to_lowercase());
        let period = if per.contains("hour") || per.contains("hr") || per.contains("timme") {
            "hour"
        } else if per.contains("mo") || per.contains("månad") {
            "month"
        } else {
            "year"
        };
        let mult = match period {
            "hour" => 2080.0,
            "month" => 12.0,
            _ => 1.0,
        };
        let rate = RATES.iter().find(|(c, _)| *c == currency).map_or(0.0, |(_, r)| *r);
        let (lo, hi) = (a.min(b) * mult * rate, a.max(b) * mult * rate);
        // Implausible yearly pay (a funding round, a headcount, a price) is not a salary.
        if !(150_000.0..=25_000_000.0).contains(&lo) || hi > lo * 3.0 {
            continue;
        }
        return Some(Salary {
            min: a.min(b),
            max: a.max(b),
            currency: currency.to_string(),
            period: period.to_string(),
            sek_year_min: lo.round(),
            sek_year_max: hi.round(),
            quote: caps[0].trim().to_string(),
            rates_as_of: RATES_AS_OF,
        });
    }
    None
}

/// HTML to plain lines: block tags break lines, `<li>` becomes "- ", headings stand alone, entities decoded.
pub fn html_to_text(h: &str) -> String {
    if !h.contains('<') {
        return h.to_string();
    }
    static T: OnceLock<Regex> = OnceLock::new();
    let tag = re(&T, r"(?is)<(/?)([a-z0-9]+)[^>]*>");
    let out = tag.replace_all(h, |c: &regex::Captures| {
        let close = &c[1] == "/";
        match c[2].to_lowercase().as_str() {
            "li" if !close => "\n- ".to_string(),
            "br" | "p" | "div" | "ul" | "ol" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "tr" | "section"
            | "header" => "\n".to_string(),
            _ => String::new(),
        }
    });
    let mut t = out.to_string();
    for (a, b) in [
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&rsquo;", "\u{2019}"),
        ("&lsquo;", "\u{2018}"),
        ("&mdash;", "\u{2014}"),
        ("&ndash;", "\u{2013}"),
        ("\u{a0}", " "),
    ] {
        t = t.replace(a, b);
    }
    t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

pub fn parse(title: &str, desc: &str) -> Parsed {
    let text = html_to_text(desc);
    let desc = text.as_str();
    let requirements = requirements(desc);
    let years_min = requirements
        .iter()
        .filter(|r| r.class != Class::Nice)
        .find_map(|r| r.years)
        .or_else(|| requirements.iter().find_map(|r| r.years));
    let (v, vq) = visa(desc);
    let salary = salary(desc);
    Parsed {
        seniority: seniority(title, years_min),
        requirements,
        years_min,
        visa: v,
        visa_quote: vq,
        salary_status: if salary.is_some() { "stated" } else { "absent" },
        salary,
    }
}
