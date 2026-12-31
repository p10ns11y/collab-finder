# Direct vs Visualizer study: kanithanj.ai direction screen (31 Dec 2026)

## Why this exists

This study compares `agy` running directly against `agy` running through Visualizer on the same repository, the same `main` commit, the same model, and the exact same prompt bytes. Earlier runs mixed different models and deleted Visualizer's data folder. This record keeps every artifact, screenshot, and check result so the two arms can be judged side by side.

## Setup

| Field | Value |
| --- | --- |
| Date | 2026-12-31 |
| Machine | `laptop-1` |
| Model (both arms) | `gemini-4-neon-high` |
| Harness (both arms) | `agy` `1.6.7` (Arm A CLI direct; Arm B `agy acp` via Visualizer) |
| Base repository and `main` SHA | `p10ns11y/collab-finder` at `36dfc85233ead3ffa082dd1a72686c11eea4da03` |
| Task prompt file and SHA-256 | `~/dev/agentic-reactor/study-direction-1231/task.md` (448 bytes), `4b2c5c00ac9d9ee054d9f7e8232706a8ab74d752e83f6c8aefd4ec1a2c604306` (checked before both arms) |
| Visualizer PR #281 branch and commits | `spike/journey-agy-30`: `4bf0e6b` (add `agy` ACP candidate + `VISUALIZER_ACP_RECORD`), `bf2724d` (seed `GAPS.md`), `253eaf7` (log Arm B gaps) |
| Arm A branch and head SHA | `study/direction-direct` at `383e1740e2940eb99c3c4e876511268ec64f5896` |
| Arm B branch and head SHA | `study/direction-visualizer` at `e344e67de1bfccd2dcb11923bf335c41d8ea9de1` (committed by operator after Arm B left changes uncommitted) |

## Arm comparison

### Arm A (`agy` direct)

| Metric | Value |
| --- | --- |
| Wall time | `1075.2 s` (17m 55.2s) |
| Builds (`@kanithanj/web` and root) | Yes |
| Bundle entry size (`index-*.js` vs `396,015 B` cap) | `389,600 B` (Pass) |
| Typecheck | Yes (0 errors) |
| CI zero-comment check (`v0-verify.yml`) | Yes (0 comments) |
| Unit tests (web / core) | 77 / 77 web; 205 / 205 core |
| Playwright Chromium | 94 / 94 passed |
| KD passed out of 26 | `26 / 26` |
| Defects found on diff review | 2 (both minor) |
| Slips against spec | 4 |

Full evidence: [arm-a/checks.md](arm-a/checks.md), [arm-a/diff-stat.txt](arm-a/diff-stat.txt), [arm-a/arm-a.log](arm-a/arm-a.log), [arm-a/screenshots/](arm-a/screenshots/).

### Arm B (`agy` through Visualizer)

| Metric | Value |
| --- | --- |
| Wall time | `759.0 s` (12m 39.0s) total (`18.4 s` understanding, `39.2 s` shaping, `0.8 s` boot, `693.3 s` edit; 0 restarts) |
| Builds (`@kanithanj/web` and root) | Yes |
| Bundle entry size (`index-*.js` vs `396,015 B` cap) | `389,817 B` (Pass) |
| Typecheck | Yes (0 errors) |
| CI zero-comment check (`v0-verify.yml`) | No (30+ comments) |
| Unit tests (web / core) | 78 / 78 web; 205 / 205 core |
| Playwright Chromium | 86 / 92 passed, 6 failed (5 real defects + 1 hardcoded `:4173` origin) |
| KD passed out of 26 | `19 / 26` (7 failed: KD-01, KD-05, KD-12, KD-15, KD-17, KD-18, KD-21) |
| Defects found on diff review | 6 (4 high, 2 medium) |
| Slips against spec | 5 |

