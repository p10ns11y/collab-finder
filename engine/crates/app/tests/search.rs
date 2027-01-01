//! Core search index (ported from the lab's live-search tests; synthetic postings only).
use kanithanj_app::search::*;
use serde_json::{json, Value};

fn fx(name: &str) -> String {
    format!("{}/../../contract/fixtures/search/{name}", env!("CARGO_MANIFEST_DIR"))
}
fn read(name: &str) -> Vec<Value> {
    serde_json::from_str(&std::fs::read_to_string(fx(name)).unwrap()).unwrap()
}
fn jobs() -> String {
    std::fs::read_to_string(fx("jobs.jsonl")).unwrap()
}

#[test]
fn classifiers() {
    let r = |l: &str, g: Option<&str>| region_of(l, g);
    assert_eq!(r("Berlin", Some("US")).as_deref(), Some("US"));
    for (l, want) in [
        ("Stockholm, Berlin", "SE"),
        ("Remote (Europe)", "EU"),
        ("Remote - EMEA", "EU"),
        ("New York, NY", "US"),
        ("Remote, USA", "US"),
        ("Göteborg", "SE"),
        ("Malmo", "SE"),
        ("Oslo", "EU"),
        ("Americas", "US"),
    ] {
        assert_eq!(r(l, None).as_deref(), Some(want), "{l}");
    }
    assert_eq!(r("Remote", None), None);
    assert_eq!(r("  ", None), None);
    assert_eq!(r("London", Some("UK")).as_deref(), Some("other"));
    assert_eq!(workplace_of("Remote", &json!("onsite")), "onsite");
    assert_eq!(workplace_of("x", &json!("hybrid")), "hybrid");
    assert_eq!(workplace_of("Stockholm (Hybrid)", &json!("unknown")), "hybrid");
    assert_eq!(workplace_of("Stockholm", &json!(true)), "remote");
    assert_eq!(workplace_of("Remote - EU", &Value::Null), "remote");
    assert_eq!(workplace_of("Stockholm", &json!(false)), "onsite");
    for (t, want) in [
        ("Forward Deployed Engineer", "fde"),
        ("Solutions Engineer", "fde"),
        ("Full-Stack Engineer, Platform", "fullstack"),
        ("Fullstack Dev", "fullstack"),
        ("Senior Frontend Engineer", "frontend"),
        ("Design Engineer", "frontend"),
        ("Platform Engineer", "platform"),
        ("MTS, SDK", "platform"),
        ("Site Reliability Engineer", "platform"),
        ("Backend Engineer", "backend"),
        ("Applied Engineer, Agents", "applied"),
        ("ML Engineer", "applied"),
        ("Product Manager", "other"),
    ] {
        assert_eq!(role_of(t), want, "{t}");
    }
    for (t, want) in [
        ("Staff Engineer", "staff"),
        ("Principal Engineer", "staff"),
        ("Engineering Lead", "lead"),
        ("Head of Platform", "lead"),
        ("Senior Engineer", "senior"),
        ("Sr. Engineer", "senior"),
        ("Junior Dev", "junior"),
        ("Engineering Intern", "junior"),
        ("Software Engineer", "mid"),
    ] {
        assert_eq!(seniority_of(t), want, "{t}");
    }
    assert_eq!(day_of(&json!("2030-01-05T10:00:00Z")).as_deref(), Some("2030-01-05"));
    assert_eq!(day_of(&json!("Jan 5")), None);
    assert_eq!(day_of(&json!(5)), None);
    assert_eq!(age_days(Some("2030-01-01"), "2030-01-11"), Some(10));
    assert_eq!(age_days(None, "2030-01-11"), None);
}

