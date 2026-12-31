# Slice 0 — Step 1 merge of `origin/main` into `identity/kanithanj-ai` (31 Dec 2026)

- **Branch:** `identity/kanithanj-ai` (PR `#165`)
- **Starting head (`HEAD`):** `2bf2a211e550ae2877577adeec31f70f68fde386` (`2bf2a21`)
- **Merged ref (`origin/main`):** `560b6b5` (includes `#166`, `#167`, `#168`, `#170`)

## Git merge conflicts resolved

1. **`apps/web/index.html`**
   - **Conflict:** `HEAD` (`#165`) updated `<meta name="theme-color" content="#F8FAFC" />` (cool porcelain light canvas); `origin/main` kept `#f3ede4` and added `<meta name="kanithanj-build" content="" />` for the service-worker build stamp.
   - **Resolution:** Kept `#165`'s `<meta name="theme-color" content="#F8FAFC" />` alongside `origin/main`'s `<meta name="kanithanj-build" content="" />`.

2. **`apps/web/src/index.css`**
   - **Conflict:** `HEAD` (`#165`) replaced the old teal `#0f5c50` outline on `form:tool-form-active` with `var(--color-accent)` and removed old `@keyframes rise` / `--color-text-on-accent`; `origin/main` kept the old `#0f5c50` rule and appended `.sw-refresh` banner styles for `#166` using `animation: rise` and `color: var(--color-text-on-accent)`.
   - **Resolution:** Kept `#165`'s `form:tool-form-active` rule (`var(--color-accent)`, dropping the old `#0f5c50` teal rule), kept `origin/main`'s `.sw-refresh` rules, and mapped `.sw-refresh` onto `#165`'s existing tokens and motion (`animation: settle-direction var(--dur-base) var(--ease-out) both`, `color: var(--color-raised)` on `var(--color-accent)`, preserving `@media (prefers-reduced-motion: reduce)`).

## Post-merge fallout resolved

3. **`apps/web/scripts/deploy-build.ts` and `apps/web/check/deploy-build.test.ts`**
   - **Issue:** `node apps/web/scripts/deploy-build.ts` failed at `output contents` (`checkOutputContents`) because `origin/main` only permitted `.js` and `.css` under `dist/assets/`, whereas `#165` bundles self-hosted Fontsource `.woff2` font files in `dist/assets/`.
   - **Resolution:** Updated `checkOutputContents` in `apps/web/scripts/deploy-build.ts` to also permit `.woff2` under `assets/` (`rel.endsWith('.js') || rel.endsWith('.css') || rel.endsWith('.woff2')`) while continuing to reject unexpected files (`.map`, `pool-scan.json`, `vercel.json`, arbitrary top-level files). Added a `.woff2` coverage check to `apps/web/check/deploy-build.test.ts`.

## Preserved `origin/main` deploy and service-worker path

- `apps/web/scripts/deploy-build.ts` (with `.woff2` asset allowance)
- `apps/web/pool-source.json`
- `apps/web/src/sw-update.ts`
- `apps/web/sw.template.js`
- `apps/web/check/deploy-build.test.ts`, `apps/web/check/sw.test.ts`, `apps/web/check/sw-update.test.ts`, `apps/web/tests/sw-update.spec.ts`
- `.github/workflows/v0-verify.yml` (`deployment build with synthetic data` step)
- `apps/web/vercel.json` (`framework`, `installCommand`, `buildCommand`, `outputDirectory`, `cleanUrls`)

## Pre-commit verification

- `pnpm --filter @kanithanj/core typecheck` & `pnpm --filter @kanithanj/core test`: pass (`205/205`)
- `pnpm --filter @kanithanj/web build` & `pnpm type-check`: pass (`386` modules, entry `/assets/index-RutOavAb.js` `391,855 B < 396,015 B`)
- `apps/web` unit tests (`node --test check/*.test.ts`): pass (`127/127`)
- `apps/web` deploy build (`node scripts/deploy-build.ts` with Vercel vars unset): pass (`pool sha256 83401e9bea052a1dbc7167c07acf9d6932034d5b3cb34f75311ddd30f44e25a9`)
- Client leak check (`node scripts/ci-client-leak.mjs apps/web/dist`): pass
- Playwright Chromium suite (`npx playwright test --project=chromium`): pass (`99/99`, `49.2 s`)

## Merge commit

- **Commit SHA:** `f2e1e2953fd11e65baf041deee70c77cd04b029b` (`f2e1e29`), pushed to `origin/identity/kanithanj-ai`.
