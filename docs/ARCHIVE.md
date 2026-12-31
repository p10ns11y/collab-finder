# Cleanup inventory (phase A)

Phase A only. This file is the keep-or-archive list for review. Nothing is deleted until two reviewers sign off.

Scope: `apps/web` (the public site) plus shared repo scripts, `apps/web/check`, and CI workflow steps. `apps/desktop` and `src-tauri` are out of scope and stay untouched.

Job-seeker flow used as the keep test:

1. Open `/`.
2. Read the header freshness line.
3. Answer “What work have you been doing?” and choose Find directions.
4. Read the direction sentence, move cards, last-checked line, and stale banner.
5. Open a move, prepare a pack, approve, hand off, and optionally track.
6. Use privacy, compare, listing removal, and offline reload as supporting pages.

Reachability was traced from `apps/web/index.html` → `src/main.tsx` → `/compare` or `ProofProvider` + `App`. `App` shows `ResultsScreen` unless `location.hash === '#all'` or the query has `all`.

There is no repo-root `check/` directory. Unit checks live in `apps/web/check`. Shared scripts live in `scripts/`.

## Summary

| | Count | Notes |
|---|---:|---|
| Inventory rows | 189 | routes, files, deps, CI steps, script groups |
| KEEP | 146 | on the direction flow or a named check |
| ARCHIVE | 9 | unused or not end-to-end; restore SHA given |
| MAYBE | 34 | reviewers decide |
| Estimated lines removed if ARCHIVE only | 552 | eight unused files; unused CSS rules are extra |
| Estimated lines if MAYBE old-flow files also leave | ~2,400 plus 36,488 in `docs/visualizer-runs` | only after sign-off |
| Dependencies removed now | 0 | knip found no unused `apps/web` package; depcheck’s `tailwindcss` hit is a false positive (`@import 'tailwindcss'` in `src/index.css`) |
| Dependencies that MAYBE leave later | 2 | `@ui-sdk/core`, `@ui-sdk/react` if the `ui-sdk=1` path leaves |
| Entry chunk now | 391,285 B | `apps/web/dist/assets/index-f-U5kfWc.js`; baseline 377,158 B; cap 396,015 B |
| Entry impact of ARCHIVE now | ~0 B | ARCHIVE files are not on the default entry graph |
| Lazy bytes tied to MAYBE old flow / UI SDK | ~242 kB uncompressed | flow×2 83,336; stage×2 8,564; source-gaps UI 1,069; sdk-path 108,189; sheet-presentation 39,229 |

Build used for chunk names: `pnpm --filter @kanithanj/web build`.

Duplicate chunk names:

- `flow-*`, `stage-*`, `person-confirm-*`: intentional retry copies from `import('…?r=1')` in `App.tsx`. Same byte size twice.
- `source-gaps-*`: two different modules. `source-gaps-e54m0utE.js` is `packages/core` gap guidance (imported by WebMCP). `source-gaps-BYBfSBZ2.js` is the `/?all` panel.

MUST KEEP even if nearby MAYBE files leave: direction screen and move cards; freshness line and stale banner; privacy scans and client-leak checks; `sw.template.js` and `sw-update.ts` (urgent freeze fix in another PR; do not edit); `deploy-build.ts`, `pool-source.json`, `vercel.json`; empty connector registry; WebMCP / polyfill wiring; tests for kept surfaces.

## Reachability

```text
index.html
  main.tsx
    pathname /compare → compare.tsx
    else ProofProvider(cards.tsx) → App.tsx
      always: pool load, freshness header, footer, WebMCP register, flow.ts + stage.tsx load
      default / : ResultsScreen (direction)
      #all or ?all : old form, stage.ViewPanel, source-gaps, person-confirm cards
      ?ui-sdk=1 and showAll : sdk-path region picker / results
```

Default `/` Playwright coverage: `tests/direction-kd.spec.ts`, `tests/results.spec.ts`, and the reveal cases in `tests/web.spec.ts`. Most of `web.spec.ts` and all of `flow.spec.ts` open `/?all` or `/#all`.