#[test]
fn sources() {
    let r = from_pipeline(&read("postings.json"), &read("traces.json"));
    assert_eq!(r.len(), 2, "row without URL skipped");
    assert_eq!(
        (r[0].fit, r[0].fit_by.as_deref(), r[0].gates, r[0].region.as_deref()),
        (Some(0.8), Some("pipeline"), Some(true), Some("SE"))
    );
    assert_eq!(
        (r[0].workplace.as_str(), r[0].posted.as_deref(), r[0].role.as_str(), r[0].seniority.as_str()),
        ("onsite", Some("2030-01-08"), "fullstack", "senior")
    );
    assert_eq!((r[0].status.as_str(), &r[0].sources), ("unknown", &vec!["pipeline".to_string()]));
    assert_eq!(
        (r[1].status.as_str(), r[1].region.as_deref(), r[1].workplace.as_str(), r[1].gates),
        ("closed", None, "remote", Some(false))
    );
    let z = from_pipeline(&[json!({"posting_id": "z", "url": "https://z.test/1"})], &[]);
    assert_eq!(
        (z[0].fit, z[0].fit_by.clone(), z[0].gates, z[0].firm.as_str(), z[0].location.as_str()),
        (None, None, None, "", "")
    );

    let i = from_index(&jobs());
    assert_eq!(i.iter().map(|x| x.firm.as_str()).collect::<Vec<_>>(), ["a", "d", "e", "f", "g", "h"]);
    assert_eq!(
        (i[0].fit, i[0].workplace.as_str(), i[0].status.as_str(), i[0].past.clone()),
        (Some(0.9), "hybrid", "open", None)
    );
    assert_eq!(i[0].sources, ["index:ats:ashby"]);
    assert_eq!(
        (i[1].fit, i[1].location.as_str(), i[1].region.as_deref(), i[1].seniority.as_str()),
        (Some(0.6), "Berlin, Remote", Some("EU"), "staff")
    );
    assert_eq!(
        (i[2].workplace.as_str(), i[2].posted.clone(), i[2].fit, i[2].role.as_str()),
        ("remote", None, None, "frontend")
    );
    assert_eq!(
        (i[3].sources.clone(), i[3].past.as_deref(), i[3].posted.as_deref()),
        (vec!["index:jobs".into(), "index:hn".to_string()], Some("applied"), Some("2030-01-09"))
    );
    assert_eq!((i[4].past.as_deref(), i[4].seniority.as_str(), i[4].sources.len()), (Some("rejected"), "mid", 1));
    let q = from_index(&json!({"url": "https://q.test/1", "location": 5}).to_string());
    assert_eq!((q[0].location.as_str(), q[0].firm.as_str()), ("", ""));
}

fn one(lines: &[Value]) -> Posting {
    let s: Vec<String> = lines.iter().map(Value::to_string).collect();
    let d = dedupe(from_index(&s.join("\n")));
    assert_eq!(d.len(), 1);
    d.into_iter().next().unwrap()
}

