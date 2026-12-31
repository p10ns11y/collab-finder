# Fix-run-2 check results (PR 2 second fix pass through Visualizer)

## Run metadata

| Field | Value |
| --- | --- |
| Date | 2026-12-31 |
| Machine | `laptop-1` |
| Model and harness | `gemini-4-neon-high` via `agy acp` inside Visualizer |
| Request file and SHA-256 | `~/dev/agentic-reactor/study-direction-1231/fix2.md` (`1,548 B`), `f1edf0e774aae04e44e226d80406b0c319e6b1b432eeb9e4c9f07fa49327e596` |
| Starting branch head (`study/direction-direct`) | `a2b791e` (PR `#164`) |
| Visualizer `#281` commits (`spike/journey-agy-30`) | `8c85cdb` (allow system Chromium paths for read and execute + test), `eb432cd` (mark system Chromium row fixed in `GAPS.md`), `49691c9` (log Playwright browser cache consent gap in `GAPS.md`) |
| Visualizer fix-2 run (`c4894073-fa06-4ecf-bb14-973ab4218151`) | `645.0 s` total (`17.6 s` understanding, `30.9 s` shaping, `0.8 s` boot, `591.0 s` edit; 3 SI turns, 172 tool calls); `/usr/bin/chromium` passed sandbox checks cleanly (`8c85cdb`), applied all 3 fix items across 9 files, then paused in `building` (not verified) on unanswered consent for `find ~/.cache/ms-playwright`; edits committed by operator as `6e9bef3` |
| Small operator slip fix | `293d836` (`apps/web/tests/web.spec.ts` broader query for the reveal `show-more` check after removing invented bundled catalog rows) |

## Build, checks, and bundle size (verified independently by operator)

| Check | Result | Detail |
| --- | --- | --- |
| `pnpm --filter @kanithanj/web build` + `tsc --noEmit` | Pass | 380 modules built cleanly; 0 TypeScript errors |
| `packages/core` `tsc --noEmit` + unit tests | Pass | 205 / 205 passed |
| `apps/web` unit tests (`check/*.test.ts`) | Pass | 99 / 99 passed |
| `bash scripts/liturgy-guard.sh` | Pass | `flowMachine` (8 states, 34 transitions), `resultsMachine` (4 states, 12 transitions), `directionMachine` (25 states, 57 transitions), `findings=0`, `deterministic=true`, all seeded faults caught |
| Full Playwright Chromium suite (`apps/web/tests/*.spec.ts`) | Pass | 95 / 95 passed (`44.9 s` after `293d836`; initial post-Visualizer run was 94 / 95 on `web.spec.ts` `show-more`) |
| CI zero-comment check (`packages/core` and `apps/web`) | Pass | 0 forbidden `//` or `/*` comments |
| Client leak check (`node scripts/ci-client-leak.mjs apps/web/dist`) | Pass | 0 standing-answers content leaks |
| `bash scripts/ci-fitness.sh` | Pass | 882 tracked files, 0 hits |
| Bundle cap (`apps/web/dist/assets/index-B-P28mgW.js` vs `396,015 B`) | Pass | `389,635 B` (`6,380 B` under cap) |
| Bundled sample data grep on `apps/web/src/` and `apps/web/dist/` | Pass | 0 matches for `BUNDLED_CATALOG`, `bundledMovesFor`, `bundled-*`, any of the 11 sample IDs/organisations, or `direction-catalog.fixture` |
| `apps/desktop` and `src-tauri` untouched | Pass | 0 files changed |

## Three fix items

