use kanithanj_app::posting::{html_to_text, parse, requirements, salary, seniority, visa, years, Class};
use kanithanj_app::postings::{ats_id, canon_url, classify_page, fingerprint, similarity, Incoming};
use kanithanj_app::{bundled, store::Store, CHARTS};
use serde_json::Value;
use std::path::Path;

fn fx(p: &str) -> String {
    format!("{}/../../contract/fixtures/postings/{p}", env!("CARGO_MANIFEST_DIR"))
}
fn rows() -> Vec<Value> {
    std::fs::read_to_string(fx("postings.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}
fn open(p: &Path) -> Store {
    Store::open(p, "laptop-1", CHARTS.iter().map(|(id, _)| bundled(id).unwrap()).collect()).unwrap()
}
fn inc(r: &Value) -> Incoming<'_> {
    let s = |k: &str| r[k].as_str().unwrap();
    Incoming {
        url: s("url"),
        source: s("source"),
        company: s("company"),
        title: s("title"),
        location: s("location"),
        description: s("description"),
    }
}

#[test]
fn parses_required_nice_years_salary_visa_from_html() {
    let r = rows();
    let p = parse("Senior Product Engineer", r[0]["description"].as_str().unwrap());
    let got: Vec<(&str, Class)> = p.requirements.iter().map(|q| (q.text.as_str(), q.class)).collect();
    assert_eq!(
        got,
        [
            ("5+ years building web products with TypeScript", Class::Required),
            ("Experience with React", Class::Required),
            ("Postgres experience is a plus", Class::Nice),
            ("Rust", Class::Nice),
            ("You must have shipped a design system", Class::Unclassified),
        ]
    );
    assert_eq!(p.requirements[0].heading, "What you need");
    assert_eq!(p.years_min, Some(5));
    assert_eq!(p.seniority, "senior");
    assert_eq!((p.visa, p.visa_quote.as_deref()), ("no", Some("unable to sponsor")));
    let s = p.salary.unwrap();
    assert_eq!((s.currency.as_str(), s.period.as_str(), s.min, s.max), ("USD", "year", 150000.0, 190000.0));
    assert_eq!(s.sek_year_min, 1_590_000.0);
    assert_eq!(p.salary_status, "stated");
}

#[test]
fn plain_text_swedish_pay_per_month_and_visa_yes() {
    let r = rows();
    let p = parse("Backend Engineer", r[3]["description"].as_str().unwrap());
    assert_eq!(p.requirements.len(), 3);
    assert_eq!(p.requirements[2].class, Class::Nice);
    assert_eq!(p.years_min, Some(3));
    assert_eq!(p.seniority, "mid");
    assert_eq!(p.visa, "yes");
    let s = p.salary.unwrap();
    assert_eq!(
        (s.currency.as_str(), s.period.as_str(), s.sek_year_min, s.sek_year_max),
        ("SEK", "month", 660_000.0, 780_000.0)
    );
    let none = parse("Engineer", "We raised $500M in our Series F. Lunch stipend of $75.");
    assert_eq!((none.salary_status, none.visa, none.seniority), ("absent", "unknown", "unknown"));
}

#[test]
fn small_rules() {
    assert_eq!(years("10+ yrs of Go"), Some(10));
    assert_eq!(years("2-4 years"), Some(2));
    assert_eq!(years("since 2019"), None);
    assert_eq!(years("40 years old company"), None);
    for (t, s) in [
        ("Staff Engineer", "staff"),
        ("Principal SWE", "principal"),
        ("Tech Lead, Payments", "lead"),
        ("Senior Product Manager", "senior"),
        ("Engineering Manager", "lead"),
        ("Junior Developer", "junior"),
        ("Software Engineer II", "mid"),
        ("Software Engineer", "unknown"),
    ] {
        assert_eq!(seniority(t, None), s, "{t}");
    }
    assert_eq!(seniority("Software Engineer", Some(8)), "staff");
    assert_eq!(seniority("Software Engineer", Some(5)), "senior");
    assert_eq!(seniority("Software Engineer", Some(1)), "junior");
    assert_eq!(visa("We do sponsor visas! However not for every role").0, "yes");
    assert_eq!(visa("Visa support offered, but you must be authorized to work in the US").0, "no");
    assert_eq!(salary("€66,000 - €91,000").unwrap().sek_year_min, 745_800.0);
    assert_eq!(salary("£107k–£150k").unwrap().max, 150_000.0);
    assert_eq!(salary("$60/hour").unwrap().period, "hour");
    assert!(salary("$100 - $900,000").is_none(), "an implausible spread is not a salary");
    assert_eq!(html_to_text("<p>a&nbsp;b</p><ul><li>c &amp; d</li></ul>"), "a b\n- c & d");
    assert_eq!(html_to_text("plain"), "plain");
    assert!(requirements("Just prose with no headings.\n- a bullet").is_empty());
}

#[test]
fn urls_ids_and_similarity() {
    assert_eq!(canon_url("https://www.Jobs.AshbyHQ.com/x/abc/?q=1#top"), "jobs.ashbyhq.com/x/abc");
    assert_eq!(
        canon_url("https://job-boards.greenhouse.io/a/jobs/123456/application"),
        "boards.greenhouse.io/a/jobs/123456"
    );
    assert_eq!(
        ats_id("https://jobs.lever.co/x/AAAAAAAA-bbbb-4ccc-8ddd-eeeeeeeeeeee/apply").unwrap(),
        "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"
    );
    assert_eq!(ats_id("https://boards.greenhouse.io/a/jobs/7000001").unwrap(), "n7000001");
    assert_eq!(ats_id("https://example.com/careers/backend"), None);
    assert_eq!(
        fingerprint("Synthwave Labs AB", "Senior  Product-Engineer", "Stockholm"),
        fingerprint("synthwave labs", "senior product engineer", "STOCKHOLM")
    );
    assert_eq!(similarity("one two three four", "one two three four"), 1.0);
    assert_eq!(similarity("", ""), 0.0, "no description, no fingerprint merge");
    assert!(similarity("a b c d e f", "a b c x y z") < 0.9);
}

#[test]
fn page_rules_match_posting_check() {
    let u = "https://boards.greenhouse.io/a/jobs/7000001";
    assert_eq!(classify_page(u, 404, u, "").0, "closed");
    assert_eq!(classify_page(u, 410, u, "").0, "closed");
    assert_eq!(classify_page(u, 500, u, "").0, "unknown");
    assert_eq!(classify_page(u, 200, "https://boards.greenhouse.io/a", "").0, "closed");
    assert_eq!(classify_page(u, 200, u, "Sorry, this job is no longer available").0, "closed");
    assert_eq!(classify_page(u, 200, u, "Apply now").0, "open");
}

#[test]
fn dedupe_across_boards_and_close_without_deleting() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("k.db");
    let mut s = open(&db);
    let merged: Vec<bool> = rows().iter().map(|r| s.ingest_posting(&inc(r)).unwrap().1).collect();
    // LinkedIn copy merges by fingerprint + similar text; the /application variant by ATS id; the gh_src variant by URL;
    // the other Fjordbyte "Backend Engineer" has a different text and id, so it stays separate.
    assert_eq!(merged, [false, true, true, false, true, false]);
    let ps = s.postings().unwrap();
    assert_eq!(ps.len(), 3);
    assert_eq!(
        ps[0]["url"], "https://jobs.ashbyhq.com/synthwave/11111111-2222-4333-8444-555555555555",
        "ATS-direct URL preferred"
    );
    assert_eq!(ps[0]["urls"].as_array().unwrap().len(), 3);
    assert_eq!(ps[0]["parsed"]["salary_status"], "stated");
    // re-ingesting is idempotent
    for r in rows() {
        assert!(s.ingest_posting(&inc(&r)).unwrap().1);
    }
    assert_eq!(s.postings().unwrap().len(), 3);
    // posting_check.py output: closed is recorded with evidence; unknown URLs are ignored
    assert_eq!(
        s.record_check("https://boards.greenhouse.io/fjordbyte/jobs/7000002", "closed", "boards-api job 404")
            .unwrap()
            .as_deref(),
        Some("closed")
    );
    assert_eq!(s.record_check("https://example.com/x", "closed", "HTTP 404").unwrap(), None);
    // an "open" check never reopens a closed posting
    assert_eq!(
        s.record_check("https://boards.greenhouse.io/fjordbyte/jobs/7000002", "open", "200").unwrap().as_deref(),
        Some("closed")
    );
    // a full pull without the LinkedIn-only listing closes nothing that is still on its ATS; missing from the pull closes
    assert_eq!(
        s.close_missing("ats:greenhouse", &["https://boards.greenhouse.io/fjordbyte/jobs/7000002".into()]).unwrap(),
        1
    );
    let ps = s.postings().unwrap();
    assert_eq!(ps.iter().filter(|p| p["status"] == "closed").count(), 2);
    assert_eq!(ps[1]["closed_reason"], "missing from the ats:greenhouse pull");
    // never deleted
    s.close().unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    assert!(c.execute("DELETE FROM posting", []).is_err());
    assert_eq!(c.query_row("SELECT count(*) FROM posting", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
}

#[test]
fn same_numeric_id_on_another_host_is_a_different_role() {
    let d = tempfile::tempdir().unwrap();
    let mut st = open(&d.path().join("k.db"));
    let a = Incoming {
        url: "https://boards.greenhouse.io/fjordbyte/jobs/7000001",
        source: "ats:greenhouse",
        company: "Fjordbyte",
        title: "Backend Engineer",
        location: "Göteborg",
        description: "Go services for invented teams.",
    };
    let b = Incoming {
        url: "https://apply.workable.com/otherco/j/7000001",
        source: "ats:workable",
        company: "Otherco",
        title: "Designer",
        location: "Oslo",
        description: "Figma work for invented teams.",
    };
    let (ia, _) = st.ingest_posting(&a).unwrap();
    let (ib, merged) = st.ingest_posting(&b).unwrap();
    assert!(!merged);
    assert_ne!(ia, ib);
}

#[test]
fn job_id_query_keys_keep_search_page_postings_apart() {
    assert_eq!(canon_url("https://x.test/jobs/search?q=1&gh_jid=42#a"), "x.test/jobs/search?gh_jid=42");
    assert_eq!(canon_url("https://x.test/jobs/search?jid=7&ashby_jid=9"), "x.test/jobs/search?ashby_jid=9&jid=7");
    assert_eq!(ats_id("https://x.test/jobs/search?gh_jid=7000042").unwrap(), "n7000042");
    let d = tempfile::tempdir().unwrap();
    let mut st = open(&d.path().join("k.db"));
    let mk = |url, title| Incoming {
        url,
        source: "ats:greenhouse",
        company: "Synthwave Labs",
        title,
        location: "Remote",
        description: "",
    };
    let (ia, _) = st.ingest_posting(&mk("https://x.test/jobs/search?gh_jid=7000041", "Backend Engineer")).unwrap();
    let (ib, merged) = st.ingest_posting(&mk("https://x.test/jobs/search?gh_jid=7000042", "Designer")).unwrap();
    assert!(!merged, "different gh_jid on the same search page is a different role");
    assert_ne!(ia, ib);
    let (ic, merged) = st.ingest_posting(&mk("https://x.test/jobs/search?gh_jid=7000042&utm=x", "Designer")).unwrap();
    assert!(merged);
    assert_eq!(ib, ic);
}

#[test]
fn urls_and_checks_cannot_be_deleted_and_closed_cannot_reopen() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("k.db");
    let mut st = open(&db);
    let a = Incoming {
        url: "https://boards.greenhouse.io/fjordbyte/jobs/7000009",
        source: "ats:greenhouse",
        company: "Fjordbyte",
        title: "Backend Engineer",
        location: "Göteborg",
        description: "x",
    };
    st.ingest_posting(&a).unwrap();
    st.record_check(a.url, "closed", "HTTP 404").unwrap();
    assert_eq!(st.record_check(a.url, "open", "HTTP 200").unwrap().as_deref(), Some("closed"));
    st.close().unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    assert!(c.execute("DELETE FROM posting_url", []).is_err());
    assert!(c.execute("DELETE FROM link_check", []).is_err());
    assert!(c.execute("DELETE FROM posting", []).is_err());
    assert!(c.execute("UPDATE posting SET status='open'", []).is_err());
}

#[test]
fn other_ats_query_ids_are_kept_and_tracking_is_dropped() {
    assert_eq!(
        canon_url("https://careers.x.test/job?career_job_req_id=123&utm_source=li&utm_medium=x&gclid=g&fbclid=f"),
        "careers.x.test/job?career_job_req_id=123"
    );
    assert_eq!(canon_url("https://x.test/apply?jobId=55&ref=feed"), "x.test/apply?jobId=55");
    assert_ne!(canon_url("https://x.test/jobs?requisitionId=1"), canon_url("https://x.test/jobs?requisitionId=2"));
    assert_eq!(canon_url("https://x.test/jobs/9?utm_campaign=c&lever-source=s"), "x.test/jobs/9");
}

/// A source that knows the firm and place fills them in on a later merge when they were empty; it never overwrites.
#[test]
fn merge_fills_a_missing_firm_and_place_and_never_overwrites() {
    let d = tempfile::tempdir().unwrap();
    let mut st = open(&d.path().join("k.db"));
    let url = "https://jobs.example.test/fill/1";
    let bare = Incoming { url, source: "pull", company: "", title: "Engineer", location: "", description: "" };
    let (id, merged) = st.ingest_posting(&bare).unwrap();
    assert!(!merged);
    let named = Incoming { company: "Acme", location: "Berlin", ..bare };
    assert_eq!(st.ingest_posting(&named).unwrap(), (id, true));
    let other = Incoming { company: "Other", location: "Paris", ..bare };
    st.ingest_posting(&other).unwrap();
    let c = rusqlite::Connection::open(d.path().join("k.db")).unwrap();
    let got: (String, String) =
        c.query_row("SELECT company, location FROM posting WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(got, ("Acme".into(), "Berlin".into()));
}