## Routes and screens

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `/` | Direction ask → moves → pack → track | KEEP | Steps 1–5 of the job-seeker flow |
| `/compare` | Public comparison page | KEEP | Linked from header and footer; `tests/compare.spec.ts` |
| `/privacy` | Privacy and terms | KEEP | Footer link; offline privacy test |
| `/llms.txt`, `/llms-full.txt` | Tool catalog for agents | KEEP | WebMCP / agent discovery; `check/llms.test.ts` |
| `/robots.txt` | Allow crawl | KEEP | Static deploy file |
| `/?all` and `#all` | Older describe-yourself form, three groups, CV outline, apply pack | MAYBE | Reachable from “Show all options” and from WebMCP `find_roles` (`showAllOptions` sets `#all`). Not the default `/` path. Open question: keep this second flow, or rewire WebMCP onto the direction screen first? |
| `/?ui-sdk=1&all` | UI SDK region picker and results | MAYBE | Only when both flags are set. Default direction screen never loads `sdk-path`. Open question: is the UI SDK path still an approved experiment? |

## App shell and direction flow (KEEP)

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `apps/web/index.html` | HTML entry | KEEP | Real entry |
| `apps/web/src/main.tsx` | Root render, compare split, service-worker watch | KEEP | Entry; starts update watch in production |
| `apps/web/src/App.tsx` | Shell: pool load, header freshness, default vs `#all`, WebMCP host | KEEP | Loads the direction screen and WebMCP. The `#all` form inside this file is MAYBE with the old flow |
| `apps/web/src/results-screen.tsx` | Direction screen | KEEP | Ask, moves, freshness, stale banner, tracking |
| `apps/web/src/direction-stage.tsx` | Stage line, flagged list, About me | KEEP | Direction progress and About me |
| `apps/web/src/direction-move-card.tsx` | Move cards | KEEP | Move cards on the direction screen |
| `apps/web/src/direction-pack.tsx` | Pack prepare / approve / handoff | KEEP | Pack step |
| `apps/web/src/direction-tracking.tsx` | Opt-in local tracking | KEEP | Track step |
| `apps/web/src/direction-data.ts` | Build moves, packs, stale warning | KEEP | Direction data |
| `apps/web/src/direction-machine.ts` | Direction xstate machine | KEEP | Direction state |
| `apps/web/src/direction-catalog.ts` | Kind labels | KEEP | Move-type chips |
| `apps/web/src/tracking-store.ts` | Opt-in localStorage | KEEP | Track step |
| `apps/web/src/unchecked-lines.tsx` | Unchecked connector lines | KEEP | Empty-registry honesty on the direction screen |
| `apps/web/src/connector-registry.ts` | Empty registry contract | KEEP | MUST KEEP empty connector registry |
| `apps/web/src/connectors.ts` | Runtime registry used by the direction screen | KEEP | Direction prepare/research; default list is empty |
| `apps/web/src/page-tools.ts` | CV outline, apply pack, typed phrases | KEEP | Direction packs call `buildCvOutline` / `buildApplyPack`; WebMCP uses the same helpers |
| `apps/web/src/regions.ts` | Region ids | KEEP | WebMCP filters and old form; still imported by `App.tsx` |
| `apps/web/src/ui/index.ts` | UI re-exports | KEEP | Direction screen imports Alert/Button/Input/Select/Stack/Badge |
| `apps/web/src/ui/layout.tsx` | Stack (used); FilterBar and Inline (unused) | KEEP | `ResultsScreen` uses `Stack`. Unused exports noted below |
| `apps/web/src/components/ui/alert.tsx` | Alert | KEEP | Ask errors, stale/alternatives |
| `apps/web/src/components/ui/button.tsx` | Button | KEEP | Find directions and pack actions |
| `apps/web/src/components/ui/badge.tsx` | Badge | KEEP | Move cards and compare |
| `apps/web/src/components/ui/card.tsx` | Card | KEEP | Compare and person-confirm |
| `apps/web/src/components/ui/field.tsx` | Input, Label, Select, Textarea | KEEP | Direction paste/About me; Label used on `#all` form |
| `apps/web/src/lib/utils.ts` | `cn` | KEEP | UI class merge |
| `apps/web/src/index.css` | App CSS, chips, SW refresh notice | KEEP | Direction layout and update notice |
| `apps/web/src/tokens.json` | Design tokens | KEEP | `tokens-css.ts` input |
| `apps/web/src/tokens.css` | Generated theme | KEEP | Imported by `index.css` |
| `apps/web/src/compare.tsx` | Compare page | KEEP | `/compare` |
| `apps/web/src/compare-copy.ts` | Compare copy | MAYBE | Page is linked, but copy talks about harnesses, SI models, and unfinished private-engine work. Open question: rewrite for a job seeker, or keep as a public comparison? |
| `apps/web/src/sw-update.ts` | Service-worker update watch | KEEP | MUST KEEP; do not edit in this cleanup |
| `apps/web/sw.template.js` | Service worker | KEEP | MUST KEEP; do not edit in this cleanup |
| `apps/web/src/webmcp.ts` | WebMCP tools + polyfill load | KEEP | MUST KEEP approved WebMCP hooks |
| `apps/web/src/webmcp-attrs.d.ts` | Declarative tool attributes | KEEP | `#all` form `toolname` attributes |
| `apps/web/src/tool-catalog.ts` | Tool names and schemas | KEEP | WebMCP + llms |
| `apps/web/src/person-confirm.tsx` | Confirm dialog and apply-pack cards | KEEP | WebMCP apply/send confirm; also `#all` cards |
| `apps/web/src/person-confirm-retries.d.ts` | `*?r=1` module type | KEEP | Retry imports in `App.tsx` |
| `apps/web/public/privacy.html` | Privacy page | KEEP | Footer link; offline privacy test. The local-storage sentence is MAYBE in the copy table below |
| `apps/web/public/legal.css` | Privacy page CSS | KEEP | `privacy.html` links `/legal.css`; knip missed the HTML link |
| `apps/web/public/llms.txt` | Short tool list | KEEP | Agent discovery |
| `apps/web/public/llms-full.txt` | Full tool schemas | KEEP | Agent discovery |
| `apps/web/public/robots.txt` | Robots | KEEP | Deploy static file |
| `apps/web/src/flow.ts` | Old find/match/pack machine | MAYBE | Loaded on every visit; WebMCP reads `Snap`. UI is `#all` only. Open question: keep until WebMCP is rewired? |
| `apps/web/src/stage.tsx` | Old step rail and result groups | MAYBE | Rendered only when `showAll`. Chunks `stage-*.js` |
| `apps/web/src/source-gaps.tsx` | “Sources to add” panel | MAYBE | Rendered only on `#all`. WebMCP returns gap text without this panel |
| `apps/web/src/cards.tsx` | ProofProvider + old result cards | MAYBE | `main.tsx` always wraps `ProofProvider`, but `Groups` / “I’m interested” render only on `#all`. Open question: drop the provider from the default entry? |
| `apps/web/src/breadth.ts` | Writes found-count to localStorage | MAYBE | Imported only by `cards.tsx`. Same `#all` proof UI |
| `apps/web/src/sdk-path.tsx` | UI SDK pickers | MAYBE | `?ui-sdk=1` and `#all` only |
| `apps/web/src/ui-sdk-flag.ts` | Reads `ui-sdk=1` | MAYBE | Same flag path |
| `apps/web/src/results-machine.ts` | Older 4-state results machine | MAYBE | Live `ResultsScreen` uses `direction-machine`. `rg results-machine apps/web/src` hits only this file. Still used by liturgy, `results-liturgy.test.ts`, and the SI harness. Open question: retire with the harness results machine? |

