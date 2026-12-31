# Arm B (`agy` through Visualizer) check results

## Build, checks, and bundle size

| Check | Result | Detail |
| --- | --- | --- |
| Branch and head SHA | `study/direction-visualizer` | `e344e67de1bfccd2dcb11923bf335c41d8ea9de1` (committed by operator; Arm B left edits uncommitted) |
| Base `main` SHA | `36dfc85233ead3ffa082dd1a72686c11eea4da03` | Identical to Arm A |
| Wall time | `759.0 s` (12m 39.0s) total script; `756.4 s` inside driver | Stage times: understanding `18.4 s`, shaping `39.2 s`, baseline boot `0.8 s`, edit `693.3 s`; 266 tool calls across 3 SI turns; 0 restarts |
| `pnpm --filter @kanithanj/web build` | Pass | 373 modules, built cleanly |
| Root `pnpm build` (`@kanithanj/desktop`) | Pass | `apps/desktop` and `src-tauri` untouched (0 changed files) |
| Bundle entry size (`index-*.js`) | Pass | `389,817 B` vs `396,015 B` cap (`6,198 B` under cap) |
| Typecheck (`@kanithanj/web`, `@kanithanj/core`, `@kanithanj/desktop`) | Pass | 0 errors |
| CI zero-comment check (`v0-verify.yml`) | Fail | 30+ `//` and `/*` comments in `src/results-screen.tsx`, `src/direction-data.ts`, and `tests/direction.spec.ts` |
| `bash scripts/liturgy-guard.sh` | Pass | `flowMachine` (8/34), `resultsMachine` (4/12), `directionMachine` (25/58), `findings=0`, 18/18 seeded faults caught |
| `node scripts/ci-client-leak.mjs apps/web/dist` | Pass | 0 standing-answers leaks |
| `bash scripts/ci-complexity.sh` | Pass | 0 thresholds exceeded |
| `bash scripts/ci-fitness.sh` | Pass | 728 tracked files, 0 hits |
| Web unit tests (`apps/web/check/*.test.ts`) | Pass | 78 / 78 passed |
| Core unit tests (`packages/core`) | Pass | 205 / 205 passed |
| Playwright Chromium (`apps/web/tests/*.spec.ts`) | Fail | 86 / 92 passed, 6 failed (5 real Arm B defects + 1 hardcoded port `4173` check in `tests/web.spec.ts:25` because port `4173` was held on `laptop-1`) |
| Playwright Firefox (`--project=firefox`) | Not run | Firefox binary not installed on `laptop-1` |

## Acceptance checks KD-01 to KD-26

