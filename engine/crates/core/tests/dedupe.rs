use kanithanj_core::dedupe::{judge, parse_confirmations, parse_ledger, Query};

#[test]
fn a_confirmation_blocks_with_its_date_and_source() {
    let confirms = parse_confirmations(
        r#"{"company":"Northwind AB","role":"Senior Backend Engineer","ats":"ashby","received":"2026-11-01","message_id":"msg-synthetic-1"}"#,
    )
    .unwrap();
    let v = judge(&Query {
        company: "northwind",
        role: "Backend Engineer",
        evergreen: false,
        ledger: &[],
        confirmations: &confirms,
    });
    assert_eq!(v.blocks.len(), 1);
    assert_eq!(v.blocks[0].date, "2026-11-01");
    assert_eq!(v.blocks[0].source, "ats-confirmation ashby");
    assert!(v.warnings.iter().any(|w| w.contains("seen before")));
}

#[test]
fn a_submitted_ledger_row_blocks_and_a_prepared_row_only_warns() {
    let ledger = parse_ledger(
        r#"{"company":"Brightlend","role":"Product Engineer","link":"https://jobs.example.test/b/1","status":"prepared","cv_version":"v1"}
{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"submitted","submit_time":"2026-10-26T19:00:00+01:00","cv_version":"v1"}"#,
    )
    .unwrap();
    let blocked = judge(&Query {
        company: "Northwind",
        role: "Backend Engineer",
        evergreen: false,
        ledger: &ledger,
        confirmations: &[],
    });
    assert_eq!(blocked.blocks[0].date, "2026-10-26");
    assert_eq!(blocked.blocks[0].source, "ledger");
    let warned = judge(&Query {
        company: "Brightlend",
        role: "Product Engineer",
        evergreen: false,
        ledger: &ledger,
        confirmations: &[],
    });
    assert!(warned.blocks.is_empty());
    assert!(warned.warnings.iter().any(|w| w.contains("seen before") && w.contains("ledger")));
}

#[test]
fn an_evergreen_posting_warns_without_a_prior() {
    let v = judge(&Query { company: "Tidepool", role: "Engineer", evergreen: true, ledger: &[], confirmations: &[] });
    assert!(v.blocks.is_empty());
    assert!(v.warnings.iter().any(|w| w.contains("evergreen")));
}

#[test]
fn a_confirmation_line_with_an_email_or_a_body_is_refused() {
    let err = parse_confirmations(
        r#"{"company":"Northwind","role":"Engineer","ats":"ashby","received":"2026-11-01","message_id":"m","email":"a@example.test"}"#,
    )
    .unwrap_err();
    assert!(err.contains("email"), "{err}");
    let err = parse_confirmations(
        r#"{"company":"Northwind","role":"Engineer","ats":"ashby","received":"2026-11-01","message_id":"m","body":"thanks"}"#,
    )
    .unwrap_err();
    assert!(err.contains("body"), "{err}");
}

fn judge_one(company: &str, role: &str, ledger: &str) -> kanithanj_core::dedupe::Verdict {
    let ledger = parse_ledger(ledger).unwrap();
    judge(&Query { company, role, evergreen: false, ledger: &ledger, confirmations: &[] })
}

#[test]
fn missing_status_blocks_and_names_the_status() {
    let v = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1"}"#,
    );
    assert_eq!(v.blocks.len(), 1);
    assert!(v.blocks[0].reason.contains("missing"), "{}", v.blocks[0].reason);
}

#[test]
fn unknown_status_blocks_and_names_the_status() {
    let v = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"holding"}"#,
    );
    assert_eq!(v.blocks.len(), 1);
    assert!(v.blocks[0].reason.contains("holding"), "{}", v.blocks[0].reason);
}

#[test]
fn submitted_status_matches_case_insensitively() {
    let v = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"Submitted","submit_time":"2026-10-26T19:00:00+01:00"}"#,
    );
    assert_eq!(v.blocks.len(), 1);
    assert_eq!(v.blocks[0].date, "2026-10-26");
    assert!(v.blocks[0].reason.to_ascii_lowercase().contains("submitted"), "{}", v.blocks[0].reason);
}

#[test]
fn remote_sensing_engineer_keeps_remote_in_the_title_key() {
    let same = judge_one(
        "Northwind",
        "Remote Sensing Engineer",
        r#"{"company":"Northwind","role":"Remote Sensing Engineer","link":"https://jobs.example.test/n/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}"#,
    );
    assert_eq!(same.blocks.len(), 1, "{same:?}");
    let other = judge_one(
        "Northwind",
        "Remote Sensing Engineer",
        r#"{"company":"Northwind","role":"Sensing Engineer","link":"https://jobs.example.test/n/2","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}"#,
    );
    assert!(other.blocks.is_empty(), "{other:?}");
}

