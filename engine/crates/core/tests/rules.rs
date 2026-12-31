//! Ported from prototype tests/test_rules.py (9 cases).
use kanithanj_core::rules::{apply_hard_rules, firm_key, DropReason, HistoryRow, Profile};
use kanithanj_core::sweep::Posting;
use kanithanj_core::why::{decide, Verdict};

const NOW: &str = "2026-10-19T12:00:00+00:00";

fn post(id: &str, firm: &str, title: &str) -> Posting {
    Posting {
        posting_id: id.into(),
        firm: firm.into(),
        title: title.into(),
        open: true,
        work_permit: Some("yes".into()),
        published_at: Some("2026-10-18T00:00:00Z".into()),
        ..Posting::default()
    }
}
fn hist(firm: &str, title: &str, outcome: &str, at: &str) -> HistoryRow {
    HistoryRow { firm: firm.into(), title: title.into(), outcome: outcome.into(), at: at.into() }
}
fn prof() -> Profile {
    Profile { daily_cap: 3, ..Profile::default() }
}
fn only_drop(p: Posting, h: Vec<HistoryRow>) -> DropReason {
    let out = apply_hard_rules(&[p], &prof(), &h, NOW).unwrap();
    assert!(out.survivors.is_empty());
    out.drops[0].reason
}

#[test]
fn rule_ineligible() {
    let mut p = post("1", "A", "Engineer");
    p.work_permit = Some("no".into());
    assert_eq!(only_drop(p, vec![]), DropReason::Ineligible);
}
#[test]
fn rule_closed() {
    let mut p = post("1", "A", "Engineer");
    p.open = false;
    assert_eq!(only_drop(p, vec![]), DropReason::Closed);
}
#[test]
fn rule_stale() {
    let mut p = post("1", "A", "Engineer");
    p.published_at = Some("2026-09-01T00:00:00Z".into());
    assert_eq!(only_drop(p, vec![]), DropReason::Stale);
}
#[test]
fn rule_same_firm_reject() {
    let h = vec![hist("a", "Senior Engineer", "rejected", "2026-08-01T00:00:00Z")];
    assert_eq!(only_drop(post("1", "A", "Engineer"), h), DropReason::SameFirmReject);
}

#[test]
fn firm_key_strips_case_whitespace_and_legal_suffixes() {
    let want = firm_key("Acme");
    for name in [
        "Acme AB",
        "acme",
        "  Acme  ",
        "Acme Inc.",
        "ACME Ltd",
        "Acme, Inc.",
        "Acme Limited",
        "Acme AB (publ)",
        "Acme A/S",
        "Acme S.A.",
    ] {
        assert_eq!(firm_key(name), want, "{name}");
    }
    assert_eq!(firm_key("Acme Labs AB"), firm_key("acme-labs"));
    assert_ne!(firm_key("Acme Labs"), firm_key("Acme"), "Labs is part of the name, not a legal suffix");
}

#[test]
fn same_firm_reject_matches_normalized_firm_not_title() {
    let h = vec![hist("Acme AB", "AI Software Engineer", "rejected", "2026-08-20T00:00:00Z")];
    let p = post("acme-fs-product", "Acme", "Fullstack Engineer - Product Engineering");
    let out = apply_hard_rules(&[p], &prof(), &h, NOW).unwrap();
    assert!(out.survivors.is_empty(), "{out:?}");
    assert_eq!(out.drops[0].reason, DropReason::SameFirmReject);
    assert!(out.drops[0].detail.contains("AI Software Engineer"), "{}", out.drops[0].detail);
    assert!(out.drops[0].detail.contains("2026-08-20"), "{}", out.drops[0].detail);
}

#[test]
fn same_firm_reject_cites_the_latest_rejection() {
    let h = vec![
        hist("Acme", "Engineer", "rejected", "2026-07-01T00:00:00Z"),
        hist("Acme Inc.", "Staff Engineer", "rejected", "2026-09-20T00:00:00Z"),
    ];
    let p = post("1", "ACME Ltd", "Product Engineer");
    let out = apply_hard_rules(&[p], &prof(), &h, NOW).unwrap();
    assert_eq!(out.drops[0].reason, DropReason::SameFirmReject);
    assert!(out.drops[0].detail.contains("Staff Engineer"), "{}", out.drops[0].detail);
    assert!(out.drops[0].detail.contains("2026-09-20"), "{}", out.drops[0].detail);
    assert!(!out.drops[0].detail.contains("2026-07-01"), "{}", out.drops[0].detail);
}

