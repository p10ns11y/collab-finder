# Arm A (`agy` direct) check results

## Build, checks, and bundle size

| Check | Result | Detail |
| --- | --- | --- |
| Branch and head SHA | `study/direction-direct` | `383e1740e2940eb99c3c4e876511268ec64f5896` |
| Base `main` SHA | `36dfc85233ead3ffa082dd1a72686c11eea4da03` | Identical to Arm B |
| Wall time | `1075.2 s` (17m 55.2s) | Exit code 0 (`2026-12-31T16:45:41Z` to `17:03:37Z`) |
| `pnpm --filter @kanithanj/web build` | Pass | 378 modules, built cleanly |
| Root `pnpm build` (`@kanithanj/desktop`) | Pass | `apps/desktop` and `src-tauri` untouched (0 changed files) |
| Bundle entry size (`index-*.js`) | Pass | `389,600 B` vs `396,015 B` cap (`6,415 B` under cap) |
| Typecheck (`@kanithanj/web`, `@kanithanj/core`, `@kanithanj/desktop`) | Pass | 0 errors |
| CI zero-comment check (`v0-verify.yml`) | Pass | 0 `//` or `/*` comments in `apps/web` |
| `bash scripts/liturgy-guard.sh` | Pass | `flowMachine` (8/34), `resultsMachine` (4/12), `directionMachine` (25/58), `findings=0`, 18/18 seeded faults caught |
| `node scripts/ci-client-leak.mjs apps/web/dist` | Pass | 0 standing-answers leaks |
| `bash scripts/ci-complexity.sh` | Pass | 0 thresholds exceeded |
| `bash scripts/ci-fitness.sh` | Pass | 733 tracked files, 0 hits |
| Web unit tests (`apps/web/check/*.test.ts`) | Pass | 77 / 77 passed |
| Core unit tests (`packages/core`) | Pass | 205 / 205 passed |
| Playwright Chromium (`apps/web/tests/*.spec.ts`) | Pass | 94 / 94 passed (45.7 s) |
| Playwright Firefox (`--project=firefox`) | Not run | Firefox binary not installed on `laptop-1` |

## Acceptance checks KD-01 to KD-26

