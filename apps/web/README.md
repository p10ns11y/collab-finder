# kanithanj.ai web (v0)

```mermaid
flowchart LR
  T[tokens.json] --> C[tokens.css]
  P[POOL_PATH or synthetic fixture] --> S{parsePool + PII scan}
  S -- findings > 0 --> X[abort build]
  S -- clean --> J[public/pool.json + shards]
  J --> B[vite build] --> D[dist + sw.js precache]
  D --> L[local and CI]
  V[Vercel deploy-build] --> R{official project or this repo?}
  R -- yes --> U[download public pool]
  R -- no --> P
  U --> S
  D --> H[Vercel production or preview]
  subgraph Browser
    D --> M[match in core] --> G[fits now / step toward goal / stretch]
  end
```

| command | does |
|---|---|
| `npm run build` | tokens, pool scan, typecheck, build with the synthetic fixture unless `POOL_PATH` is set |
| `POOL_PATH=… npm run build` | same with a local pool, never committed |
| `node scripts/deploy-build.ts` | deployment build: synthetic locally and in CI; real public pool on the official Vercel project |
| `node scripts/deploy-build.ts --published-pool` | download the public pool and run every real-pool check |
| `npx playwright test` | 0 requests carry the description, trap states, offline, 30 abuse inputs, axe |
| `STAGE_DIR=… bash scripts/stage-deploy.sh` | emergency upload: build, run the output checks, write a deploy manifest |

## Deployment

Vercel builds `apps/web` on every merge to `main` and deploys that branch to production at https://kanithanj-ai.vercel.app. Other branches build as previews. The Vercel build needs no secrets. Official production and preview builds download the public pool named in `apps/web/pool-source.json`. Forks and other Vercel projects use the synthetic fixture in the repo. A local run or GitHub Actions uses the synthetic fixture unless `--published-pool` is passed.

`node scripts/deploy-build.ts` is the deployment build. It fails, and Vercel keeps the previous production deployment, when any of these checks fail: the input privacy scan, the TypeScript check, the Vite build, the output pool privacy scan, a mismatch between the input and output scan reports, the fixture and private-content leak check, an entry larger than 396,015 bytes, or unexpected files in `dist`. Real-pool builds also fail when the download, version, row count, or SHA-256 does not match `apps/web/pool-source.json`. The real pool and evaluation data stay outside Git.

`STAGE_DIR=… bash scripts/stage-deploy.sh` is only for an emergency upload. It builds, runs the same output checks, and writes a static directory whose `vercel.json` keeps the hosting headers and rewrites without the Vercel build commands.

To refresh the pool:

1. Export and scan the new cleaned pool outside the repository. It must have zero privacy findings.
2. Upload the combined public pool as a new immutable object to a public Vercel Blob store, within the free Hobby allowance. Do not upload raw or personal data.
3. Open a PR that changes only `apps/web/pool-source.json` to the new public URL, version, row count, and canonical SHA-256. Merging it deploys the new pool after the same checks.
4. After the new deployment is live, later deployments continue to read that Blob object. Keep it available, and delete an old object only when no deployment that may need it, including a rollback target, refers to it, unless an immediate listing removal requires deleting it.

To roll back, promote the previous deployment in Vercel. If the rolled-back code uses different pool metadata, revert the corresponding Git change before the next automatic deployment.

The production service worker waits after install until the open page asks it to take over, then calls `skipWaiting` and `clients.claim`, and deletes every cache except the current one. Activate only claims clients and clears old caches, so the worker can reach `activated`. After that it asks each open window for its build id. A window is navigated once onto the new build only when it answers unsaved false and a different build id. A window that does not answer is left alone, so a page from the previous build can show its own Refresh notice or reload if untouched. A late unsaved reply still cancels navigation. A window already on the current build is left alone. A window with unsaved typed input keeps the page and shows the Refresh notice once. Navigations go to the network first and use the cached HTML only when the network fails, so a returning visitor gets the new build. Hashed static assets stay cache-first. `/sw.js` is served with `Cache-Control: no-cache`. If a new worker takes control before the visitor interacts, the page reloads once after the worker is activated. After a pointer, key or input, a bottom notice reads "New version available" with a Refresh button and waits.