#[test]
fn dedupe_and_marks() {
    let all = || dedupe([from_pipeline(&read("postings.json"), &read("traces.json")), from_index(&jobs())].concat());
    let rows = all();
    assert_eq!(rows.len(), 7);
    assert_eq!((rows[0].fit, rows[0].status.as_str()), (Some(0.8), "open"));
    assert_eq!(rows[0].sources, ["pipeline", "index:ats:ashby"]);
    let x = one(&[
        json!({"url": "https://k.test/1", "title": "A"}),
        json!({"url": "https://k.test/1", "title": "B", "fit_score": 50, "status": "closed", "posted_at": "2030-01-01"}),
    ]);
    assert_eq!(
        (x.title.as_str(), x.fit, x.status.as_str(), x.posted.as_deref()),
        ("B", Some(0.5), "closed", Some("2030-01-01"))
    );
    let y = one(&[
        json!({"url": "https://k.test/1", "title": "A", "posted_at": "2030-01-02"}),
        json!({"url": "https://k.test/1", "title": "B"}),
    ]);
    assert_eq!((y.title.as_str(), y.posted.as_deref(), y.status.as_str()), ("A", Some("2030-01-02"), "unknown"));
    let z = one(&[
        json!({"url": "https://k.test/1", "title": "A"}),
        json!({"url": "https://k.test/1", "title": "B", "posted_at": "2030-01-03"}),
    ]);
    assert_eq!(z.posted.as_deref(), Some("2030-01-03"));
    for (a, b, want) in [("rejected", "applied", "rejected"), ("applied", "rejected", "rejected")] {
        let p = one(&[
            json!({"url": "https://k.test/1", "prior_application": a}),
            json!({"url": "https://k.test/1", "prior_application": b}),
        ]);
        assert_eq!(p.past.as_deref(), Some(want));
    }
    let p3 =
        one(&[json!({"url": "https://k.test/1"}), json!({"url": "https://k.test/1", "prior_application": "applied"})]);
    assert_eq!(p3.past.as_deref(), Some("applied"));

    let c = apply_checks(
        all(),
        &[
            json!({"url": "https://jobs.lever.co/e/3", "status": "closed", "posted_date": "2030-01-04"}),
            json!({"url": "https://boards.greenhouse.io/d/jobs/2", "status": "open", "posted_date": "2029-01-01"}),
        ],
    );
    let f = |firm: &str| c.iter().find(|r| r.firm == firm).unwrap().clone();
    assert_eq!(
        (f("e").status, f("e").posted.as_deref().map(str::to_string)),
        ("closed".into(), Some("2030-01-04".into()))
    );
    assert_eq!((f("d").status, f("d").posted), ("open".into(), Some("2030-01-10".into())));
    assert_eq!(f("f").status, "unknown");

    let m = mark_past(
        all(),
        &[
            json!({"url": "https://jobs.ashbyhq.com/a/1?utm=x", "firm": "a", "title": "x", "kind": "applied"}),
            json!({"url": "https://jobs.ashbyhq.com/a/1", "firm": "a", "title": "x", "kind": "rejected"}),
            json!({"url": "https://jobs.ashbyhq.com/a/1", "firm": "a", "title": "x", "kind": "applied"}),
            json!({"url": null, "firm": "D", "title": "Platform-Engineer", "kind": "applied"}),
        ],
    );
    assert_eq!(
        m.iter().map(|r| r.past.as_deref()).collect::<Vec<_>>(),
        [Some("rejected"), None, Some("applied"), None, Some("applied"), Some("rejected"), None]
    );
    let k = mark_packs(
        all(),
        &[json!({"id": "p1", "url": "https://jobs.ashbyhq.com/a/1#x"}), json!({"id": "p2", "url": null})],
    );
    assert_eq!(
        k.iter().map(|r| r.pack.as_deref()).collect::<Vec<_>>(),
        [Some("p1"), None, None, None, None, None, None]
    );
}

fn base(o: Value) -> Posting {
    let mut b = json!({"url": "u", "key": "k", "firm": "f", "title": "t", "location": "l", "region": "SE", "workplace": "onsite",
        "posted": "2030-01-10", "fit": 0.5, "fitBy": "pipeline", "gates": true, "role": "fullstack", "seniority": "senior",
        "sources": [], "status": "open", "past": null, "pack": null});
    for (k, v) in o.as_object().unwrap() {
        b[k] = v.clone();
    }
    serde_json::from_value(b).unwrap()
}
fn n(r: Value, f: Value) -> usize {
    filter(&[base(r)], &serde_json::from_value(f).unwrap(), "2030-01-11").len()
}