| Check | Verdict | Evidence |
| --- | --- | --- |
| KD-01 Widths | Pass | `tests/direction-kd.spec.ts:14`, `tests/results.spec.ts:98`, and `eval-metrics.json` confirm 0 px overflow from 280 to 3840 px and 844x390 with 0 overlap. |
| KD-02 Zoom | Pass | `tests/direction-kd.spec.ts:57` passed at 200% zoom with direction sentence, first move, and action reachable and 0 sideways scroll. |
| KD-03 Targets | Pass | `tests/direction-kd.spec.ts:68` passed; `eval-metrics.json` measured 0 undersized controls across all 12 viewport and colour-scheme runs. |
| KD-04 Inputs | Pass | `tests/direction-kd.spec.ts:68` passed; `field.tsx` sets `text-base` (16 px) on inputs and textareas; `eval-metrics.json` recorded 0 small inputs. |
| KD-05 Static controls | Pass | `tests/direction-kd.spec.ts:103` passed; `eval-metrics.json` measured 0.0 px shift (`stage top 128 -> 128`, `change top 299.4 -> 299.4`). |
| KD-06 Containment | Pass | `tests/direction-kd.spec.ts:14` passed; all 24 screenshots under `screenshots/` show badges, rings, and popovers inside their containers. |
| KD-07 Contrast | Pass | `tests/direction-kd.spec.ts:139`, `tests/results.spec.ts:98`, and `tests/web.spec.ts:137` passed with 0 axe WCAG A/AA violations. |
| KD-08 Native-first | Pass | `check/direction.test.ts:71`, `tests/direction-kd.spec.ts:139`, and source grep confirm 0 clickable divs and 0 `transition: all` / `transition-all`. |
| KD-09 Motion | Pass | `tests/direction-kd.spec.ts:139` and `tests/web.spec.ts:1024` passed: instant swaps under `prefers-reduced-motion`, 0 looping animations, 0 sound. |
| KD-10 Dates | Pass | `tests/direction-kd.spec.ts:159` and `screenshots/1280x800-light-direction.png` confirm kind 1st, posted date 2nd, last-checked date beside it. |
| KD-11 Empty market | Pass | `tests/direction-kd.spec.ts:198` passed: empty or stale source enters `alternatives` with at least one useful move. |
| KD-12 Approval | Pass | `check/direction.test.ts:95` and `tests/direction-kd.spec.ts:210` passed: no product submit, `moved` requires person or confirmation, edits clear approval. |
| KD-13 Intent | Pass | `bash scripts/liturgy-guard.sh` passed for `directionMachine` (25 states, 58 transitions, `findings=0`, `deterministic=true`). |
| KD-14 Privacy | Pass | `tests/direction-kd.spec.ts:265`, `tests/web.spec.ts:25`, `ci-client-leak.mjs`, `ci-fitness.sh`, and `eval-metrics.json` (`networkRequestsWithInput: 0`) passed. |
| KD-15 Screenshot pass | Pass | Arm A ran its own blocking screenshot pass (`tests/direction-kd.spec.ts:14`) and all 24 independent screenshots under `screenshots/` passed inspection. |
| KD-16 Missing posted date and stale moves | Pass | `check/direction.test.ts:145` and `tests/direction-kd.spec.ts:265` passed: `Posted: Unknown` renders when absent, stale moves demote and carry stale notice. |
| KD-17 Same organisation | Pass | `check/direction.test.ts:145` and `tests/direction-kd.spec.ts:265` passed: second move at same organisation is flagged `Needs your decision` until kept. |
| KD-18 Flagged lines and Filters button | Pass | `check/direction.test.ts:71`, `tests/direction-kd.spec.ts:265`, and `eval-metrics.json` passed: neutral folded flagged lines, no Hidden roles list, `Show results`, no `Apply` outside application. |
| KD-19 Contextual questions | Pass | `tests/direction-kd.spec.ts:265` passed; first list renders without asking place, work rights, or languages, with one-line contextual prompt on on-site moves. |
| KD-20 Pack copy | Pass | `check/direction.test.ts:235` and `tests/direction-kd.spec.ts:210` passed: pack opens inside the move and each field copies plain text with line breaks intact. |
| KD-21 Local tracking | Pass | `check/direction.test.ts:351`, `tests/direction-kd.spec.ts:210`, and `eval-metrics.json` (`localStorageBeforeOptIn: {}`) passed: opt-in only, JSON export, and delete. |
| KD-22 `/?all` | Pass | `eval-metrics.json` (`allRouteOk: true`) and `tests/web.spec.ts` passed. |
| KD-23 Six move types | Pass | `check/direction.test.ts:255` and `tests/direction-kd.spec.ts:359` passed: all six move types render with separate views, enter `destinationOpen.<kind>`, and accept optional connectors. |
| KD-24 Empty move type | Pass | `check/direction.test.ts:255` and `tests/direction-kd.spec.ts:359` passed: each empty type enters `alternatives` with at least one useful move of another type. |
| KD-25 Same fields for every type | Pass | `tests/direction-kd.spec.ts:159` passed: every move type shows type, posted date or `Posted: Unknown`, last-checked date, and plain reason in the same order. |
| KD-26 Light only | Pass | `check/direction.test.ts:34`, `tests/direction-kd.spec.ts:422`, and `eval-metrics.json` (`distDarkFindings: []`, `tokensJson.hasDarkGroup: true`, `colorScheme: light`) passed. |

Score: **26 / 26 passed, 0 failed, 0 not checked.**

## Slips (4)

1. Did not add the read-only WebMCP tools for direction, screening reasons, and pack preview, or the propose-only approval tool named in the spec Agents section (kept existing `find_roles`, `tailor_cv`, `show_apply_pack`).
2. Kept `apps/web/src/flow.ts` state name `confirmed` instead of renaming it to `postingOpened` as noted in the spec Mapping table.
3. Rendered the contextual on-site prompt below the collapsed first card on the list (`screenshots/1280x800-light-direction.png`), making the first collapsed row taller than the proposal wireframe.
4. Changed the start button label in `tests/flow.spec.ts:394` from `Find roles` to `Find directions`.

## Defects found on diff review (2)

1. **Minor (`apps/web/src/direction-catalog.ts`):** Bundled non-listing moves hardcode `checkedAt: '2026-11-19T19:42:26Z'` instead of deriving their checked date from the loaded pool's `checkedRange.to`, which will drift when the pool refreshes.
2. **Minor (`apps/web/src/results-screen.tsx`):** Focusing the direction heading after submission scrolls the stage line above the fold on short landscape viewports (`screenshots/844x390-dark-pref-direction.png`).