## What the checks prove

```mermaid
flowchart LR
  F[form change] -->|Edit| I[idle]
  W[widen filters] -->|rerun| M[matching]
  M -->|Finish| S[shown verdict]
  S -.ShownMatchesForm.- F
```

- `spec/tla/WebTraps.tla` models every form field (description, goal, companies or interests you like, regions, work mode, product companies only) as one `Edit` step that clears the shown verdict, and widening (any region, any work mode, include agencies) as an immediate rerun. The likes box is its own variable: personal details in it stop the match like in the description, and `LikesOnlyReorder` checks it never changes which verdict is shown. TLC checks `ShownMatchesForm`: a shown verdict always belongs to the current form, likes included. `check/contract.test.ts` fails if the `View` kinds in `App.tsx` drift from the spec's `Ready` set or if a field stops resetting the view.
- `NoDescriptionInRequests` in the spec only restates that the model has no request carrying text. The privacy claim rests on the Playwright test that records every request and finds 0 carrying the description or goal.
- `check/contract.test.ts` also pins the CSP and security headers in `vercel.json` and checks the built page has no inline script, style or handler the CSP would block.

## How results are ordered

- Each group is ordered by certainty tier first (place confirmed and level fits, then one level up or unknown status, then place not confirmed), then by the shown score, which is rounded down to a 5-point bucket so it explains the order. A company named in the likes box adds a fixed 15 points, once, and changes no group. Inside a bucket, a title that names one of the profile's skills comes first (never a title listing two or more skills), then a title naming more of the profile's role focus (frontend, backend, ML, infrastructure and similar, counted up to two). Remaining ties break on lexical relevance: BM25 between the description plus goal tokens and each row's title plus role tags, after a small stop-word and synonym table. Each distinct profile token counts once per row, and titles that are mostly a skill list are damped. The query drops place words (countries, cities, `us`, `uk`), because places count only through the place boost, and reads Go as the language `golang` on both sides when it is capitalized (except a sentence-opening verb such as "Go further"), in a skills context ("years of go", "python and go", "go developer") or a title token such as "(Go)" or "- Go". Lowercase verb uses stay filler. Some synonyms are lossy on purpose: `sql` maps to `postgres`, so MySQL and SQL Server profiles get Postgres matches; `ui` and `ux` map to `frontend`; `react native` maps to `react mobile`. Corpus statistics are computed inside the core once per loaded pool object and cannot be passed in from outside, so a match on the real pool takes under 150 ms in the browser.
- A role one level above yours loses a fixed step of relevance. A city or country you name adds a small boost.
- Rows collapse into one, across all groups and kept in the best group, only when the title differs by location parts alone, such as `, Rome`, ` - Berlin`, `(London)` or `| Sweden | Remote`.
- Mobile-titled rows for a profile without mobile terms stay in stretch, never in its top 10 while other stretch rows remain. Rows with no other overlap sit at the bottom.
- The goal signals `frontier AI labs` and `product teams` are understood but match titles only, and few titles name them (9 and 1 in the v0 pool). They become company-level signals in v1.

## Page tools (WebMCP)

The official `@w3c/webmcp-polyfill` is loaded after first paint, and only when a native `document.modelContext` or `navigator.modelContext` is missing. The current form is annotated with `toolname="find_roles_form"` (no `toolautosubmit`), a distinct name so it does not collide with the `find_roles` tool, which stays available on the home page. The same page also registers `find_roles`, `tailor_cv` and `show_apply_pack` through `registerTool`, because the polyfill does not yet implement declarative forms. All three stay in the tab and are read-only: they do not apply or send. If a call asks to apply or send, a person must confirm in the page, and the page still does not apply or send. Rebuilding the live surfaces with UI SDK components is a later step.

## Connector contract

The connector registry is empty by default. A connector is read-only: `writes` must be an empty list, and a connector with missing or non-empty writes is refused. A request carries the person's input only after that connector is connected and the person chooses to send it. A connector can never submit, send, pay or sign.
