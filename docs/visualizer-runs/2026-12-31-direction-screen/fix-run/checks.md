# Fix-run check results (PR 2 through Visualizer)

## Run metadata

| Field | Value |
| --- | --- |
| Date | 2026-12-31 |
| Machine | `laptop-1` |
| Model and harness | `gemini-4-neon-high` via `agy acp` inside Visualizer |
| Request file and SHA-256 | `~/dev/agentic-reactor/study-direction-1231/fix.md` (`2,524 B`), `233e81c198bea38c766bf03377ebd419f24040dbff946b78a1a803d104786dbc` |
| Pre-merge branch and base | `study/direction-direct` (`383e174`) merged with `origin/main` (`3c857bf`, including `#161`, `#162`, `#163`) at merge commit `5b58c7d` |
| Visualizer `#281` commits (`spike/journey-agy-30`) | `8112fd2` (3 open gaps fixed), `9bc8d3d` (`GAPS.md`), `ca58591` (relative `cd`/`..` sandbox fix), `1ee8f57` (`GAPS.md`), `e9c22a2` (open `/usr/bin/chromium` gap logged) |
| Visualizer attempt 1 (`8fd9a878-...`) | `515.9 s` total (`18.4 s` understanding, `31.7 s` shaping, `0.8 s` boot, `460.5 s` edit; 190 tool calls); paused in `building` (not verified) on false-positive `cd ../..` consent; fixed in `ca58591` |
| Visualizer rerun (`f93e061a-...`) | `611.6 s` total (`19.9 s` understanding, `25.6 s` shaping, `0.8 s` boot, `560.7 s` edit; 205 tool calls); applied 13 file edits, paused in `building` (not verified) on `/usr/bin/chromium` consent; edits committed by operator as `3ab6ee5` |
| Small operator slip fixes | `25fd06e` (`results-screen.tsx` pool posted-date freshness line + `direction-kd.spec.ts` SW-isolated empty-pool context) |

## Build, checks, and bundle size (verified independently by operator)

| Check | Result | Detail |
| --- | --- | --- |
| `pnpm --filter @kanithanj/web build` + `tsc --noEmit` | Pass | 380 modules built cleanly; 0 TypeScript errors |
| `packages/core` `tsc --noEmit` + unit tests | Pass | 205 / 205 passed |
| `apps/web` unit tests (`check/*.test.ts`) | Pass | 99 / 99 passed |
| `bash scripts/liturgy-guard.sh` | Pass | `flowMachine` (8 states, 34 transitions), `resultsMachine` (4 states, 12 transitions), `directionMachine` (25 states, 57 transitions), `findings=0`, `deterministic=true`, all seeded faults caught |
| Full Playwright Chromium suite (`apps/web/tests/*.spec.ts`) | Pass | 95 / 95 passed (44.0 s; after fixing 2 small slips in `25fd06e`; initial post-Visualizer run was 93 / 95) |
| CI zero-comment check (`packages/core` and `apps/web`) | Pass | 0 forbidden `//` or `/*` comments |
| Client leak check (`node scripts/ci-client-leak.mjs apps/web/dist`) | Pass | 0 standing-answers content leaks |
| Bundle cap (`apps/web/dist/assets/index-*.js` vs `396,015 B`) | Pass | `389,646 B` (`6,369 B` under cap) |
| `apps/desktop` and `src-tauri` untouched | Pass | 0 files changed outside `apps/web` and `docs/` |

## Seven fix items