#[test]
fn links_that_differ_by_host_case_slash_or_application_are_one_link() {
    let rows = parse_ledger(
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://Jobs.Example.Test/n/1/application","status":"prepared","submit_time":"2026-10-01T00:00:00Z"}
{"company":"Northwind","role":"Backend Engineer","link":"https://www.jobs.example.test/n/1/?utm_source=x","status":"submitted","submit_time":"2026-10-02T00:00:00Z"}
{"company":"Northwind","role":"Platform Engineer","link":"https://jobs.example.test/n/2","status":"submitted","submit_time":"2026-10-03T00:00:00Z"}"#,
    )
    .unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let backend = rows.iter().find(|r| r.role == "Backend Engineer").unwrap();
    assert_eq!(backend.status, "submitted");
    assert_eq!(backend.date, "2026-10-02");
}

#[test]
fn a_later_prepared_row_never_clears_an_earlier_submitted_row() {
    let v = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"prepared","submit_time":"2026-10-02T00:00:00Z"}"#,
    );
    assert_eq!(v.blocks.len(), 1, "{v:?}");
    assert_eq!(v.blocks[0].date, "2026-10-01");
    assert_eq!(v.blocks[0].reason, "status submitted");
    let resubmitted = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"prepared","submit_time":"2026-10-01T00:00:00Z"}
{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"Submitted","submit_time":"2026-10-02T00:00:00Z"}"#,
    );
    assert_eq!(resubmitted.blocks.len(), 1, "{resubmitted:?}");
    assert_eq!(resubmitted.blocks[0].date, "2026-10-02");
}

#[test]
fn a_later_row_with_another_role_on_the_same_link_blocks_both_roles() {
    let ledger = r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"submitted","submit_time":"2026-10-01T00:00:00Z"}
{"company":"Northwind","role":"Data Engineer","link":"https://jobs.example.test/n/1","status":"prepared","submit_time":"2026-10-02T00:00:00Z"}"#;
    let first = judge_one("Northwind", "Backend Engineer", ledger);
    assert_eq!(first.blocks.len(), 1, "{first:?}");
    assert_eq!(first.blocks[0].reason, "status submitted");
    let second = judge_one("Northwind", "Data Engineer", ledger);
    assert_eq!(second.blocks.len(), 1, "{second:?}");
    assert_eq!(second.blocks[0].date, "2026-10-01");
    assert!(second.blocks[0].source.contains("same link"), "{second:?}");
}

#[test]
fn location_suffix_on_the_title_still_blocks() {
    let v = judge_one(
        "Northwind",
        "Senior Backend Engineer - Stockholm",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/n/1","status":"submitted","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(v.blocks.len(), 1, "{v:?}");
    let remote = judge_one(
        "Northwind",
        "Backend Engineer (Remote)",
        r#"{"company":"Northwind","role":"Backend Engineer","status":"applied","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(remote.blocks.len(), 1, "{remote:?}");
    let berlin = judge_one(
        "Northwind",
        "Backend Engineer | Berlin",
        r#"{"company":"Northwind","role":"Backend Engineer, Stockholm","status":"applied","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(berlin.blocks.len(), 1, "{berlin:?}");
}

#[test]
fn trailing_place_on_the_company_still_blocks() {
    let v = judge_one(
        "Acme",
        "Backend Engineer",
        r#"{"company":"Acme, Stockholm","role":"Backend Engineer","link":"https://jobs.example.test/a/1","status":"submitted","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(v.blocks.len(), 1, "{v:?}");
}

#[test]
fn same_company_different_role_stays_open() {
    let v = judge_one(
        "Acme",
        "Product Engineer",
        r#"{"company":"Acme, Stockholm","role":"Backend Engineer","link":"https://jobs.example.test/a/1","status":"submitted","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert!(v.blocks.is_empty(), "{v:?}");
}

#[test]
fn same_role_blocks_even_when_the_ledger_link_is_a_different_url() {
    let v = judge_one(
        "Northwind",
        "Backend Engineer",
        r#"{"company":"Northwind","role":"Backend Engineer","link":"https://jobs.example.test/old","status":"submitted","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(v.blocks.len(), 1, "{v:?}");
}

#[test]
fn full_stack_hyphen_matches_full_stack_words() {
    let v = judge_one(
        "Acme Synthetic",
        "Full Stack Engineer",
        r#"{"company":"Acme Synthetic","role":"Full-Stack Engineer","link":"https://jobs.example.test/a/2","status":"submitted","submit_time":"2026-10-26T00:00:00Z"}"#,
    );
    assert_eq!(v.blocks.len(), 1, "{v:?}");
}

#[test]
fn confirmation_keys_match_case_insensitively_and_any_email_or_body_key() {
    let email = parse_confirmations(
        r#"{"company":"Northwind","role":"Engineer","ats":"ashby","received":"2026-11-01","message_id":"m","Email":"a@example.test"}"#,
    )
    .unwrap_err();
    assert!(email.to_ascii_lowercase().contains("email"), "{email}");
    let nested = parse_confirmations(
        r#"{"company":"Northwind","role":"Engineer","ats":"ashby","received":"2026-11-01","message_id":"m","html_body":"thanks"}"#,
    )
    .unwrap_err();
    assert!(nested.to_ascii_lowercase().contains("body"), "{nested}");
    let from = parse_confirmations(
        r#"{"company":"Northwind","role":"Engineer","ats":"ashby","received":"2026-11-01","message_id":"m","From":"board"}"#,
    )
    .unwrap_err();
    assert!(from.to_ascii_lowercase().contains("from"), "{from}");
}