#[test]
fn same_firm_reject_passes_when_latest_is_outside_the_window() {
    let h = vec![
        hist("Acme", "Engineer", "rejected", "2026-01-01T00:00:00Z"),
        hist("Acme AB", "Staff Engineer", "rejected", "2026-06-01T00:00:00Z"),
    ];
    let out = apply_hard_rules(&[post("1", "Acme", "Product Engineer")], &prof(), &h, NOW).unwrap();
    assert_eq!(out.survivors.len(), 1, "{out:?}");
}

#[test]
fn same_firm_reject_does_not_match_a_different_firm() {
    let h = vec![hist("Acme AB", "Engineer", "rejected", "2026-08-20T00:00:00Z")];
    let out = apply_hard_rules(&[post("1", "Contoso", "Engineer")], &prof(), &h, NOW).unwrap();
    assert_eq!(out.survivors.len(), 1, "{out:?}");
}

#[test]
fn same_firm_reject_matches_listed_and_dotted_suffixes() {
    for firm in ["Acme AB (publ)", "Acme A/S", "Acme S.A."] {
        let h = vec![hist(firm, "Designer", "rejected", "2026-08-20T00:00:00Z")];
        let out = apply_hard_rules(&[post("1", "Acme", "Engineer")], &prof(), &h, NOW).unwrap();
        assert!(out.survivors.is_empty(), "{firm} {out:?}");
        assert_eq!(out.drops[0].reason, DropReason::SameFirmReject, "{firm}");
        assert!(out.drops[0].detail.contains("Designer"), "{}", out.drops[0].detail);
        assert!(out.drops[0].detail.contains("2026-08-20"), "{}", out.drops[0].detail);
    }
}

#[test]
fn why_same_firm_reject_cites_title_and_date() {
    let h = vec![hist("Acme AB", "AI Software Engineer", "rejected", "2026-08-20T00:00:00Z")];
    let p = post("acme-fs-product", "Acme", "Fullstack Engineer - Product Engineering");
    let rs = decide(&p, &prof(), &h, NOW).unwrap();
    let r = rs.iter().find(|r| r.rule_id == "rules.same_firm_reject").unwrap();
    assert_eq!(r.verdict, Verdict::Drop);
    assert!(r.detail.contains("AI Software Engineer"), "{}", r.detail);
    assert!(r.detail.contains("2026-08-20"), "{}", r.detail);
}
#[test]
fn rule_duplicate() {
    let h = vec![hist("A", "Engineer", "applied", "2026-10-01T00:00:00Z")];
    assert_eq!(only_drop(post("1", "A", "Engineer"), h), DropReason::Duplicate);
}

#[test]
fn reject_outside_window_passes() {
    let h = vec![hist("A", "Engineer", "rejected", "2026-06-01T00:00:00Z")];
    assert_eq!(apply_hard_rules(&[post("1", "A", "Engineer")], &prof(), &h, NOW).unwrap().survivors.len(), 1);
}

#[test]
fn unknown_eligibility_surfaces_not_fails() {
    let mut p = post("1", "A", "Engineer");
    p.work_permit = Some("unknown".into());
    let out = apply_hard_rules(&[p], &prof(), &[], NOW).unwrap();
    assert_eq!(out.survivors.len(), 1);
    assert_eq!(out.notes[0].note, "eligibility unknown");
}

#[test]
fn cap_and_same_firm_guard_and_recency_order() {
    let mut a = post("a", "F1", "Engineer");
    a.published_at = Some("2026-10-10T00:00:00Z".into());
    let mut e = post("e", "F4", "Engineer");
    e.published_at = Some("2026-10-01T00:00:00Z".into());
    let ps = [a, post("b", "F2", "Engineer"), post("c", "F2", "Designer"), post("d", "F3", "Engineer"), e];
    let out = apply_hard_rules(&ps, &prof(), &[], NOW).unwrap();
    let ids: Vec<&str> = out.survivors.iter().map(|p| p.posting_id.as_str()).collect();
    assert_eq!(ids, ["b", "d", "a"]);
    let drops: Vec<(&str, DropReason)> = out.drops.iter().map(|d| (d.posting_id.as_str(), d.reason)).collect();
    assert_eq!(drops, [("c", DropReason::Duplicate), ("e", DropReason::DailyCap)]);
}

#[test]
fn pure() {
    let ps = [post("1", "A", "Engineer"), post("2", "B", "Engineer")];
    assert_eq!(apply_hard_rules(&ps, &prof(), &[], NOW), apply_hard_rules(&ps.clone(), &prof(), &[], NOW));
}