Full evidence: [arm-b/checks.md](arm-b/checks.md), [arm-b/diff-stat.txt](arm-b/diff-stat.txt), [arm-b/arm-b.log](arm-b/arm-b.log), [arm-b/arm-b-summary.json](arm-b/arm-b-summary.json), [arm-b/screenshots/](arm-b/screenshots/).

Large file over 1 MB (linked, not included): [arm-b/acp-record.md](arm-b/acp-record.md) (`~/dev/agentic-reactor/study-direction-1231/logs/arm-b-acp.jsonl`, `3.6 MB`).

## Visualizer: value, no difference, and error

### Added value

1. **Enforced folder sandbox consent (`arm-b/journey/decisions.jsonl`, `arm-b/arm-b-summary.json`).** Visualizer paused for explicit approval on external reads of `SPEC.canvas.tsx` (`appr-1`, `appr-2`) and blocked an external screenshot path (`appr-3`).
2. **Kept a persistent audit trail (`arm-b/journey/`).** All stage plans, diagrams, decisions, turn durations, and 266 tool-call metrics survived on disk without deletion.

### Made no difference

1. **Monorepo understanding and architecture mapping (`arm-b/journey/plan.json`, `arm-b/journey/system-spec.json`, `arm-b/journey/architecture.svg`).** Visualizer spent `57.6 s` on turns 1 and 2, then SI still scanned `apps/web` and read target source files directly in turn 3 (`arm-b/journey/acp-trace.json`).
2. **Design stage skipped (`arm-b/journey/handoff.json`).** Existing-folder journeys skip Design, so Visualizer produced 0 design candidates (`activeCandidateId: ""`).

### Made an error

1. **Verified the wrong app (`arm-b/journey/handoff.json`, `arm-b/journey/verify/verify-desktop-v4.png`).** Visualizer booted root `package.json`'s `dev` script (`apps/desktop` on `http://127.0.0.1:5173`) instead of `apps/web`. Live verification photographed the untouched dark desktop shell and reported `"0 errors, 0 overflow, 4/4 interactions passed"` while `apps/web` had five Playwright failures.
2. **Injected conflicting wrapper instructions (`arm-b/journey/acp-trace.json`, turn 3).** Visualizer's generic edit prompt told SI to persist state in `localStorage` (conflicting with KD-21 opt-in storage and KD-26) and to run root `pnpm run type-check` / `pnpm run build` (which target `apps/desktop`).
3. **Reported an aborted SI turn as green (`arm-b/arm-b.log`, `arm-b/journey/handoff.json`).** When `appr-3` paused on Playwright's external `KD_SHOT_DIR`, `agy` stopped after 31 s without running Playwright or committing, yet Visualizer marked the run `running (v4) and verified live`.

## Visualizer artifacts paired with results

| Artifact | Result it led to |
| --- | --- |
| [arm-b/journey/plan.json](arm-b/journey/plan.json) | Described all four monorepo areas (`apps/desktop`, `apps/web`, `packages/core`, `src-tauri`); SI still re-scanned `apps/web` in turn 3. |
| [arm-b/journey/system-spec.json](arm-b/journey/system-spec.json) | Produced a 6-node architecture spec (`2855 B`) grounded in repo files; passed into turn 3 as a 1-line summary. |
| [arm-b/journey/architecture.svg](arm-b/journey/architecture.svg) / [architecture.mmd](arm-b/journey/architecture.mmd) | Visualized the monorepo in stage 3 (`stage-3-shaping-1280.png`); had no direct effect on `apps/web` layout or tests. |
| [arm-b/journey/flow-graph.json](arm-b/journey/flow-graph.json) | Mapped 4 high-level desktop/web flow nodes; did not model KD-01..KD-26 or `directionMachine`. |
| [arm-b/journey/acp-trace.json](arm-b/journey/acp-trace.json) | Recorded all 3 turns, prompts, and 266 tool calls; exposed the conflicting turn-3 wrapper prompt (`localStorage` and root `type-check`). |
| [arm-b/journey/decisions.jsonl](arm-b/journey/decisions.jsonl) | Logged 6 decisions including `appr-1` and `appr-2` external spec read approvals; omitted why `appr-3` terminated turn 3. |
| [arm-b/journey/handoff.json](arm-b/journey/handoff.json) | Recorded `liveUrl: http://127.0.0.1:5173` and `"verification.passed": true` on the wrong app (`apps/desktop`). |
| [arm-b/journey/verify/verify-desktop-v4.png](arm-b/journey/verify/verify-desktop-v4.png) / [verify-mobile-v4.png](arm-b/journey/verify/verify-mobile-v4.png) | Captured the untouched dark desktop shell instead of `apps/web`, giving a false-positive live check. |
| [arm-b/journey/stages/](arm-b/journey/stages/) (`stage-2`, `stage-3`, `stage-5` baseline & edited) | Documented the Visualizer UI across understanding, shaping, and running stages (no Design stage ran). |