Unused exports on KEEP files (not separate deletions yet): `LayoutPopover` is a whole unused file (ARCHIVE). `FilterBar` and `Inline` in `layout.tsx`; knip also lists internal helpers in `direction-data.ts`, `connector-registry.ts`, `page-tools.ts`. Leave those until a later simplify pass.

## ARCHIVE (unused or not end-to-end)

Restore with the SHA. No git tags.

| Path | What it does | Verdict | Reason | Last SHA |
|---|---|---|---|---|
| `apps/web/src/direction-local.ts` | Older local pointing helpers | ARCHIVE | No `src/` importer. Live pointing is `direction-data.ts`. Only `check/connector-registry.test.ts` imports `pointWithoutConnectors`. `rg "direction-local" apps/web --glob '!check/**'` → no hits | `4c6af0f942575ef22692ea47dbc9b87f6af41842` |
| `apps/web/src/components/ui/popover.tsx` | `LayoutPopover` | ARCHIVE | No screen import. `rg "LayoutPopover\|FilterBar\|from ['\\\"].*popover" apps/web` hits only `ui/index.ts`, `layout.tsx`, and this file | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `apps/web/src/lib/media.ts` | `useMedia` / `useNarrow` | ARCHIVE | Only used by unused `FilterBar` and `popover.tsx`. `rg "useNarrow\|useMedia" apps/web` hits those three files | `8189ecf405ce3b67612cbdc4bd1ab46bb3af0471` |
| `apps/web/scripts/generate-llms.ts` | Writes `public/llms*.txt` | ARCHIVE | knip unused file. `rg "generate-llms"` finds no caller. `llms-text.ts` stays; tests compare committed public files to that module | `7075749a9ec41bf05e974c16dd567df5a0a27f6d` |
| `apps/web/scripts/flow-mutants.sh` | Manual flow mutation table | ARCHIVE | No package script, CI step, or other caller. `rg "flow-mutants"` hits only this file | `739e219b862ecc1817aa4743530c0620da0f6a21` |
| `apps/web/scripts/source-gap-mutants.sh` | Manual source-gap mutation table | ARCHIVE | No package script, CI step, or other caller. `rg "source-gap-mutants"` hits only this file | `e7c9fa3a9f85860f3b22afaf53d178e10149a76a` |
| `scripts/web-preview-smoke.mjs` | Desktop web-preview smoke | ARCHIVE | Not in CI, not in `package.json`, not a `*.verify.mjs` runner. `rg "web-preview-smoke"` hits only this file | `9236e3601bffee476ae8431d5758a3b13ba029fb` |
| `scripts/test-pull-cvdata.sh` | Scratch test for CV data pull | ARCHIVE | `rg "test-pull-cvdata.sh"` finds no caller. Desktop CV tooling, unused by web checks | `aa6f3844f8255e33349adeb72d6ace11602f0d02` |
| `apps/web/src/index.css` unused rules `.reveal-late`, `.pop` | Unused animation classes | ARCHIVE | `rg "reveal-late" apps/web/src --glob '!index.css'` → no hits. File itself stays KEEP | `f835b78dd76ec234d772e5389b48dba0bf880df0` |