| # | Fix item | Verdict | Evidence |
| --- | --- | --- | --- |
| 1 | `focus({ preventScroll: true })` and static header in view at 844x390 and 390/360/320 px when a move opens, pack loads, or warning appears (KD-05) | Pass | `App.tsx:126`, `direction-move-card.tsx:113`, `person-confirm.tsx:76` use `focus({ preventScroll: true })`. `tests/direction-kd.spec.ts` KD-05 passed across 1280, 844x390, 390, 360, 320. All 32 viewport captures in `screenshots/manifest.json` report `scrollY=0` and `hdrInView=true` (stage line, direction sentence, Change link, next action all in view). |
| 2 | Contextual questions (place, work rights, languages) only inside opened move, never on collapsed first card (KD-19) | Pass | `direction-move-card.tsx:186` renders `ContextualPromptRow` strictly inside `.role-detail`. `screenshots/manifest.json` confirms `collapsedPromptCount=0` across all 41 captures and `screenshots/1280x800-light-direction.png` shows no input on the collapsed card. |
| 3 | Remove all 11 hardcoded `checkedAt` dates from `direction-catalog.ts`; take checked date from pool refresh and say stale data plainly | Pass | `check/direction.test.ts` asserts 0 `checkedAt:` properties and 0 `'2026-11-19T19:42:26Z'` literals in `direction-catalog.ts`. `direction-data.ts` injects `pool.checkedRange.to` and emits `"Stale data: last checked ..."` / `"Stale data. Older than 7 days ..."` when older than `STALE_DAYS`. |
| 4 | Single-row move-type chip rail scrolling sideways with fade mask using native CSS and zero JS | Pass | `apps/web/src/index.css` defines `.chip-rail` with `flex-wrap: nowrap`, `overflow-x: auto`, `scroll-snap-type: x proximity`, and `mask-image` right-edge fade. `screenshots/manifest.json` reports `chipRows=1` at 1280, 1024, 844x390, 390, 360, 320, 280, and 3840 px. |
| 5 | SI harness tools (MCP + WebMCP) never send `HE_APPROVES` or `HE_MOVED`; add asserting test | Pass | `harness/si-session.ts` defines `PERSON_ONLY_EVENTS = ['HE_APPROVES', 'HE_MOVED']` and `HARNESS_TOOLS`. `check/si-mcp.test.ts` asserts neither `HARNESS_TOOLS` nor `PAGE_TOOLS` nor `webmcp.ts` can send `HE_APPROVES` or `HE_MOVED`. |
| 6 | Render `directionMachine` moves and alternatives; zero-result search enters alternatives with at least one useful move (KD-11) | Pass | `results-screen.tsx` renders `snap.context.moves`, removed `"No roles match that description yet."`, and routes zero-match/out-of-scope/empty-pool searches to `alternatives` with concrete moves (`screenshots/state-alternatives-no-results.png`, `direction-kd.spec.ts` KD-11). |
| 7 | With no connector connected, state honestly in alternatives view that projects, collaborations, and people have no source using machine `unchecked` context | Pass | `connector-registry.ts` sets `UNCHECKED_POINTING` to `'Not checked: no source connected for projects, collaborations or people'`. `results-screen.tsx` renders `<UncheckedLines lines={snap.context.unchecked} />` inside `alternatives-panel` (`screenshots/state-alternatives-no-results.png`). |

## Acceptance checks KD-01 to KD-26

