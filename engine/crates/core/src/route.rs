//! Which lane decides each sub-decision (docs/ROUTING.md). Det before s1 before s2.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Det,
    S1,
    S2,
    /// S2 picking up what S1 handed off (`escalated_from: "s1"`).
    S2FromS1,
}

pub use kanithanj_s1::policy::Effect;

#[derive(Debug, Clone, Copy)]
pub struct Sub {
    pub name: &'static str,
    pub step: &'static str,
    pub lane: Lane,
    pub model: Option<&'static str>,
    pub effect: Effect,
    pub accept_hi: f64,
}

const fn sub(name: &'static str, step: &'static str, lane: Lane, model: Option<&'static str>) -> Sub {
    Sub { name, step, lane, model, effect: Effect::Irreversible, accept_hi: 1.0 }
}
const fn s1(name: &'static str, step: &'static str, model: &'static str, effect: Effect, hi: f64) -> Sub {
    Sub { name, step, lane: Lane::S1, model: Some(model), effect, accept_hi: hi }
}

pub const TABLE: &[Sub] = &[
    sub("find.sweep", "find", Lane::Det, Some("det:sweep@1")),
    sub("find.rules", "find", Lane::Det, Some("det:rules@1")),
    s1("pick.fit_rank", "pick", "own:fit-ranker@3", Effect::Reversible, 0.85),
    sub("why.reasons", "why", Lane::S2, Some("si:why@3")),
    s1("pack.cv_variant", "pack", "own:cv-variant@1", Effect::ToEmployer, 0.8),
    sub("pack.answers", "pack", Lane::S2, Some("si:pack@2")),
    sub("apply.ats_map", "apply", Lane::Det, Some("det:ats-map@1")),
    s1("apply.field_match", "apply", "own:field-match@2", Effect::Reversible, 0.9),
    sub("apply.field_escalation", "apply", Lane::S2FromS1, Some("si:field@1")),
    sub("apply.free_text", "apply", Lane::S2, Some("si:answer@2")),
    sub("apply.human_fact", "apply", Lane::Det, None),
    sub("confirm.await", "confirm", Lane::Det, None),
    s1("followup.timing", "followup", "own:reply-timing@1", Effect::Advisory, 0.7),
    sub("followup.draft", "followup", Lane::S2, Some("si:followup@1")),
];

pub fn lookup(name: &str) -> Option<&'static Sub> {
    TABLE.iter().find(|s| s.name == name)
}
