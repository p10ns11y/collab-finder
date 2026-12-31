# Liturgy Guard placement

This map is the home for Liturgy Guard after project init on collab-finder.
Existing Node, Playwright, TLA+, and property checks stay where they are.
The four new directories add layered proofs. They do not replace `packages/core/test`, `apps/web/check`, or `apps/web/tests`.

`apps/desktop` and `src-tauri` stay out of this guard.

## Placement map

| What | Where |
| --- | --- |
| BDD specs | `tests/bdd/` |
| Blind TDD | `tests/tdd/` |
| Model-based tests | `tests/mbt/` |
| Property tests | `tests/pbt/` |
| Guard scripts | `scripts/liturgy-guard.sh` and `scripts/liturgy-guard-*.sh` |
| CI | `.github/workflows/liturgy-guard.yml` |
| Reviewable invariants | `docs/invariants.md` |
| Pre-push | opt-in installer `scripts/liturgy-guard-install-hooks.sh` writes the effective Git hooks directory |

This repo has no committed hook path. Run `bash scripts/liturgy-guard-install-hooks.sh` to install the pre-push hook that runs `pnpm run liturgy:guard`. The installer uses `git rev-parse --git-path hooks`, so it follows `core.hooksPath` when that is set.

## Existing homes kept intact

| What | Where |
| --- | --- |
| Core unit and property tests | `packages/core/test/*.test.ts` |
| Web check tests | `apps/web/check/*.test.ts` |
| Playwright specs | `apps/web/tests/*.spec.ts` |
| Graph check | `pnpm liturgy` via `scripts/liturgy-guard-liturgy.sh` |
| Graph snapshot | `pnpm liturgy:snapshot` |
| TLA+ models | `spec/tla/*.tla` |
| CRAP helper | `dx/crap_report.py` |

No existing test moved. Each current file already sits in a home whose layer is mixed or already named, so a move would hide rather than clarify.

## Runners

Node 24 runs the new proofs with `node --test` and `--experimental-strip-types`.
`scripts/liturgy-register.mjs` resolves `xstate` from `apps/web` and `fast-check` from `packages/core`.
`liturgy:bdd` builds `apps/web` and runs the single direction-screen journey in Playwright Chromium via `apps/web/playwright.bdd.config.ts`.
`liturgy:pbt` runs `tests/pbt` and `packages/core/test/properties.test.ts`.
`liturgy:formal` runs TLC on `WebTraps`, `ApplyLedger`, and `RefreshSwap`.
`liturgy:crap` runs Lizard on `packages/core/src` and `apps/web/src`, then `dx/crap_report.py`.

## Package manager names

`pnpm run liturgy:bdd`, `liturgy:tdd`, `liturgy:mbt`, `liturgy:pbt`,
`liturgy:mutate`, `liturgy:coverage`, `liturgy:crap`, `liturgy:formal`,
`liturgy:rc`, and `liturgy:guard`.

Dispatch order: bdd, tdd, mbt, pbt, mutate, coverage, crap, formal, rc, drift.

## Improvements (input for the separate cleanup inventory)

Delete nothing in this change. These findings are inventory input only.

### Dead code

- `dx/crap_report.py`: `--rust-cov` and the `src-tauri/` path rewrite remain for the desktop Rust report. The web and core guard now feeds TypeScript coverage through the same JSON shape.
- `scripts/ci-complexity.sh`: still scores `src-tauri/src` and `apps/desktop/src/core`. Those trees stay outside this guard.
- `apps/web/package.json` `liturgy` script previously called `scripts/liturgy-guard.sh`, which was only the graph check.

### Missing invariants

- `apps/web/src/direction-machine.ts`: no TLA+ model. Direction transitions are covered by MBT against `docs/invariants.md`.
- `spec/tla/WebTraps.tla`: `NeverStuck` and `EventuallyUsable` are temporal properties and are not in the TLC invariant list in `WebTraps.cfg`.
- `packages/core/src/ledger.ts`: `applyRun` crash recovery is covered in `packages/core/test/ledger.test.ts` and is not yet a named INV in this init set.

### Error-handling seams

- `packages/core/src/pool.ts`: `parsePool` returns `SchemaInvalid` for a non-object; callers must keep that Result path.
- `packages/core/src/match.ts`: empty, short, PII, and out-of-scope descriptions return typed errors.
- `packages/core/src/refresh.ts`: `refreshOnce` maps `PartialRefresh` and `EvalRegressed` to `{ swapped: false }` and rethrows unknown errors.
- `apps/web/src/sw-update.ts` and `apps/web/sw.template.js`: left as they are; existing `apps/web/check/sw-update.test.ts` and `apps/web/check/sw.test.ts` still run in the web check tree.

### Flaky tests

- `packages/core/test/properties.test.ts`: 400-run fast-check suite with a fixed seed. Watch wall time on small runners.
- `packages/core/test/refresh.test.ts`: 400-run async property. Same seed discipline.
- `apps/web/tests/direction-kd.spec.ts`: viewport and screenshot loops are long; the guard BDD layer runs only the single direction journey.
- `apps/web/check/sw.test.ts`: `activate claims and returns without waiting for the handshake or navigation` uses a 200 ms wall-clock bound, and `a late unsaved handshake after the timeout cancels navigation and shows the Refresh notice` failed once under load and passed on the next run.