#[test]
fn filter_and_rank() {
    assert_eq!(n(json!({"status": "closed"}), json!({})), 0);
    assert_eq!(n(json!({"past": "applied"}), json!({})), 0);
    assert_eq!(n(json!({"past": "rejected"}), json!({"showPast": true})), 1);
    let r = json!({"firm": "Acme", "title": "Eng", "location": "Paris", "region": "EU", "workplace": "remote", "role": "fde", "seniority": "lead"});
    for (f, want) in [
        (json!({"q": " acme "}), 1),
        (json!({"q": "paris"}), 1),
        (json!({"q": "zeta"}), 0),
        (json!({"q": "  "}), 1),
        (json!({"region": ["EU"]}), 1),
        (json!({"region": ["SE"]}), 0),
        (json!({"region": []}), 1),
        (json!({"workplace": ["remote"]}), 1),
        (json!({"workplace": ["onsite"]}), 0),
        (json!({"role": ["fde"]}), 1),
        (json!({"role": ["backend"]}), 0),
        (json!({"seniority": ["lead"]}), 1),
        (json!({"seniority": ["mid"]}), 0),
    ] {
        assert_eq!(n(r.clone(), f.clone()), want, "{f}");
    }
    assert_eq!(n(json!({"region": null}), json!({"region": ["SE"]})), 0);
    assert_eq!(n(json!({"posted": "2030-01-01"}), json!({"maxAge": 10})), 1);
    assert_eq!(n(json!({"posted": "2029-12-31"}), json!({"maxAge": 10})), 0);
    assert_eq!(n(json!({"posted": null}), json!({"maxAge": 10})), 0);
    assert_eq!(n(json!({"posted": null}), json!({"maxAge": 10, "keepUndated": true})), 1);
    assert_eq!(n(json!({"posted": null}), json!({"maxAge": null})), 1);
    assert_eq!(n(json!({"fit": 0.6}), json!({"minFit": 0.6})), 1);
    assert_eq!(n(json!({"fit": 0.59}), json!({"minFit": 0.6})), 0);
    assert_eq!(n(json!({"fit": null}), json!({"minFit": 0.6})), 0);
    assert_eq!(n(json!({"fit": null}), json!({"minFit": null})), 1);
    let rows = vec![
        base(json!({"key": "1", "fit": null})),
        base(json!({"key": "2", "fit": 0.9})),
        base(json!({"key": "3", "fit": 0.1, "pack": "p"})),
        base(json!({"key": "4", "posted": "2030-01-01"})),
        base(json!({"key": "5", "posted": null})),
        base(json!({"key": "6", "firm": "a"})),
        base(json!({"key": "7", "firm": "a", "title": "s"})),
        base(json!({"key": "9", "firm": "a", "title": "s"})),
        base(json!({"key": "8", "firm": "a", "title": "s"})),
        base(json!({"key": "0", "fit": 0})),
    ];
    assert_eq!(
        rank(rows).iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
        ["3", "2", "7", "8", "9", "6", "4", "5", "0", "1"]
    );
    assert_eq!(
        rank(vec![
            base(json!({"key": "b", "firm": "Beta"})),
            base(json!({"key": "a", "firm": "alpha"})),
            base(json!({"key": "c", "firm": "Älpha"}))
        ])
        .iter()
        .map(|r| r.key.as_str())
        .collect::<Vec<_>>(),
        ["a", "c", "b"],
        "case- and accent-insensitive first"
    );
}

#[test]
fn search_builds_filters_and_caps() {
    let i: Inputs = serde_json::from_value(
        json!({"pipeline_postings": fx("postings.json"), "pipeline_traces": fx("traces.json"), "jobs": fx("jobs.jsonl"),
        "packs": [{"id": "p1", "url": "https://x.test/h", "firm": "h", "role": "Forward Deployed Engineer"}],
        "checks": [{"url": "https://jobs.lever.co/e/3", "status": "closed", "posted_date": "2030-01-04"}],
        "past": [{"url": null, "firm": "D", "title": "Platform-Engineer", "kind": "applied"}]}),
    )
    .unwrap();
    let v = search(&i, &Filters::default(), "2030-01-11", 1);
    assert_eq!((v["total"].as_u64(), v["matched"].as_u64(), v["shown"].as_u64()), (Some(7), Some(2), Some(1)));
    assert_eq!(v["rows"][0]["pack"], "p1", "pack first");
    let none = search(&Inputs::default(), &Filters::default(), "2030-01-11", 5);
    assert_eq!(none["total"], 0, "missing files count as empty");
}

