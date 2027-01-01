use kanithanj_app::matching::{match_posting, skills_in, tier_weight, Fact, Profile};
use kanithanj_app::posting::parse;
use kanithanj_app::today::{family, quota, region, score, Filters, Input, Row};
use kanithanj_app::{bundled, store::Store, CHARTS};
use serde_json::Value;
use std::path::Path;

fn fact(skill: &str, tier: &str, status: &str) -> Fact {
    Fact { skill: skill.into(), tier: tier.into(), claim: format!("c:{skill}"), status: status.into() }
}
fn prof() -> Profile {
    Profile {
        facts: vec![
            fact("TypeScript", "proven", "verified"),
            fact("React", "declared", "verified"),
            fact("Next.js", "proven", "verified"),
            fact("Rust", "declared", "check"),
        ],
        months: 72,
    }
}

#[test]
fn skills_and_weights() {
    assert_eq!(
        skills_in("TypeScript, React and Node.js; ideally Go or Rust"),
        ["TypeScript", "React", "Node.js", "Rust", "Go"]
    );
    assert!(skills_in("we go to market").is_empty(), "plain 'go' is not Go");
    assert!(skills_in("Javascripting").is_empty());
    assert_eq!(skills_in("either Vue or React."), ["React", "Vue"], "a full stop ends the name");
    assert_eq!(skills_in("node.js and react.js"), ["React", "Node.js"]);
    assert!(skills_in("reacts.").is_empty());
    assert_eq!(skills_in("C++ and C#"), ["C++", "C#"]);
    assert_eq!(
        (tier_weight("proven"), tier_weight("implied"), tier_weight("declared"), tier_weight("check")),
        (1.0, 0.6, 0.4, 0.0)
    );
}

#[test]
fn every_requirement_is_explained() {
    let d = "What you need:\n- 5+ years with TypeScript\n- React\n- Rust\n- Go or Kotlin\n- Strong ownership\nNice to have:\n- JavaScript";
    let m = match_posting(&parse("Senior Engineer", d), &prof());
    let st: Vec<&str> = m.items.iter().map(|i| i.status).collect();
    assert_eq!(st, ["covered", "partial", "needs_yes", "missing", "unscored", "partial"]);
    // React is proven through Next.js (implied 0.6), which beats the declared 0.4 claim
    assert_eq!((m.items[1].covers[0].tier.as_str(), m.items[1].covers[0].points), ("implied", 0.6));
    // Rust is in the profile but unverified: shown, scores 0
    assert_eq!(m.items[2].covers[0].unverified.as_deref(), Some("c:Rust"));
    assert_eq!(m.items[2].covers[0].state, "unconfirmed");
    assert_eq!(m.items[0].covers[0].state, "confirmed");
    assert_eq!(m.items[3].covers[0].state, "not_found");
    assert_eq!(m.items[5].covers[0].tier, "implied");
    // Rust was found but waits for your yes: it is not missing
    assert_eq!(m.missing, ["Go", "Kotlin"]);
    assert_eq!(
        m.unconfirmed.iter().map(|u| (u.skill.as_str(), u.claim.as_str())).collect::<Vec<_>>(),
        [("Rust", "c:Rust")]
    );
    assert!(m.skill_match > 0.0 && m.skill_match < 1.0);
    let short = Profile { months: 12, ..prof() };
    let m = match_posting(&parse("x", d), &short);
    assert_eq!(m.items[0].years_ok, Some(false));
    assert!(m.missing.contains(&"5+ years".to_string()));
    let empty = match_posting(&parse("x", "no list here"), &prof());
    assert_eq!((empty.skill_match, empty.required_coverage), (0.0, None));
}

