# Routing: which system decides each sub-decision (KSP-56)

Rule of thumb, in order: if a rule can decide it, **det**. If it is a repeated, narrow judgment with a typed answer (classify, route, score, extract, verify), **s1**, once its provider passes the task's eval gate (S2 does it until then). If it needs reading between lines, writing, or is rare, novel or high-stakes, **s2**. If it is his fact, his voice going out, or his click, **human**.

## As built (`crates/core/src/route.rs`, `TABLE`)

This table is checked against the code by `crates/core/tests/routing_doc.rs`: a row added to or changed in `TABLE` without this file fails `cargo test`.

<!-- routing-table:start -->
| name | step | lane | model | effect | accept_hi |
|---|---|---|---|---|---|
| find.sweep | find | Det | det:sweep@1 | Irreversible | 1.0 |
| find.rules | find | Det | det:rules@1 | Irreversible | 1.0 |
| pick.fit_rank | pick | S1 | own:fit-ranker@3 | Reversible | 0.85 |
| why.reasons | why | S2 | si:why@3 | Irreversible | 1.0 |
| pack.cv_variant | pack | S1 | own:cv-variant@1 | ToEmployer | 0.8 |
| pack.answers | pack | S2 | si:pack@2 | Irreversible | 1.0 |
| apply.ats_map | apply | Det | det:ats-map@1 | Irreversible | 1.0 |
| apply.field_match | apply | S1 | own:field-match@2 | Reversible | 0.9 |
| apply.field_escalation | apply | S2FromS1 | si:field@1 | Irreversible | 1.0 |
| apply.free_text | apply | S2 | si:answer@2 | Irreversible | 1.0 |
| apply.human_fact | apply | Det | - | Irreversible | 1.0 |
| confirm.await | confirm | Det | - | Irreversible | 1.0 |
| followup.timing | followup | S1 | own:reply-timing@1 | Advisory | 0.7 |
| followup.draft | followup | S2 | si:followup@1 | Irreversible | 1.0 |
<!-- routing-table:end -->

Non-S1 rows carry `effect: Irreversible, accept_hi: 1.0` as a safe default: nothing outside an S1 row can be auto-accepted by confidence.

## What each S1 lane may do (`crates/s1/src/policy.rs`)

| effect | confidence >= accept_hi | below accept_hi |
|---|---|---|
| Reversible (form fills, ranking order) | S1 acts, and every fill is undoable once (`FillLedger`) | escalate to S2 (`escalated_from: "s1"`) |
| ToEmployer (CV choice, notes, answers) | S1 suggests only | escalate to S2 |
| Advisory (timing hints) | S1 suggests only | escalate to S2 |
| Irreversible (submit, send) | human, always | human, always |

If S2 is also unsure it returns a typed `unsure` verdict and the run pauses with `needs_user`. Pressing submit and sending anything under his name are human, always, and never appear as a lane.

## Planned, not yet in `TABLE`

From plan section 3.1. Each lands as its own chunk with a failing test first, then a row above.

| step | sub-decision | system |
|---|---|---|
| find | parse posting from unknown HTML | s2, cached by page hash, then det |
| find | near-duplicate (same role reposted or on two boards) | s1, grey zone to s2 |
| find | eligibility from free-text location | s1, unknown to s2 |
| find | role family and seniority | s1 |
| pick | shortlist judgment on the top 5 | s2, cached by (posting hash, CV version, prompt version) |
| why | P(interview) range | det over a calibrated s1 score plus his beta-binomial base rate |
| pack | grounding check of every claim | det, then s1 verify, then s2 rewrites only a failing line |
| every S2 output | guardrail (schema, tone, no invented facts, no injection from the posting) | s1, low score retries S2 once, then `needs_user` |
| confirm | receipt, reply or rejection mail classification (opt-in) | s1, s2 on unsure |
| every step | steering note turned into a typed rule | s2 once, then det |

## Not yet built (parked)

- `accept_lo` is in `Thresholds` but only `accept_hi` is used by `lane()`; the two-sided band arrives with the first calibrated S1 model.
- Calibration checks (Brier score, reliability chart) on his own labels before any threshold is loosened. Starting target: at least 95% agreement with S2 and with him in the accepted band; the escalation rate is reported, not targeted.
- Out-of-distribution score and "new source or firm" escalation.
- Shadow audit: 5 to 10% of accepted S1 decisions also go to S2 in the background; disagreements become review items and labels.
- Live S1 providers (Jev, Clef, Clairic). Registered today: `local:fallback@1` and `mock:clef@0`; `jev` answers `pending-key`.