#[test]
fn edges() {
    assert_eq!(region_of("Berlin", Some("SE")).as_deref(), Some("SE"));
    assert_eq!(region_of("Stockholm", Some("EU")).as_deref(), Some("EU"));
    assert_eq!(region_of("Remote first", None).as_deref(), Some("other"));
    assert_eq!(region_of("Fully remote", None).as_deref(), Some("other"));
    assert_eq!(region_of(" Remote ", None), None);
    assert_eq!(region_of("Remote, US", None).as_deref(), Some("US"));
    assert_eq!(region_of("NY", None).as_deref(), Some("US"));
    assert_eq!(workplace_of("Stockholm", &json!("remote")), "remote");
    assert_eq!(role_of("ForwardDeployed Engineer"), "fde");
    assert_eq!(role_of("Solution Engineer"), "fde");
    assert_eq!(seniority_of("Jr Developer"), "junior");
    for d in [json!(["2030-01-01"]), json!("x2030-01-01"), json!("2030-01-1x")] {
        assert_eq!(day_of(&d), None, "{d}");
    }
    let r = from_pipeline(
        &[
            Value::Null,
            json!({"posting_id": "q", "url": "https://q.test/1", "firm": "q", "title": "t", "location": "Remote"}),
        ],
        &[json!({"posting_id": "q", "region": "SE"})],
    );
    assert_eq!((r.len(), r[0].location.as_str(), r[0].region.as_deref()), (1, "Remote", Some("SE")));
    let o = |v: Value| from_index(&v.to_string());
    assert!(o(json!({"url": "x https://a.test/1"})).is_empty());
    assert_eq!(o(json!({"url": "http://a.test/1"})).len(), 1);
    assert_eq!(
        o(json!({"url": "https://a.test/1", "region": "SE", "location": "Berlin"}))[0].region.as_deref(),
        Some("SE")
    );
    assert_eq!(o(json!({"url": "https://a.test/1", "fit_score": 1}))[0].fit, Some(1.0));
    assert_eq!(o(json!({"url": "https://a.test/1", "prior_application": true}))[0].past, None);
    assert_eq!(
        (
            o(json!({"url": "https://a.test/1"}))[0].workplace.as_str(),
            o(json!({"url": "https://a.test/1"}))[0].location.as_str()
        ),
        ("onsite", "")
    );
    let a = dedupe(
        [
            o(json!({"url": "https://k.test/1", "posted_at": "2030-01-01"})),
            from_pipeline(
                &[json!({"posting_id": "k", "url": "https://k.test/1", "published_at": "2030-01-05"})],
                &[json!({"posting_id": "k", "score": 0.5})],
            ),
        ]
        .concat(),
    );
    assert_eq!(a[0].posted.as_deref(), Some("2030-01-05"), "winner keeps its date");
    assert_eq!(
        dedupe(
            [
                o(json!({"url": "https://k.test/1", "status": "closed"})),
                o(json!({"url": "https://k.test/1", "status": "open"}))
            ]
            .concat()
        )[0]
        .status,
        "closed"
    );
    assert_eq!(
        dedupe(
            [o(json!({"url": "https://k.test/1", "status": "open"})), o(json!({"url": "https://k.test/1"}))].concat()
        )[0]
        .status,
        "open"
    );
    let rows = [
        o(json!({"url": "https://k.test/1", "company": "Beta", "title": "Eng"})),
        o(json!({"url": "https://k.test/2", "company": "Acme", "title": "Lead Eng"})),
    ]
    .concat();
    let p = |past: Value| mark_past(rows.clone(), &[past]).iter().map(|r| r.past.clone()).collect::<Vec<_>>();
    assert_eq!(p(json!({"url": null, "firm": "Acme", "title": "Eng", "kind": "applied"})), [None, None]);
    assert_eq!(
        p(json!({"url": null, "firm": "Ac-me", "title": "Lead-Eng", "kind": "applied"})),
        [None, Some("applied".into())]
    );
    assert_eq!(n(json!({"fit": null}), json!({"minFit": 0})), 0, "fit floor 0 still drops unscored");
    assert_eq!(rank(vec![base(json!({"key": "a", "fit": null})), base(json!({"key": "b", "fit": -0.5}))])[0].key, "b");
}