#[test]
fn regions_and_families() {
    for (l, r) in [
        ("Stockholm", "SE"),
        ("Berlin, Germany", "EU"),
        ("London, UK", "UK"),
        ("San Francisco, CA", "US"),
        ("Remote", "remote-anywhere"),
        ("Tokyo", "other"),
    ] {
        assert_eq!(region(l), r, "{l}");
    }
    assert_eq!(family("Senior Full-Stack Engineer"), Some("product"));
    assert_eq!(family("Forward Deployed Engineer"), Some("agentic"));
    assert_eq!(family("Staff Backend Engineer"), Some("general"));
    assert_eq!(family("Product Designer"), None);
    assert_eq!(family("Agent Operations Lead"), None);
    for t in [
        "Engineering Manager",
        "Software Engineering Manager",
        "Director of Engineering",
        "Head of Engineering",
        "VP Engineering",
        "Engineering Manager, Agents",
        "Senior Manager, Frontend Engineering",
        "CTO & Founding Engineer",
        "Manager, Forward Deployed Engineering",
    ] {
        assert_eq!(family(t), None, "{t} is management, not a target role");
    }
    assert_eq!(
        family("Senior Software Engineer, Engineering Platform"),
        Some("general"),
        "engineering in an IC title still passes"
    );
    for t in [
        "Software Engineer, Ads Manager",
        "Software Engineer - Mission Manager",
        "Frontend Engineer (Campaign Manager)",
    ] {
        assert!(family(t).is_some(), "{t}: a product name after the role is not a management title");
    }
}

#[test]
fn management_titles_fail_the_target_filter() {
    let p = parse("Engineering Manager", "What you need:\n- TypeScript");
    let pr = prof();
    let f = Filters::default();
    for title in ["Engineering Manager", "Director of Engineering"] {
        let i = input(title, "Stockholm", "", &p, Some(1));
        assert!(score(&i, &pr, &f).is_none(), "{title} dropped by target_only");
        let off = Filters { target_only: false, ..Filters::default() };
        let r = score(&i, &pr, &off).expect("shown when target_only is off");
        assert!(r.reasons.iter().any(|x| x.starts_with("-40")), "{title}: {:?}", r.reasons);
    }
}

fn input<'a>(
    title: &'a str,
    loc: &'a str,
    desc: &'a str,
    p: &'a kanithanj_app::posting::Parsed,
    age: Option<i64>,
) -> Input<'a> {
    Input { id: 1, url: "u", company: "Co", title, location: loc, description: desc, parsed: p, age_days: age }
}

#[test]
fn filters_never_exclude_silently_on_unknowns() {
    let desc = "Robot fleet for customers. Agentic tools. We are unable to sponsor visas.";
    let p = parse("Senior Software Engineer", desc);
    let f = Filters::default();
    assert!(
        score(&input("Senior Software Engineer", "San Francisco", desc, &p, Some(3)), &prof(), &f).is_none(),
        "US + no sponsorship hidden"
    );
    let r = score(&input("Senior Software Engineer", "Stockholm", desc, &p, None), &prof(), &f).unwrap();
    assert!(r.reasons.iter().any(|x| x.contains("a physical product")));
    assert!(r.reasons.iter().any(|x| x.contains("work with agents")));
    assert!(r.pending.contains(&"posted date unknown".to_string()));
    assert!(score(&input("Product Designer", "Stockholm", desc, &p, Some(1)), &prof(), &f).is_none());
    let all = Filters { target_only: false, ..Filters::default() };
    assert!(score(&input("Product Designer", "Stockholm", desc, &p, Some(1)), &prof(), &all).unwrap().reasons[0]
        .starts_with("-40"));
    let floor = Filters { salary_floor_sek: Some(900_000.0), ..Filters::default() };
    assert!(score(&input("Software Engineer", "Stockholm", desc, &p, Some(1)), &prof(), &floor)
        .unwrap()
        .pending
        .contains(&"salary not stated".to_string()));
    let low = parse("Software Engineer", "Salary €40,000 - €50,000");
    assert!(score(&input("Software Engineer", "Berlin", "", &low, Some(1)), &prof(), &floor).is_none());
    assert!(
        score(&input("Software Engineer", "Berlin", "", &low, Some(40)), &prof(), &Filters::default()).is_none(),
        "too old"
    );
    let reg = Filters {
        regions: vec!["SE".into()],
        seniority: vec!["staff".into()],
        text: "co engineer".into(),
        ..Filters::default()
    };
    assert!(score(&input("Senior Software Engineer", "Stockholm", "", &p, Some(1)), &prof(), &reg).is_none());
    let reg2 = Filters {
        regions: vec!["SE".into()],
        seniority: vec!["senior".into()],
        text: "co engineer".into(),
        ..Filters::default()
    };
    assert!(score(&input("Senior Software Engineer", "Stockholm", "", &p, Some(1)), &prof(), &reg2).is_some());
    let txt = Filters { text: "nomatch".into(), ..Filters::default() };
    assert!(score(&input("Senior Software Engineer", "Stockholm", "", &p, Some(1)), &prof(), &txt).is_none());
}