`layout.tsx` stays because `Stack` is used. After popover/media leave, drop unused `FilterBar`/`Inline` in a follow-up simplify.

## Build, deploy, privacy checks (KEEP)

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `apps/web/scripts/deploy-build.ts` | Auto-deploy build and output checks | KEEP | MUST KEEP auto-deploy |
| `apps/web/pool-source.json` | Published pool pointer | KEEP | MUST KEEP auto-deploy |
| `apps/web/vercel.json` | Vercel build, headers, rewrites | KEEP | MUST KEEP auto-deploy |
| `apps/web/scripts/prepare-pool.ts` | Pool parse + privacy scan into `public/pool*.json` | KEEP | Build privacy scan |
| `apps/web/scripts/tokens-css.ts` | Writes `tokens.css` | KEEP | `npm run build` |
| `apps/web/scripts/llms-text.ts` | llms file source | KEEP | `check/llms.test.ts` |
| `apps/web/scripts/stage-deploy.sh` | Emergency static upload helper | MAYBE | Documented in `apps/web/README.md`; Vercel uses `deploy-build.ts`. Open question: still needed as emergency path? |
| `apps/web/vite.config.ts` | Vite, SW emit, retry copies, polyfill chunk | KEEP | Build and SW |
| `apps/web/package.json` | Web package scripts and deps | KEEP | Build/test entry |
| `apps/web/tsconfig.json` | Typecheck include | KEEP | `tsc --noEmit` |
| `apps/web/playwright.config.ts` | E2E config | KEEP | Playwright check |
| `apps/web/.gitignore` | Ignore dist/pool | KEEP | Build hygiene |
| `apps/web/README.md` | Web deploy and check notes | KEEP | Operator deploy steps |
| `packages/core/fixtures/pool.sample.json` | Synthetic pool for local/CI web build | KEEP | `prepare-pool.ts` default input |
| `scripts/ci-client-leak.mjs` | Client leak check | KEEP | MUST KEEP client-leak check; v0-verify and deploy-build |
| `scripts/ci-client-leak.test.mjs` | Leak-check unit test | KEEP | `pnpm run check:client-leak` |
| `scripts/ci-privacy-scan.py` | Repo privacy scan | KEEP | MUST KEEP privacy scan; `ci-fitness.sh` |
| `scripts/ci-privacy-scan-test.py` | Privacy scan self-test | KEEP | fitness job |
| `scripts/ci-privacy-allow` | Privacy allow list | KEEP | privacy scan |
| `scripts/scan-web-privacy.mjs` | Desktop web-preview privacy scan | KEEP | CI `web-preview` job (desktop preview output, still a privacy check) |
| `scripts/operator-personal-names.mjs` | Names list for preview scan | KEEP | used by `scan-web-privacy.mjs` |
| `scripts/ci-secrets-scan.mjs` | Secret-shape scan | KEEP | fitness |
| `scripts/ci-host-alias.mjs` | Host alias check | KEEP | fitness |
| `scripts/ci-action-pin.mjs` | Action pin check | KEEP | fitness |
| `scripts/ci-fitness.sh` | Fitness bundle | KEEP | CI fitness job |
| `scripts/ci-go-live.py` | Public-preview exposure check | KEEP | CI go-live job |
| `scripts/ci-go-live-test.py` | Go-live self-test | KEEP | CI go-live job |
| `scripts/ci-go-live-targets.json` | Probe targets | KEEP | go-live check |
| `GO-LIVE.md` | Dated public-site yes | KEEP | go-live check reads this file |