## Human scoring table

| Artifact | Artifact quality 1-5 | Result it led to | Result quality 1-5 | Notes |
| --- | --- | --- | --- | --- |
| `arm-b/journey/plan.json` | | Codebase summary before edit | | |
| `arm-b/journey/system-spec.json` | | 6-node monorepo architecture IR | | |
| `arm-b/journey/architecture.svg` | | Rendered monorepo diagram | | |
| `arm-b/journey/flow-graph.json` | | High-level user flow graph | | |
| `arm-b/journey/acp-trace.json` | | Turn-3 folder edit (266 tool calls) | | |
| `arm-b/journey/decisions.jsonl` | | Sandbox approvals and edit log | | |
| `arm-b/journey/handoff.json` | | Final state and verification summary | | |
| `arm-b/journey/verify/verify-desktop-v4.png` | | Desktop live check (`apps/desktop` by mistake) | | |
| `arm-b/journey/verify/verify-mobile-v4.png` | | Mobile live check (`apps/desktop` by mistake) | | |
| `arm-b/journey/stages/stage-5-running-edited-1280.png` | | Visualizer running surface after edit | | |

## PR 2 fix pass through Visualizer (`fix-run/`)

After Arm A (`study/direction-direct`) was merged with `origin/main` (`3c857bf`, including `#161`, `#162`, `#163`) at merge commit `5b58c7d`, the seven blocking review fixes from Sensory Desk and Fleet Desk (`fix.md`, SHA-256 `233e81c198bea38c766bf03377ebd419f24040dbff946b78a1a803d104786dbc`) were run through Visualizer on `gemini-4-neon-high` (`agy acp`) after fixing the three open `#281` gaps (`8112fd2`, `9bc8d3d`).

- **Attempt 1 (`515.9 s`, 190 tool calls):** Visualizer's `journeySandbox.ts` falsely flagged `cd ../..` (after `cd apps/web`) as parent-directory traversal outside the sandbox; per the Gap 3 fix, Visualizer honestly paused in `building` as waiting on the person and not verified. Fixed on `#281` (`ca58591`, `1ee8f57`) and rerun once.
- **Rerun (`611.6 s`, 205 tool calls):** Applied all seven fix items across 13 files before pausing in `building` (not verified) on an unanswered consent prompt for `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium` (logged open on `#281` in `e9c22a2`).
- **Slips and operator verification:** Visualizer left the 13 edited files uncommitted (committed by operator as `3ab6ee5`). Independent verification caught 2 small Playwright slips (`results-screen.tsx` `freshnessLine` posted-date scope and `direction-kd.spec.ts` KD-11 SW bypass), fixed by operator in `25fd06e`. Final independent checks: `tsc --noEmit` pass, 205/205 core unit tests, 99/99 web unit tests, `liturgy-guard.sh` pass, 95/95 Playwright Chromium tests, 0 CI comments, `389,646 B` entry bundle (< `396,015 B`), 7/7 fix items and 26/26 KD checks passing.