fn row(id: i64, region: &'static str, score: i64) -> Row {
    let p = parse("x", "");
    let mut r = kanithanj_app::today::score(
        &input("Software Engineer", "Stockholm", "", &p, Some(1)),
        &Profile::default(),
        &Filters::default(),
    )
    .unwrap();
    r.id = id;
    r.region = region;
    r.score = score;
    r
}

#[test]
fn quota_se40_eu20_us40_with_spillover() {
    let rows = vec![
        row(1, "US", 90),
        row(2, "US", 89),
        row(3, "US", 88),
        row(4, "US", 87),
        row(5, "US", 86),
        row(6, "SE", 50),
        row(7, "EU", 40),
        row(8, "EU", 39),
        row(9, "other", 95),
    ];
    let ids: Vec<i64> = quota(rows.clone(), 5).iter().map(|r| r.id).collect();
    // 5 slots: SE 2 (only 1 exists), EU 1, US 2; the free slot goes to the best remaining (other, 95)
    assert_eq!(ids, [9, 1, 2, 6, 7]);
    assert_eq!(quota(rows, 50).len(), 9, "never pads beyond what passed");
}

#[test]
fn today_is_built_and_persisted_as_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut s =
        Store::open(&dir.path().join("k.db"), "laptop-1", CHARTS.iter().map(|(id, _)| bundled(id).unwrap()).collect())
            .unwrap();
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contract/fixtures");
    s.import_linkedin(&fx.join("profile/linkedin")).unwrap();
    s.claim_event("skill:typescript:declared", "VERIFY").unwrap();
    for l in std::fs::read_to_string(fx.join("today/postings.jsonl")).unwrap().lines() {
        let r: Value = serde_json::from_str(l).unwrap();
        let g = |k: &str| r[k].as_str().unwrap();
        let (id, _) = s
            .ingest_posting(&kanithanj_app::postings::Incoming {
                url: g("url"),
                source: g("source"),
                company: g("company"),
                title: g("title"),
                location: g("location"),
                description: g("description"),
            })
            .unwrap();
        if !g("posted_at").is_empty() {
            s.set_posted(id, g("posted_at")).unwrap();
        }
    }
    let t = s.build_today(&Filters::default(), 10, "2026-10-23").unwrap();
    assert_eq!(t["considered"], 8);
    let titles: Vec<&str> = t["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap()).collect();
    assert_eq!(titles[0], "Senior Product Engineer");
    assert!(!titles.contains(&"Product Designer"));
    assert!(!titles.contains(&"Software Engineer, Fleet UI"), "US role that can't sponsor");
    assert!(!titles.contains(&"Frontend Engineer"), "52 days old");
    assert!(titles.contains(&"Staff Backend Engineer"));
    let first = &t["rows"][0]["match"]["items"][0];
    assert_eq!(first["covers"][0]["claim"], "skill:typescript:declared");
    assert_eq!(s.last_today().unwrap().unwrap(), t);
    assert!(s.build_today(&Filters::default(), 10, "yesterday").is_err());
}

#[test]
fn region_filter_keeps_unplaceable_locations_as_pending() {
    let p = parse("Senior Software Engineer", "");
    let f = Filters { regions: vec!["SE".into()], ..Filters::default() };
    let r = score(&input("Senior Software Engineer", "Hybrid, HQ", "", &p, Some(1)), &prof(), &f).unwrap();
    assert!(r.pending.iter().any(|x| x.starts_with("region unknown")), "{:?}", r.pending);
    assert!(score(&input("Senior Software Engineer", "Berlin", "", &p, Some(1)), &prof(), &f).is_none());
}