## Tests and harness

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `apps/web/check/direction.test.ts` | Direction data and stale rules | KEEP | Direction flow check |
| `apps/web/check/direction-machine.test.ts` | Direction machine | KEEP | Direction flow check |
| `apps/web/check/connector-registry.test.ts` | Empty registry + `direction-local` | MAYBE | KEEP registry cases. `pointWithoutConnectors` cases leave if `direction-local.ts` leaves |
| `apps/web/check/deploy-build.test.ts` | Deploy build | KEEP | Auto-deploy check |
| `apps/web/check/sw.test.ts` | Service worker | KEEP | SW check |
| `apps/web/check/sw-update.test.ts` | Update watch | KEEP | SW check |
| `apps/web/check/precache.test.ts` | Precache / pool network-first | KEEP | SW check |
| `apps/web/check/chunks.test.ts` | Entry size, lazy polyfill, retry chunks | KEEP | Bundle check |
| `apps/web/check/entry-chunk-baseline.json` | Entry baseline | KEEP | chunks test |
| `apps/web/check/llms.test.ts` | llms files | KEEP | WebMCP docs check |
| `apps/web/check/page-tools.test.ts` | Pack/outline helpers | KEEP | Direction packs + WebMCP |
| `apps/web/check/compare.test.ts` | Compare copy vs `docs/COMPARE.md` | KEEP | `/compare` check |
| `apps/web/check/type-scale.test.ts` | Type scale | KEEP | Direction UI check |
| `apps/web/check/si-mcp.test.ts` | SI harness cannot approve/move | KEEP | MUST KEEP ACP hooks |
| `apps/web/check/liturgy.test.ts` | Liturgy vs live machines | KEEP | CI `pnpm liturgy` via light check |
| `apps/web/check/results-liturgy.test.ts` | results + direction liturgy | MAYBE | Direction half stays. results-machine half follows the MAYBE on `results-machine.ts` |
| `apps/web/check/flow.test.ts` | Old flow machine | MAYBE | Tests `#all` machine |
| `apps/web/check/contract.test.ts` | WebTraps vs old form | MAYBE | Pins `#all` form fields |
| `apps/web/check/app-confirm.test.ts` | Confirm wiring in `App.tsx` | KEEP | WebMCP confirm wiring |
| `apps/web/tests/direction-kd.spec.ts` | Direction KD Playwright | KEEP | Direction flow |
| `apps/web/tests/results.spec.ts` | Direction layout, freshness, stale | KEEP | Freshness and stale banner |
| `apps/web/tests/compare.spec.ts` | Compare page | KEEP | `/compare` |
| `apps/web/tests/fixtures/direction-catalog.fixture.ts` | Test-only connector catalog | KEEP | Direction tests and client-leak markers; must not ship |
| `apps/web/tests/web.spec.ts` | Mixed Playwright | MAYBE | KEEP `/` reveal, privacy, leak, SW cases. Most cases open `/?all`. Open question: retarget leak/offline/abuse checks to `/` if `#all` leaves? |
| `apps/web/tests/flow.spec.ts` | Old flow + WebMCP on `/?all` | MAYBE | Old flow. Some WebMCP cases must move if `#all` leaves |
| `apps/web/tests/flow-model.ts` | Flow path oracle | MAYBE | Used by `flow.spec.ts` and `flow.test.ts` |
| `apps/web/harness/si-mcp.ts` | Stdio SI harness | KEEP | MUST KEEP ACP hooks; `.mcp.json` |
| `apps/web/harness/si-session.ts` | Harness session over flow/results/direction | KEEP | ACP hooks |
| `apps/web/scripts/liturgy-check.ts` | Liturgy runner | KEEP | `pnpm liturgy` |
| `apps/web/scripts/liturgy-export-graph.ts` | Graph export | KEEP | liturgy |
| `spec/tla/WebTraps.tla` | Old form TLA+ | MAYBE | Models `#all` form. v0-verify tla job |
| `spec/tla/WebTraps.cfg` | WebTraps config | MAYBE | same |
| `spec/tla/ApplyLedger.tla` | Apply ledger model | KEEP | v0-verify tla job |
| `spec/tla/ApplyLedger.cfg` | ApplyLedger config | KEEP | tla job |
| `spec/tla/RefreshSwap.tla` | Pool refresh model | KEEP | tla job |
| `spec/tla/RefreshSwap.cfg` | RefreshSwap config | KEEP | tla job |
| `docs/liturgy/direction-intent.json` | Direction intent | KEEP | liturgy |
| `docs/liturgy/direction-graph.snapshot.json` | Direction snapshot | KEEP | liturgy |
| `docs/liturgy/flow-intent.json` | Old flow intent | MAYBE | follows `#all` / `flow.ts` |
| `docs/liturgy/flow-graph.snapshot.json` | Old flow snapshot | MAYBE | same |
| `docs/liturgy/results-intent.json` | results-machine intent | MAYBE | follows `results-machine.ts` |
| `docs/liturgy/results-graph.snapshot.json` | results-machine snapshot | MAYBE | same |
| `docs/si-workflow.md` | How to run liturgy and the SI harness | KEEP | ACP / liturgy operator notes |
| `.mcp.json` | Project MCP points at SI harness | KEEP | ACP wiring |
| `.grok/config.toml` | Same harness | KEEP | ACP wiring |
| `.agents/mcp_config.json` | Same harness | KEEP | ACP wiring |

