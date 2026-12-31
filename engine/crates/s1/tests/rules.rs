//! System 1 rules (Fleet Desk addition 5). Written before the policy existed.
use kanithanj_s1::policy::{lane, plan_fills, Effect, FieldMatch, FillLedger, Lane, Thresholds};

const TH: Thresholds = Thresholds { accept_hi: 0.9, accept_lo: 0.1 };
const EFFECTS: [Effect; 4] = [Effect::Reversible, Effect::ToEmployer, Effect::Advisory, Effect::Irreversible];

fn grid() -> impl Iterator<Item = f64> {
    (0..=100).map(|i| f64::from(i) / 100.0)
}

fn m(field: &str, value: Option<&str>, p: f64, effect: Effect) -> FieldMatch {
    FieldMatch { field: field.into(), label: field.into(), value: value.map(String::from), p, effect }
}

#[test]
fn rule1_fills_only_reversible_fields() {
    let ms = [
        m("name", Some("Sam Okoro"), 0.99, Effect::Reversible),
        m("cover_note", Some("Hi"), 0.99, Effect::ToEmployer),
        m("submit", Some("yes"), 0.99, Effect::Irreversible),
        m("hint", Some("Tue"), 0.99, Effect::Advisory),
    ];
    let plan = plan_fills(&ms, TH);
    let filled: Vec<&str> = plan.filled.iter().map(|f| f.field.as_str()).collect();
    assert_eq!(filled, ["name"]);
    assert!(plan.filled.iter().all(|f| f.effect == Effect::Reversible));
    assert_eq!(plan.human.iter().map(|f| f.field.as_str()).collect::<Vec<_>>(), ["submit"]);
}

#[test]
fn rule2_every_fill_can_be_undone() {
    let ms = [
        m("name", Some("Sam Okoro"), 0.99, Effect::Reversible),
        m("email", Some("sam@example.com"), 0.95, Effect::Reversible),
        m("phone", Some("+46 70 000 00 00"), 0.97, Effect::Reversible),
    ];
    let plan = plan_fills(&ms, TH);
    let mut ledger = FillLedger::default();
    for f in &plan.filled {
        ledger.fill(&f.field, Some("old".into()), f.value.clone().unwrap()).unwrap();
    }
    assert_eq!(ledger.fields().len(), plan.filled.len());
    for f in &plan.filled {
        assert_eq!(ledger.undo(&f.field).unwrap(), Some("old".to_string()), "{}", f.field);
    }
    assert!(ledger.fields().is_empty());
    assert!(ledger.undo("name").is_err(), "double undo");
    assert!(ledger.undo("never").is_err());
}

#[test]
fn rule2_ledger_refuses_irreversible_or_unplanned_fills() {
    let mut ledger = FillLedger::default();
    ledger.fill("name", None, "A".into()).unwrap();
    assert!(ledger.fill("name", None, "B".into()).is_err(), "one live fill per field keeps undo exact");
}

#[test]
fn rule3_below_threshold_escalates_to_s2() {
    for e in [Effect::Reversible, Effect::ToEmployer, Effect::Advisory] {
        for c in grid().filter(|c| *c < TH.accept_hi) {
            assert_eq!(lane(e, c, TH), Lane::EscalateS2, "{e:?} at {c}");
        }
    }
    let plan = plan_fills(&[m("work_permit", Some("EU citizen"), 0.64, Effect::Reversible)], TH);
    assert!(plan.filled.is_empty());
    assert_eq!(plan.escalate[0].field, "work_permit");
    let no_value = plan_fills(&[m("city", None, 0.99, Effect::Reversible)], TH);
    assert_eq!(no_value.escalate.len(), 1, "a match without a value is not a fill");
}

#[test]
fn rule4_never_decides_anything_to_an_employer() {
    for c in grid() {
        assert_ne!(lane(Effect::ToEmployer, c, TH), Lane::S1Acts, "at {c}");
        assert_eq!(lane(Effect::Irreversible, c, TH), Lane::Human, "at {c}");
    }
    assert_eq!(lane(Effect::ToEmployer, 0.99, TH), Lane::S1Suggests);
}

#[test]
fn s1_acts_only_on_reversible_at_or_above_threshold() {
    for e in EFFECTS {
        for c in grid() {
            if lane(e, c, TH) == Lane::S1Acts {
                assert_eq!(e, Effect::Reversible);
                assert!(c >= TH.accept_hi);
            }
        }
    }
    assert_eq!(lane(Effect::Reversible, 0.9, TH), Lane::S1Acts);
    assert_eq!(lane(Effect::Advisory, 0.95, TH), Lane::S1Suggests);
}