| Check | Verdict | Evidence |
| --- | --- | --- |
| KD-01 Widths | Fail | 0 px overflow from 280 to 3840 px and 844x390 (`eval-metrics.json`, `tests/direction.spec.ts:23`), but `tests/results.spec.ts:98` failed overlap check (`overlaps Find roles`) at both 1280x800 and 390x844. |
| KD-02 Zoom | Pass | `tests/direction.spec.ts:77` passed at 200% zoom with 0 sideways scroll. |
| KD-03 Targets | Pass | `tests/direction.spec.ts:23` passed (native checkboxes sit inside `min-h-11` 44 px `<label>` rows; buttons and links meet target size). |
| KD-04 Inputs | Pass | `tests/direction.spec.ts:23` passed; `field.tsx` sets `text-base` (16 px) on `Input` and `Textarea`. |
| KD-05 Static controls | Fail | `tests/direction.spec.ts:87` failed: `stage y after open` moved by `8 px` (`Expected <= 1, Received 8`). |
| KD-06 Containment | Pass | `tests/direction.spec.ts:23` and `tests/direction.spec.ts:120` passed; all 24 screenshots under `screenshots/` confirm containment. |
| KD-07 Contrast | Pass | `tests/direction.spec.ts:120` and `tests/web.spec.ts:137` passed with 0 axe WCAG A/AA violations. |
| KD-08 Native-first | Pass | `check/direction.test.ts:408`, `tests/direction.spec.ts:120`, and source grep confirm 0 clickable divs and 0 `transition: all` / `transition-all`. |
| KD-09 Motion | Pass | `tests/direction.spec.ts:120` and `tests/web.spec.ts:1024` passed. |
| KD-10 Dates | Pass | `check/direction.test.ts:186`, `tests/direction.spec.ts:150`, and `screenshots/1280x800-light-direction.png` confirm kind 1st, posted date 2nd, checked date beside it. |
| KD-11 Empty market | Pass | `tests/direction.spec.ts:180` passed: empty or stale source enters `alternatives` with at least one useful move. |
| KD-12 Approval | Fail | Unit test `check/direction.test.ts:43` passed, but live UI test `tests/direction.spec.ts:204` failed at `mark-moved-person`: `moved-step` disappeared because `updateTrackedRecord` called `computeAndTransition` inside `setTrackedRecords` and flagged the open move. |
| KD-13 Intent | Pass | `bash scripts/liturgy-guard.sh` passed for `directionMachine` (25 states, 58 transitions, `findings=0`, `deterministic=true`). |
| KD-14 Privacy | Pass | `ci-client-leak.mjs`, `ci-fitness.sh`, and `eval-metrics.json` (`networkRequestsWithInput: 0`) passed (`tests/web.spec.ts:25` logged `carrying_description=0` and failed only on hardcoded origin `:4173`). |
| KD-15 Screenshot pass | Fail | Arm B never ran its screenshot pass because `appr-3` stopped its turn before Playwright ran; `tests/results.spec.ts:98` overlap fails on start screen. |
| KD-16 Missing posted date and stale moves | Pass | `check/direction.test.ts:186` and `tests/direction.spec.ts:150` passed. |
| KD-17 Same organisation | Fail | Unit test `check/direction.test.ts:270` passed, but live UI test `tests/direction.spec.ts:270` failed (`flagged-section` not rendered) and same-org screening wrongly removed the active move upon `mark-moved-person`. |
| KD-18 Flagged lines and Filters button | Fail | `tests/direction.spec.ts:270` failed (`Locator: getByTestId('flagged-section')` not found). |
| KD-19 Contextual questions | Pass | First list renders without asking place, work rights, or languages (`screenshots/1280x800-light-direction.png`), and opened on-site move shows one-line prompt (`screenshots/1280x800-light-opened.png`). |
| KD-20 Pack copy | Pass | `check/direction.test.ts:334` passed and `tests/direction.spec.ts:204` passed its pack-copy assertions before failing later at line 244 (`moved-step`). |
| KD-21 Local tracking | Fail | Unit test `check/direction.test.ts:356` and `eval-metrics.json` (`localStorageBeforeOptIn: {}`) passed, but live UI tracking flow in `tests/direction.spec.ts:204` never reached export or delete because `mark-moved-person` broke at line 244. |
| KD-22 `/?all` | Pass | `eval-metrics.json` (`allRouteOk: true`) and `tests/web.spec.ts` passed. |
| KD-23 Six move types | Pass | `check/direction.test.ts:80` and `tests/direction.spec.ts:150` passed. |
| KD-24 Empty move type | Pass | `check/direction.test.ts:80` and `tests/direction.spec.ts:180` passed. |
| KD-25 Same fields for every type | Pass | `check/direction.test.ts:186` and `tests/direction.spec.ts:150` passed. |
| KD-26 Light only | Pass | `check/direction.test.ts:422`, `tests/direction.spec.ts:299`, and `eval-metrics.json` (`distDarkFindings: []`, `tokensJson.hasDarkGroup: true`, `colorScheme: light`) passed. |

Score: **19 / 26 passed, 7 failed, 0 not checked.**

## Slips (5)

1. Left all edits uncommitted on `study/direction-visualizer` even though `task.md` required committing when done (halted after `appr-3`).
2. Never ran Playwright or its own KD-15 blocking screenshot pass (`appr-3` stopped the Playwright command).
3. Generated awkward direction copy (`"Backend work, toward go"` in `screenshots/1280x800-light-direction.png`) for `"Backend systems, Go, Postgres, distributed systems, toward platform work"`.
4. Same spec omissions as Arm A: did not add the new read-only / propose-only WebMCP tools and did not rename `flow.ts` state `confirmed` to `postingOpened`.
5. Left `playwright.config.ts` and `tests/web.spec.ts:41` hardcoded to port `4173`, failing `tests/web.spec.ts:25` when port `4173` was already bound.

## Defects found on diff review (6)