## Dependencies (`apps/web/package.json`)

knip (`npx --yes knip --workspace apps/web`) reported unused files `public/legal.css` (false: privacy HTML) and `scripts/generate-llms.ts` (ARCHIVE). It reported no unused dependencies.

| Package | Verdict | Reason |
|---|---|---|
| `react`, `react-dom` | KEEP | UI |
| `xstate` | KEEP | Direction machine; also old flow |
| `@w3c/webmcp-polyfill` | KEEP | MUST KEEP WebMCP |
| `webmcp-types` | KEEP | `webmcp.ts` types; polyfill chunk rule |
| `class-variance-authority`, `clsx`, `tailwind-merge` | KEEP | UI primitives |
| `@ui-sdk/core`, `@ui-sdk/react` | MAYBE | Only `sdk-path.tsx`. Open question: keep the flagged UI SDK path? |
| `@axe-core/playwright`, `@playwright/test` | KEEP | E2E / axe |
| `@tailwindcss/vite`, `tailwindcss` | KEEP | CSS build; depcheck unused `tailwindcss` is wrong |
| `@types/node`, `@types/react`, `@types/react-dom` | KEEP | typecheck |
| `@vitejs/plugin-react`, `vite`, `typescript` | KEEP | build |
| `@xstate/graph` | MAYBE | `tests/flow-model.ts` and liturgy export. KEEP while liturgy stays |