| Check | Verdict | Evidence |
| --- | --- | --- |
| KD-01 Widths | Pass | `tests/direction-kd.spec.ts` and `screenshots/manifest.json`: `overflow=0` at 280, 320, 360, 390, 844x390, 1024, 1280, 3840 px. |
| KD-02 Zoom | Pass | `tests/direction-kd.spec.ts` KD-02 and `screenshots/state-zoom-200-1280.png`: `overflow=0`, direction sentence, Change, and next action visible at 200% zoom (1280x800). |
| KD-03 Targets | Pass | `tests/direction-kd.spec.ts` KD-03 passed: >= 44 px on touch, >= 24 px on desktop. |
| KD-04 Inputs | Pass | `tests/direction-kd.spec.ts` KD-04 passed: >= 16 px font size on mobile inputs and dialog fields. |
| KD-05 Static controls | Pass | `tests/direction-kd.spec.ts` KD-05 passed and all 32 viewport captures confirm `scrollY=0` and `hdrInView=true` on direction screen and opened move. |
| KD-06 Containment | Pass | `tests/direction-kd.spec.ts` KD-06 passed; chip rail scrolls cleanly inside its container with right-edge fade. |
| KD-07 Contrast | Pass | `tests/direction-kd.spec.ts` KD-07, `tests/results.spec.ts`, `tests/web.spec.ts`: 0 axe WCAG A/AA contrast violations. |
| KD-08 Native-first | Pass | `check/direction.test.ts` KD-08 and `apps/web/src/index.css`: native HTML + layered CSS (`.chip-rail` pure CSS), 0 `transition: all`. |
| KD-09 Motion | Pass | `tests/direction-kd.spec.ts` KD-09 and `screenshots/state-reduced-motion.png`: instant swaps under `prefers-reduced-motion`, 0 looping animations, 0 sound. |
| KD-10 Dates | Pass | `tests/direction-kd.spec.ts` KD-10 and `screenshots/1280x800-light-direction.png`: kind 1st, posted date 2nd, checked date beside it. |
| KD-11 Empty market | Pass | `tests/direction-kd.spec.ts` KD-11 (after operator SW-isolation fix `25fd06e`) and `screenshots/state-alternatives-no-results.png`: enters `alternatives` with useful moves and honest unchecked lines. |
| KD-12 Approval | Pass | `check/direction-machine.test.ts`, `check/direction.test.ts`, `check/si-mcp.test.ts`, `tests/direction-kd.spec.ts`: no product/harness `HE_APPROVES` or `HE_MOVED`, edits clear approval. |
| KD-13 Intent | Pass | `bash scripts/liturgy-guard.sh` passed for `directionMachine` (25 states, 57 transitions, `findings=0`, `deterministic=true`). |
| KD-14 Privacy | Pass | `tests/direction-kd.spec.ts`, `tests/web.spec.ts`, `ci-client-leak.mjs`: 0 network requests carry person input. |
| KD-15 Screenshot pass | Pass | 41 screenshots captured and inspected under `screenshots/` across light and dark preference at all 8 viewports plus all required states. |
| KD-16 Missing posted date and stale moves | Pass | `check/direction.test.ts`, `tests/direction-kd.spec.ts`, `screenshots/state-posted-unknown.png`: `Posted: Unknown` renders when absent; stale data notice shows when older than `STALE_DAYS`. |
| KD-17 Same organisation | Pass | `check/direction.test.ts`, `tests/direction-kd.spec.ts`, `screenshots/state-flagged-needs-decision.png`: second move at same org flagged `Needs your decision`. |
| KD-18 Flagged lines and Filters button | Pass | `check/direction.test.ts`, `tests/direction-kd.spec.ts`: neutral folded flagged lines, no Hidden roles list, no `Apply` on filters. |
| KD-19 Contextual questions | Pass | `tests/direction-kd.spec.ts`, `screenshots/manifest.json` (`collapsedPromptCount=0`): contextual prompts only inside opened move. |
| KD-20 Pack copy | Pass | `check/direction.test.ts`, `tests/direction-kd.spec.ts`, `screenshots/state-pack-opened.png`: pack opens inside move; copy produces plain text with line breaks. |
| KD-21 Local tracking | Pass | `check/direction.test.ts`, `tests/direction-kd.spec.ts`, `screenshots/state-tracking-opt-in-export.png`, `screenshots/state-tracking-deleted.png`: 0 storage before opt-in, JSON export, clean delete. |
| KD-22 `/?all` | Pass | `tests/web.spec.ts`, `tests/flow.spec.ts`, `screenshots/state-all-options.png`: full view works cleanly. |
| KD-23 Six move types | Pass | `check/direction-machine.test.ts`, `check/connector-registry.test.ts`, `tests/direction-kd.spec.ts`: all 6 kinds open `destinationOpen.<kind>` without connectors and accept optional connectors. |
| KD-24 Empty move type | Pass | `check/direction-machine.test.ts`, `tests/direction-kd.spec.ts`: empty move types enter `alternatives` with useful moves of other types. |
| KD-25 Same fields for every type | Pass | `tests/direction-kd.spec.ts`: every type shows type, posted date / `Posted: Unknown`, checked date, and plain reason in the same order. |
| KD-26 Light only | Pass | `check/direction.test.ts` KD-26, `tests/direction-kd.spec.ts`, and all 16 `*-dark-pref-*.png` captures confirm `bg=rgb(243, 237, 228)` and `colorScheme=light` under dark OS preference. |