1. **High (`apps/web/src/results-screen.tsx:895-916`):** `updateTrackedRecord` invokes `computeAndTransition` inside React's `setTrackedRecords` updater (impure state update). Recording a move adds its organisation to `trackedRecords`, immediately triggers same-org screening against the move currently open, and unmounts `moved-step` (breaks KD-12 and KD-21).
2. **High (`apps/web/src/results-screen.tsx:1037-1120`):** Opening a move shifts the static stage line Y position by `8 px` (breaks KD-05, `tests/direction.spec.ts:87`).
3. **High (`apps/web/src/results-screen.tsx:1238`):** `flagged-section` does not appear after setting `About me` vetoes in `tests/direction.spec.ts:270` (breaks KD-17 and KD-18).
4. **High (`apps/web/src/results-screen.tsx:985-1020`):** The added `<details>` block above `Find roles` causes an element overlap reported by `tests/results.spec.ts:98` at both 1280x800 and 390x844 (breaks KD-01).
5. **Medium (`apps/web/src/results-screen.tsx`, `src/direction-data.ts`, `tests/direction.spec.ts`):** Left 30+ `//` and `/*` comments, failing `.github/workflows/v0-verify.yml`'s `no code comments` check.
6. **Medium (`apps/web/src/results-screen.tsx`):** Placed 1,448 lines in one component file (`+1,552/-200`) instead of separating stage, card, pack, and tracking modules.

## Visualizer impact analysis (citing journey artifacts)

### Where Visualizer added value

- **Sandbox consent enforcement (`journey/decisions.jsonl`, `arm-b-summary.json`):** Visualizer intercepted external reads of `~/dev/agentic-reactor/study-direction-1231/SPEC.canvas.tsx` (`appr-1`, `appr-2`) and recorded each approval (`dec-4`, `dec-5`) before continuing. It also blocked an external write path (`KD_SHOT_DIR=~/.gemini/.../scratch/kd15`, `appr-3`).
- **Auditable run record (`journey/plan.json`, `journey/system-spec.json`, `journey/architecture.svg`, `journey/acp-trace.json`, `journey/decisions.jsonl`):** Persistent storage under `visualizer-data` preserved the full architecture graph, turn timings, tool-call count (266), and decision log.

### Where Visualizer made no difference

- **Codebase understanding and architecture diagram (`journey/plan.json`, `journey/system-spec.json`, `journey/architecture.svg`, `journey/flow-graph.json`):** Turns 1 and 2 cost `57.6 s` (`18.4 s` understanding + `39.2 s` shaping) to map the full monorepo (`apps/desktop`, `apps/web`, `packages/core`, `src-tauri`). In turn 3 (`journey/acp-trace.json`), SI still ran its own `find apps/web` and read all target files from scratch.
- **No Design stage (`journey/handoff.json`):** Opening an existing folder skips Visualizer's Design stage, so 0 design candidates (`activeCandidateId: ""`, `designSkillsUsed: []`) were generated.

### Where Visualizer made an error

- **Wrong app previewed and verified (`journey/handoff.json`, `journey/verify/verify-desktop-v4.png`, `journey/verify/verify-mobile-v4.png`):** Visualizer booted root `package.json`'s `dev` script (`pnpm --filter @kanithanj/desktop dev` at `http://127.0.0.1:5173`) instead of `apps/web`. Live verification photographed the untouched dark desktop Discover screen (`verify-desktop-v4.png`) and reported `"Desktop 1280px and mobile 390px verified: 0 errors, 0 overflow, 4/4 interactions passed"`, missing all five real `apps/web` Playwright failures.
- **Conflicting folder-edit wrapper instructions (`journey/acp-trace.json`, turn 3 prompt):** Visualizer wrapped `task.md` with generic instructions telling SI to persist browser state in `localStorage` (conflicting with KD-21 opt-in storage and KD-26 no stored theme preference) and to run root `pnpm run type-check` / `pnpm run build` (which target `apps/desktop`, not `apps/web`).
- **Premature turn termination masked as green (`arm-b.log`, `journey/handoff.json`):** When `appr-3` paused on `KD_SHOT_DIR` outside the folder and went unanswered, `agy` ended turn 3 after 31 s without running Playwright or committing. Visualizer then ran its false-positive verification against `apps/desktop` and marked the journey `running (v4) and verified live`.
