//! System 1 policy: what S1 may do with a calibrated confidence. Pure, no I/O.
//! Rules: fill only reversible fields; every fill is undoable; below `accept_hi` escalate to S2;
//! never act on anything that reaches an employer; irreversible is always human.

/// What an S1 output touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Undoable before he submits (form fills, ranking order).
    Reversible,
    /// Content that reaches an employer (CV choice, notes, answers).
    ToEmployer,
    /// Advice only (timing hints).
    Advisory,
    /// Cannot be undone (submit, send).
    Irreversible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    S1Acts,
    S1Suggests,
    EscalateS2,
    Human,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub accept_hi: f64,
    pub accept_lo: f64,
}

impl Thresholds {
    pub const fn hi(accept_hi: f64) -> Self {
        Thresholds { accept_hi, accept_lo: 0.0 }
    }
}

pub fn lane(effect: Effect, confidence: f64, th: Thresholds) -> Lane {
    match effect {
        Effect::Irreversible => Lane::Human,
        _ if confidence < th.accept_hi => Lane::EscalateS2,
        Effect::Reversible => Lane::S1Acts,
        Effect::ToEmployer | Effect::Advisory => Lane::S1Suggests,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldMatch {
    pub field: String,
    pub label: String,
    pub value: Option<String>,
    pub p: f64,
    pub effect: Effect,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FillPlan {
    pub filled: Vec<FieldMatch>,
    pub escalate: Vec<FieldMatch>,
    pub human: Vec<FieldMatch>,
}

/// Split field matches into S1 fills, S2 escalations and human-only fields.
pub fn plan_fills(matches: &[FieldMatch], th: Thresholds) -> FillPlan {
    let mut plan = FillPlan::default();
    for m in matches {
        let bucket = match (lane(m.effect, m.p, th), &m.value) {
            (Lane::S1Acts, Some(_)) => &mut plan.filled,
            (Lane::Human, _) => &mut plan.human,
            _ => &mut plan.escalate,
        };
        bucket.push(m.clone());
    }
    plan
}

/// Live S1 fills with the value each replaced, so every fill can be undone exactly once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FillLedger {
    live: Vec<(String, Option<String>, String)>,
}

impl FillLedger {
    pub fn fill(&mut self, field: &str, prev: Option<String>, value: String) -> Result<(), String> {
        if self.live.iter().any(|(f, _, _)| f == field) {
            return Err(format!("{field} already holds an S1 fill; undo it first"));
        }
        self.live.push((field.into(), prev, value));
        Ok(())
    }

    /// Remove the fill and return the value to restore.
    pub fn undo(&mut self, field: &str) -> Result<Option<String>, String> {
        let i =
            self.live.iter().position(|(f, _, _)| f == field).ok_or_else(|| format!("{field} was not filled by S1"))?;
        Ok(self.live.remove(i).1)
    }

    pub fn fields(&self) -> Vec<String> {
        self.live.iter().map(|(f, _, _)| f.clone()).collect()
    }
}
