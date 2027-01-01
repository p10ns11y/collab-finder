//! docs/ROUTING.md must list exactly the rows of route::TABLE, in order.
use kanithanj_core::route::{Effect, Lane, TABLE};

fn lane(l: Lane) -> &'static str {
    match l {
        Lane::Det => "Det",
        Lane::S1 => "S1",
        Lane::S2 => "S2",
        Lane::S2FromS1 => "S2FromS1",
    }
}

fn effect(e: Effect) -> &'static str {
    match e {
        Effect::Reversible => "Reversible",
        Effect::ToEmployer => "ToEmployer",
        Effect::Advisory => "Advisory",
        Effect::Irreversible => "Irreversible",
    }
}

fn doc_rows() -> Vec<Vec<String>> {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/ROUTING.md")).unwrap();
    let start = doc.find("<!-- routing-table:start -->").expect("start marker");
    let end = doc.find("<!-- routing-table:end -->").expect("end marker");
    doc[start..end]
        .lines()
        .filter(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| l.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect())
        .collect()
}

#[test]
fn routing_doc_matches_table() {
    let want: Vec<Vec<String>> = TABLE
        .iter()
        .map(|s| {
            vec![
                s.name.into(),
                s.step.into(),
                lane(s.lane).into(),
                s.model.unwrap_or("-").into(),
                effect(s.effect).into(),
                format!("{:?}", s.accept_hi),
            ]
        })
        .collect();
    assert_eq!(doc_rows(), want);
}

#[test]
fn only_s1_rows_can_auto_accept() {
    for s in TABLE {
        if s.lane != Lane::S1 {
            assert_eq!(s.effect, Effect::Irreversible, "{}", s.name);
            assert_eq!(s.accept_hi, 1.0, "{}", s.name);
        }
    }
}