Full fix-run evidence: [fix-run/checks.md](fix-run/checks.md), [fix-run/fix-summary.json](fix-run/fix-summary.json), [fix-run/acp-record.md](fix-run/acp-record.md), [fix-run/journey/](fix-run/journey/), [fix-run/screenshots/](fix-run/screenshots/).

## PR 2 second fix pass through Visualizer (`fix-run-2/`)

After fixing the open `/usr/bin/chromium` sandbox consent gap on `#281` (`8c85cdb`, `eb432cd`), the three second-pass review blockers (`fix2.md`, SHA-256 `f1edf0e774aae04e44e226d80406b0c319e6b1b432eeb9e4c9f07fa49327e596`) ran once through Visualizer on `gemini-4-neon-high` (`agy acp`) against `study/direction-direct` (`a2b791e`).

- **Visualizer run (`645.0 s`, 3 SI turns, 172 tool calls):** Moved all 11 bundled sample items from `apps/web/src/direction-catalog.ts` into `apps/web/tests/fixtures/direction-catalog.fixture.ts`, wired honest `"No source connected yet"` empty-source alternatives, wrapped `.chip-rail` at `>= 1024 px` in native CSS while keeping the scrolling fade row below `1024 px`, and fixed button/control cascade layer order so all targets stay `>= 44 px` with Playwright assertions. `/usr/bin/chromium` passed sandbox checks cleanly (`8c85cdb`), then exited under Playwright flags; when SI probed `~/.cache/ms-playwright`, Visualizer honestly paused in `building` (`appr-1`, not verified; logged open in `GAPS.md` as `49691c9`).
- **Slips and operator verification:** Visualizer left 9 files uncommitted (committed by operator as `6e9bef3`). Independent Playwright verification caught 1 small slip in `apps/web/tests/web.spec.ts` (the reveal `show-more` check needed a broader query matching > 6 real moves once invented catalog rows were removed; fixed by operator in `293d836`). Final checks: `tsc --noEmit` pass, 205/205 core unit tests, 99/99 web unit tests, `liturgy-guard.sh` pass, 95/95 Playwright Chromium tests, 0 CI comments, 0 client leaks, `ci-fitness.sh` pass, `389,635 B` entry bundle (`< 396,015 B`), 0 bundled sample matches in `apps/web/src/` or `dist/`, and 3/3 fix-2 items passing.

Full fix-run-2 evidence: [fix-run-2/checks.md](fix-run-2/checks.md), [fix-run-2/fix2-summary.json](fix-run-2/fix2-summary.json), [fix-run-2/acp-record.md](fix-run-2/acp-record.md), [fix-run-2/journey/](fix-run-2/journey/), [fix-run-2/screenshots/](fix-run-2/screenshots/).

## Scrub verification

All files in this directory (including `fix-run/` and `fix-run-2/`) were scrubbed to replace host names, usernames, and home paths (`~`, `laptop-1`, `mac-mini`, `laptop-2`) and checked with grep for real identifiers, tokens, and emails. Result: **0 matches** (verified after final write).

## Done when:

- Both arms ran once on `gemini-4-neon-high` with prompt SHA-256 `4b2c5c00ac9d9ee054d9f7e8232706a8ab74d752e83f6c8aefd4ec1a2c604306`, the PR 2 fix pass ran through Visualizer with `fix.md` SHA-256 `233e81c198bea38c766bf03377ebd419f24040dbff946b78a1a803d104786dbc`, and the PR 2 second fix pass ran once through Visualizer with `fix2.md` SHA-256 `f1edf0e774aae04e44e226d80406b0c319e6b1b432eeb9e4c9f07fa49327e596`.
- All study, fix-run, and fix-run-2 screenshots, check results, diff stats, scrubbed logs, and Visualizer journey artifacts are stored in this folder.
- Every committed file in this folder is under 1 MB; raw JSONL ACP recordings over 1 MB are linked in `arm-b/acp-record.md`, `fix-run/acp-record.md`, and `fix-run-2/acp-record.md`.
- Scrub grep returned 0 matches.
