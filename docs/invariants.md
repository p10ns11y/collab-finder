# Collab-finder invariants

Reviewable invariants and transitions for Liturgy Guard.
Each ID must appear in a passing test name under `tests/mbt/` or `tests/pbt/`.
Sources: `spec/tla/WebTraps.tla`, `spec/tla/ApplyLedger.tla`, `spec/tla/RefreshSwap.tla`, `packages/core/test/properties.test.ts`, and the direction-screen flow in `apps/web`.

## Invariants

| ID | Statement |
| --- | --- |
| INV-001 | ResultsNeedPool: a match or results view requires a parsed pool. |
| INV-002 | PiiNeverMatched: a description that contains personal details is refused. |
| INV-003 | OutOfScopeNeverResults: a description with no engineering vocabulary is OutOfScope. |
| INV-004 | ShownMatchesForm: match reasons never echo the visitor description. |
| INV-005 | LikesOnlyReorder: likes never add, drop, or regroup a row. |
| INV-006 | SubmitOnlyApproved: `nextEntry` refuses `submitting` without an owner approval for that posting. |
| INV-007 | UnansweredStops: `fillResult` stays Unanswered when any answer is blank. |
| INV-008 | NoDuplicateEntries: repeating the current ledger state returns null and writes nothing. |
| INV-009 | NoRetryFromNeedsCheck: `needs-check` may move to `submitted` or `rejected`, never back to `submitting`. |
| INV-010 | SwapOnlyAfterFullPass: a failed source run refuses the live swap. |
| INV-011 | EvalRegressed: `refreshOnce` keeps the live pool when the candidate score is lower. |
| INV-012 | PartialRefresh: a source count drop past `MAX_SOURCE_DROP` refuses the swap. |
| INV-013 | Closed rows never appear in any match group. |
| INV-014 | Match output is byte-identical on rerun for the same profile and pool. |
| INV-015 | A pool row that carries a personal key is rejected whole. |
| INV-016 | `HE_MOVED` is refused until `HE_APPROVES` has recorded the current pack version. |
| INV-017 | `EDIT` from `results` returns the direction machine to `ask`. |
| INV-018 | The direction machine starts in `ask`. |

## State transitions

| ID | From | Event | Guard | To |
| --- | --- | --- | --- | --- |
| TR-001 | ask | DESCRIBE | none | pointing |
| TR-002 | pointing | POINTED | hasDestinations | results |
| TR-003 | pointing | POINTED | no destinations | alternatives |
| TR-004 | results | PICK | knownMove | screening |
| TR-005 | screening | SCREEN_PASS | isListing | destinationOpen.listing |
| TR-006 | destinationOpen.listing | PREPARE | none | researching |
| TR-007 | researching | RESEARCHED | none | packDraft |
| TR-008 | packDraft | DRAFTED | none | packPreview |
| TR-009 | packPreview | HE_REVIEWS | none | awaitingApproval |
| TR-010 | awaitingApproval | HE_APPROVES | none | approved |
| TR-011 | approved | HE_MOVED | canRecordMove | moved |
| TR-012 | results | EDIT | none | ask |
| TR-013 | loading | POOL_LOADED | none | find |
| TR-014 | find | MATCHED | hasResults | matched |
| TR-015 | confirming | CONFIRM | none | postingOpened |
| TR-016 | none | drafted | none | drafted |
| TR-017 | awaiting-submit | submitting | owner approval | submitting |
| TR-018 | submitting | needs-check | none | needs-check |
| TR-019 | live pool | failed source run | none | live pool unchanged |

## Declared direction states

alternatives, approved, ask, awaitingApproval, captured, declined, destinationOpen.collaboration, destinationOpen.listing, destinationOpen.person, destinationOpen.project, destinationOpen.skill, destinationOpen.study, dropped, flagged, moved, needsCheck, nextStage, packDraft, packPreview, pointing, researching, results, screening, waiting, watching

## Declared direction events

BACK, CONFIRMATION_SEEN, DECLINE_SEEN, DESCRIBE, DRAFTED, EDIT, FEEDBACK_RECORDED, HE_APPROVES, HE_CHANGES, HE_CONFIRMS, HE_DROPS, HE_EDITS, HE_KEEPS, HE_MOVED, HE_REVIEWS, HE_SKIPS, NEXT_STAGE_SEEN, NO_CONFIRMATION, NO_REPLY, PICK, POINTED, PREPARE, RESEARCHED, SCREEN_FLAG, SCREEN_HIDE, SCREEN_PASS, SHOW_TYPE

## Declared flow states

loading, failed, find, matched, tailored, pack, confirming, postingOpened

## Declared flow events

POOL_LOADED, POOL_FAILED, RETRY, EDIT, MATCHED, MATCH_FAILED, TAILOR, PACK, REQUEST_CONFIRM, CONFIRM, CANCEL, CONFIRM_FAILED

## Declared ledger states

none, drafted, filled, awaiting-submit, submitting, needs-check, submitted, rejected, interview