| # | Fix item | Verdict | Evidence |
| --- | --- | --- | --- |
| 1 | Move 11 bundled projects, collaborations, study paths and people out of `apps/web/src/direction-catalog.ts` into test-only fixtures; with no connector connected, show `"No source connected yet"` plus real alternatives built from the person's own words and job pool; delete dead production catalog code | Pass | `apps/web/src/direction-catalog.ts` retains only `KIND_LABEL`, `KIND_PLURAL`, `KIND_APPROVAL`, `KIND_HANDOFF` (37 lines). All 11 sample items moved to `apps/web/tests/fixtures/direction-catalog.fixture.ts` (used only by `check/direction.test.ts` and `tests/direction-kd.spec.ts`). `bundledMovesFor` deleted from `direction-data.ts`; `deriveStudyMoves` added alongside `deriveSkillMoves`. `results-screen.tsx` (`alternativesLeadText`) renders `"No source connected yet for <kind>. Here are real alternatives built from your own words and the job pool."` plus `UNCHECKED_POINTING` (`connector-registry.ts`). Grep across `apps/web/src/` and `apps/web/dist/` returned 0 matches. Verified visually in `screenshots/1280x800-light-empty-source.png` and `screenshots/390x844-light-empty-source.png`. |
| 2 | Move-type chips wrap onto more rows with no mask or fade at `>= 1024 px`; single scrolling row with edge fade below `1024 px`; native CSS only | Pass | `apps/web/src/index.css` adds `@media (min-width: 1024px)` setting `.chip-rail` to `flex-wrap: wrap`, `overflow-x: visible`, `scroll-snap-type: none`, `padding-inline: 2px`, `mask-image: none` (pure CSS, 0 JS). `tests/direction-kd.spec.ts` asserts wrapped layout with no mask/overflow and `"Skills"` fully visible at `>= 1024 px`, and single row with `linear-gradient` edge fade below `1024 px`. Verified in `screenshots/1280x800-light-direction.png` (`chipRows=2`, `maskImage=none`, `skillsVisibleInsideRail=true`), `screenshots/1024x768-light-wrapped-chips.png` (`chipRows=2`, `maskImage=none`), and `screenshots/900x600-light-scrolling-row.png` (`chipRows=1`, `linear-gradient` fade, `chipRailScrollDiff=45`). |
| 3 | Fix cascade layer order in `button.tsx` and `index.css` so every button and control stays `>= 44 px` tall at every width and on coarse pointers; add Playwright assertion | Pass | `apps/web/src/components/ui/button.tsx` changed `size.sm` from `'min-h-11 px-3 py-1.5 lg:min-h-9'` to `'min-h-11 px-3 py-1.5'`. `apps/web/src/index.css` moved `@media (pointer: coarse) { a, button, summary, select, input[type='checkbox'], input[type='radio'] { min-height: 44px; } }` outside `@layer components` so unlayered rules win over `@layer utilities`. `tests/direction-kd.spec.ts` KD-03 asserts `minControlHeight >= 44` across ask, results, open flagged list, and About me dialog at `1024x768`, `1280x800`, and coarse pointer at `390x844`, `1024x768`, and `1280x800`. All 8 captures in `screenshots/manifest.json` confirm `minControlHeight=44`. |

## Screenshots (`screenshots/`, 8 PNGs + `manifest.json`, all under 1 MB)

- `1280x800-light-direction.png` — light direction screen at 1280x800 (`chipRows=2`, `Skills` visible, `maskImage=none`, `minControlHeight=44`, `scrollY=0`)
- `1280x800-light-opened.png` — light opened move at 1280x800 (`scrollY=0`, static header in view)
- `1280x800-light-empty-source.png` — light empty-source state (`Projects` selected: `"No source connected yet for projects..."` + unchecked lines + real alternatives) at 1280x800
- `390x844-light-direction.png` — light direction screen at 390x844 (`chipRows=1`, edge fade, `minControlHeight=44`, `scrollY=0`)
- `390x844-light-opened.png` — light opened move at 390x844 (`scrollY=0`, static header in view)
- `390x844-light-empty-source.png` — light empty-source state (`Projects` selected: `"No source connected yet for projects..."` + real alternatives) at 390x844
- `1024x768-light-wrapped-chips.png` — wrapped chips at 1024x768 (`chipRows=2`, `Skills` visible, no mask or fade)
- `900x600-light-scrolling-row.png` — single scrolling chip row at 900x600 (`chipRows=1`, `linear-gradient` edge fade, `chipRailScrollDiff=45`)

## Gaps and slips recorded

### Visualizer gaps (`#281`, `spike/journey-agy-30`)

1. **Fixed before run (`8c85cdb`, `eb432cd`)**: Allowed Playwright system browser binary paths (such as `/usr/bin/chromium`) for read and execute in `journeySandbox.ts` while continuing to require consent for writes or traversal (+ unit tests, 268/268 runner tests passing). Verified live in fix-run-2: `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium` executed with 0 consent prompts.
2. **Found during run, logged open (`49691c9`)**: `/usr/bin/chromium` (Chromium 159) exited under Playwright launch flags while `apps/web` expected Playwright revision `1194` (host cache holds `1259`). When SI probed `~/.cache/ms-playwright` with `find` outside the sandbox, Visualizer paused honestly in `building` (`appr-1`, `verification: null`) before Playwright passed and `git commit` ran.

### Slips on `study/direction-direct`

1. **Uncommitted edits after Visualizer fix-2 run**: Because `appr-1` paused the turn before `git commit`, Visualizer left 8 modified files and 1 new test fixture uncommitted. Logged as a slip and committed by operator as `6e9bef3`.
2. **`apps/web/tests/web.spec.ts:658` reveal `show-more` query**: Removing the 11 invented bundled moves left `"Senior backend engineer, Go and Postgres, distributed systems"` with 6 real moves (5 pool listings + 1 derived skill), so `show-more` legitimately did not render. Updated the test input to a broader query matching 32 real moves in `293d836`.