Score: **26 / 26 passed, 0 failed, 0 not checked** (after 2 small operator slip fixes in `25fd06e`).

## Screenshot scroll notes

All 32 viewport captures (8 viewports x light & dark preference x direction & opened move), `state-posted-unknown.png`, `state-alternatives-no-results.png`, `state-all-options.png`, `state-zoom-200-1280.png`, and `state-reduced-motion.png` were taken with **zero page scroll** (`scrollY=0`). Four state captures scrolled explicitly to bring below-the-fold sections into the 1280x800 viewport:
1. `state-flagged-needs-decision.png` (`scrollY=1067`): expanded `Flagged: 1` and scrolled to the flagged section.
2. `state-pack-opened.png` (`scrollY=654`): scrolled to show the opened pack fields inside the move card.
3. `state-tracking-opt-in-export.png` (`scrollY=1382`): scrolled to the Local tracking section to show opt-in records, JSON export preview, and Delete button.
4. `state-tracking-deleted.png` (`scrollY=1411`): kept scroll position at Local tracking to show the cleared opt-in state after Delete.

## Gaps and slips recorded

### Visualizer gaps (`#281`, `spike/journey-agy-30`)

1. **Fixed (`8112fd2`, `9bc8d3d`)**: Monorepo workspace preview target resolution (`resolveWorkspacePreviewTarget`), removal of opinionated `localStorage` / root build instructions from `buildFolderEditPrompt`, pausing on unanswered consent as waiting on person and not verified, plus `VISUALIZER_ALLOWED_PATHS` operator pre-allow list.
2. **Found in Attempt 1 and fixed (`ca58591`, `1ee8f57`)**: `journeySandbox.ts` (`inspectShellCommand`) falsely flagged `cd ../..` after `cd apps/web` as an outside-sandbox traversal, halting Attempt 1 before verification and commit. Fixed by tracking simulated `currentDir` across chained shell segments.
3. **Found in Rerun, logged open (`e9c22a2`)**: `journeySandbox.ts` (`safeSystemPaths`) did not whitelist `/usr/bin/chromium`, so `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium` triggered an unanswered consent prompt (`appr-1`). Visualizer honestly paused in `building` (`verification: null`) instead of falsely reporting green, leaving edits uncommitted.

### Slips on `study/direction-direct`

1. **Uncommitted edits after Visualizer rerun**: Because `appr-1` paused the turn before `git commit`, Visualizer left 13 modified files uncommitted. Logged as a slip and committed by operator (`3ab6ee5`).
2. **`results-screen.tsx` `freshnessLine` posted-date mismatch (`results.spec.ts:205` failed)**: `freshnessLine` computed posted dates across bundled non-pool moves instead of the shown pool rows. Small slip fixed by operator (`25fd06e`).
3. **`direction-kd.spec.ts` KD-11 SW cache leak (`direction-kd.spec.ts:244` failed)**: The second `page.goto('/')` in the merged KD-11 test served the cached 300-row pool through the Service Worker registered on the first `goto('/')`, bypassing `page.route(/\/pool\.json/)`. Small slip fixed by operator using a `serviceWorkers: 'block'` context (`25fd06e`).