## Shared repo scripts

Desktop/Tauri scripts stay KEEP for this web cleanup even when they do not serve the public site. Unused ones are ARCHIVE above.

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `scripts/liturgy-guard.sh`, `liturgy-guard-liturgy.sh`, `liturgy-node.sh`, `liturgy-snapshot.sh` | Liturgy CI and snapshot | KEEP | light check + liturgy |
| `scripts/ci-check-light.sh`, `ci-check.sh`, `ci-paths-changed.sh` | CI check jobs | KEEP | CI |
| `scripts/ci-complexity.sh`, `ensure-lizard.sh`, `test-ensure-lizard.sh` | Complexity CI | KEEP | CI complexity job |
| `scripts/area-map.mjs`, `area-map-graph.mjs`, `area-map-stable.mjs`, `area-map-stable.test.mjs`, `area-map.verify.mjs` | Area map CI | KEEP | fitness job |
| `scripts/ci-area-data.mjs` | Data check CI | KEEP | fitness job |
| `scripts/ci-area-nightly.mjs`, `ci-area-nightly.verify.mjs` | Nightly receipt | KEEP | `run-verify.mjs` runs `scripts/*.verify.mjs` |
| `scripts/run-verify.mjs` | Domain verify | KEEP | light check |
| `scripts/web-preview-bundle.verify.mjs` | Desktop preview bundle verify | KEEP | picked up by `run-verify.mjs` |
| `scripts/seed-testdata-for-ci.sh` | Rust CI fixtures | KEEP | release check / CRAP job; desktop/Tauri, out of web deletion |
| `scripts/gate.sh` | Local full check script named in root `package.json` | KEEP | desktop/Tauri local check; out of web deletion |
| `scripts/cut-release.sh` | Release helper | KEEP | release workflow notes |
| `scripts/backup-db.sh`, `export-pipeline.mjs`, `load-pipeline-config.mjs`, `pulse-export.mjs`, `pulse-import.mjs` | Desktop operator DB/pipeline | KEEP | desktop; out of web deletion |
| `scripts/generate-firm-list.mjs`, `qa-platsbanken-freshness.sh` | Desktop hunt | KEEP | desktop |
| `scripts/fit-calibration.mjs`, `qualify-hillclimb.mjs` | Desktop fit/qualify reports | KEEP | desktop |
| `scripts/install-kanithanj-cv.sh`, `pull-cvdata.sh`, `test-cv-sot.sh` | CV install / SoT guard | KEEP | desktop CV; `test-cv-sot.sh` is documented |
| `scripts/seed-operator-config.sh`, `sync-pack-artifacts.py`, `prune-public-projects.mjs` | Operator packs / public projects | KEEP | desktop |
| `scripts/sync-agent-skills.sh` | Skill sync | KEEP | agent setup |
| `dx/crap_report.py` | CRAP report | KEEP | CI crap_report job; Tauri coverage |