/// The operator's n8n-shaped card: TypeScript/JavaScript found in repos but unconfirmed, Node.js and Vue not found.
/// Only the not-found skills are missing; found ones say "needs your yes" and score 0 until confirmed.
#[test]
fn three_requirement_states() {
    let p = Profile {
        facts: vec![fact("TypeScript", "proven", "check"), fact("JavaScript", "proven", "check")],
        months: 0,
    };
    let d = "Requirements:\n- Fullstack JavaScript/TypeScript experience\n- Hands-on with TypeScript, Node.js, and either Vue or React";
    let m = match_posting(&parse("Senior Product Engineer", d), &p);
    let st = |i: usize| m.items[i].covers.iter().map(|c| (c.skill.as_str(), c.state)).collect::<Vec<_>>();
    assert_eq!(st(0), [("TypeScript", "unconfirmed"), ("JavaScript", "unconfirmed")]);
    assert_eq!(m.items[0].status, "needs_yes");
    assert_eq!(
        st(1),
        [("TypeScript", "unconfirmed"), ("React", "not_found"), ("Node.js", "not_found"), ("Vue", "not_found")]
    );
    assert_eq!(m.items[1].status, "missing");
    assert_eq!(m.skill_match, 0.0, "found-unconfirmed scores 0");
    assert_eq!(m.missing, ["React", "Vue", "Node.js"], "only not-found is missing");
    assert_eq!(
        kanithanj_app::matching::slots(
            "TypeScript, Node.js, and either Vue or React",
            &["TypeScript", "React", "Node.js", "Vue"]
        ),
        vec![vec![0], vec![1, 3], vec![2]]
    );
    assert_eq!(m.unconfirmed.iter().map(|u| u.skill.as_str()).collect::<Vec<_>>(), ["TypeScript", "JavaScript"]);
    // Your yes on TypeScript makes it score; JavaScript is then implied (0.6) and no longer waits.
    let p2 = Profile {
        facts: vec![fact("TypeScript", "proven", "verified"), fact("JavaScript", "proven", "check")],
        months: 0,
    };
    let m2 = match_posting(&parse("Senior Product Engineer", d), &p2);
    assert_eq!(m2.items[0].covers[0].state, "confirmed");
    assert_eq!(m2.items[0].covers[1].state, "confirmed");
    assert!(m2.skill_match > 0.0);
    // Implied-only and unconfirmed: TypeScript found unconfirmed means JavaScript is found too (needs your yes).
    let p3 = Profile { facts: vec![fact("TypeScript", "proven", "check")], months: 0 };
    let m3 = match_posting(&parse("x", "Requirements:\n- JavaScript"), &p3);
    assert_eq!(
        (m3.items[0].covers[0].state, m3.items[0].covers[0].unverified.as_deref()),
        ("unconfirmed", Some("c:TypeScript"))
    );
    // Rejected claims are not found.
    let p4 = Profile { facts: vec![fact("TypeScript", "proven", "rejected")], months: 0 };
    let m4 = match_posting(&parse("x", "Requirements:\n- TypeScript"), &p4);
    assert_eq!(m4.items[0].covers[0].state, "not_found");
    assert_eq!(m4.missing, ["TypeScript"]);
    // An alternative waiting on a yes is not missing.
    let m5 = match_posting(&parse("x", "Requirements:\n- Go or TypeScript"), &p3);
    assert_eq!((m5.items[0].status, m5.missing.len()), ("needs_yes", 0));
    let alt: Vec<(&str, bool)> = m5.items[0].covers.iter().map(|c| (c.skill.as_str(), c.alternative)).collect();
    assert_eq!(alt, [("TypeScript", false), ("Go", true)], "Go is an alternative to the found TypeScript");
    assert!(m.items[1].covers.iter().all(|c| !c.alternative), "Vue or React: neither found, both missing");
}

/// The reasons are what a person reads under "How this score adds up": plain words, no codes, and they sum to the score.
#[test]
fn reasons_are_plain_words_and_add_up_to_the_score() {
    let p = parse("Senior Product Engineer", "<p>Used by 40,000 customers. We care about craft.</p>");
    let r = score(
        &input("Senior Product Engineer", "Stockholm", "Used by 40,000 customers. We care about craft.", &p, Some(3)),
        &prof(),
        &Filters::default(),
    )
    .unwrap();
    assert_eq!(
        r.reasons,
        [
            "+25 the title is full-stack, product or frontend",
            "+4 the job text asks for quality and craft",
            "+2 a product with real users",
            "+12 senior level",
            "+15 posted in the last week (3 days ago)",
            "+10 based in Sweden",
            "+6 you may work there (EU/EEA)",
            "+0 0% of what the job asks is in your confirmed facts",
        ]
    );
    let sum: i64 = r.reasons.iter().map(|x| x.split(' ').next().unwrap().parse::<i64>().unwrap()).sum();
    assert_eq!(sum, r.score, "one score, and the reasons are the whole of it");
    for x in &r.reasons {
        assert!(!x.contains("geo mix") && !x.contains("SE40") && !x.contains('/') || x.contains("EU/EEA"), "{x}");
    }
}