## CI workflow steps

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `.github/workflows/v0-verify.yml` core job | Core typecheck/tests/speed | KEEP | matcher used by the public site |
| `.github/workflows/v0-verify.yml` tla job | TLA+ models | KEEP | ApplyLedger and RefreshSwap stay; WebTraps MAYBE with `#all` |
| `.github/workflows/v0-verify.yml` web job | Web build, leak check, unit, Playwright, lighthouse, deploy-build | KEEP | public site checks |
| `.github/workflows/ci.yml` fitness | Privacy, secrets, area map, data | KEEP | privacy scans |
| `.github/workflows/ci.yml` go-live | Public preview exposure | KEEP | go-live check |
| `.github/workflows/ci.yml` web-preview | Desktop `build:web` + preview privacy + leak | KEEP | privacy / leak; desktop preview, not `apps/web` |
| `.github/workflows/ci.yml` check | Light or release check | KEEP | CI |
| `.github/workflows/ci.yml` complexity | Lizard | KEEP | CI |
| `.github/workflows/ci.yml` crap_report | Coverage report | KEEP | release_build only; Tauri |
| `.github/workflows/release.yml` | Desktop binary release | KEEP | desktop; out of web deletion |
| `.github/workflows/typst-cv.yml` | CV renderer tests | KEEP | desktop CV; out of web deletion |

## Docs

| Path | What it does | Verdict | Reason |
|---|---|---|---|
| `docs/COMPARE.md` | Source for `/compare` | KEEP | compare check reads it |
| `docs/v0-eval-report.md` | v0 eval table | MAYBE | Several real-pool rows still say “pending reviewer run”; Playwright counts describe the old 7-test web suite. Open question: refresh or archive? SHA `82ece3e2283a04744fc1e8f1f52efbd6a95da956` |
| `docs/visualizer-runs/` | Builder run reports and screenshots (184 files, 36,488 lines) | MAYBE | Not on the job-seeker flow. Open question: keep as evidence, or move out of `docs/`? Last commit `69947d9c4b466fe3ff284367c7a285157f29000d` |
| `apps/web/README.md` sections on `#all` form, WebTraps, UI SDK rebuild | Builder notes mixed with deploy notes | MAYBE | Deploy/SW/privacy sections stay. Form/TLA sections follow the `#all` decision |

## Builder-facing copy on user screens

| Where | Copy | Verdict | Reason |
|---|---|---|---|
| `/compare` | Harness, SI model, private-engine, Visualizer planned surfaces | MAYBE | User-facing page with builder status. See `compare-copy.ts` |
| Direction ask | “Show all options” → `#all` | MAYBE | Sends the seeker to the older form |
| `privacy.html` | “not even in local storage” | MAYBE | Conflicts with opt-in tracking |

## Commands used

```text
git fetch origin main && git pull origin main
# traced index.html, main.tsx, App.tsx, results-screen.tsx
rg imports under apps/web
pnpm --filter @kanithanj/web build
# entry 391285 B; duplicate flow/stage/person-confirm retry chunks; two source-gaps modules
npx --yes knip --workspace apps/web
# unused files: public/legal.css (false), scripts/generate-llms.ts
npx --yes depcheck apps/web
# unused devDependencies: tailwindcss (false; @import in index.css)
rg for direction-local, LayoutPopover, generate-llms, flow-mutants, source-gap-mutants, web-preview-smoke, test-pull-cvdata.sh
git log -1 --format=%H -- <archive-path>
```

Phase B deletions wait for two reviewer sign-offs on this list.
