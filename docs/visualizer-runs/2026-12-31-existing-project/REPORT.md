# Existing Project Report: `p10ns11y/collab-finder` (`kanithanj.ai`)

## Baseline (Recorded Before Visualizer Touched It)

- **Repository:** `p10ns11y/collab-finder` (public; cloned into a disposable folder outside this repository; never pushed to; zero source code or private data copied into this PR)
- **`main` HEAD:** `9bc8314c6d700ddb878f92ad5b9998893f9eaf76` (`Add /compare page (#152)`)
- **Open PRs:** 1 open PR — `#149` (`ci: pin tla2tools to commit bc1b506`, branch `ci/tla2tools-stable-pin`)
- **Build & Test Status:**
  - `pnpm install --frozen-lockfile`: pass
  - `pnpm run build` (`@kanithanj/desktop`): pass (`2.73s`)
  - `pnpm run type-check` (`tsc -b`): pass
  - `pnpm --filter @kanithanj/web build`: pass (`2.51s`)
  - `pnpm --filter @kanithanj/core test`: `199/199` pass
- **Runtime Status:** `pnpm run dev` boots Vite cleanly on loopback port `5173` with `0` console errors, `0` page errors, and `0 px` horizontal overflow at `390x844`. In browser preview mode it shows the calm offline web preview chrome with zero personal or private operator data.

### Baseline Screenshots (`1280x800` & `390x844`)

| Desktop (`1280x800`)                                       | Mobile (`390x844`)                                      |
| ---------------------------------------------------------- | ------------------------------------------------------- |
| ![Baseline desktop](screenshots/baseline-1280.png) | ![Baseline mobile](screenshots/baseline-mobile-390.png) |

---

## Opening `collab-finder` in Visualizer (`Open folder`)

Opening the disposable checkout through **Open folder** entered the same staged journey (`Understanding -> Shaping -> Building -> Running`) without falling back to the legacy board and without writing unsolicited `artifacts/` inside the repository (`noArtifactsInFolder: true`).

### Small Fixes Required in Visualizer so Real Monorepos Work Cleanly

1. **Breadth-first monorepo scanning (`packages/runner/src/journey.ts`):** `readCodebaseContext` previously used depth-first alphabetical traversal capped at 120 files, which filled inside `apps/desktop/` before reaching root `package.json`, `README.md`, `apps/web/`, `packages/core/`, or `src-tauri/`. Switching to breadth-first traversal with per-directory fairness and sensitive-path exclusions let SI inspect all four workspaces accurately.
2. **Deep-file tool edit tracking (`packages/runner/src/journey.ts`):** `runFolderEditTurn` previously detected file edits by diffing a 60-file workspace snapshot, which would miss edits to deeply nested files in large monorepos. Tracking `onToolCall` edit/write targets inside `SandboxBoundary` fixed change detection and rewind snapshots.
3. **IPv4 loopback URL preservation (`packages/runner/src/journey.ts`):** When Vite binds `127.0.0.1:5173`, keeping `127.0.0.1` instead of rewriting to `localhost` avoided IPv6/IPv4 loopback mismatch on Linux.
4. **Live desktop/mobile verification on folder edits (`packages/runner/src/journey.ts`):** After restarting `pnpm run dev`, Visualizer now verifies edited folders in headless Chromium at `1280x800` and `390x844` (storing verification artifacts in the runner's isolated artifact folder, never inside the opened repo).

### Visualizer Staged Journey on `collab-finder`

- **Open folder -> Running:** `100.2s` (`2` read-only SI turns + `pnpm run dev` startup)
- **Grounded `archify-lite` Architecture (`editorial`, 5 nodes):** Mapped `apps/web/src/App.tsx`, `apps/web/public/pool.json`, `apps/desktop/src/main.tsx`, `packages/core/package.json`, and `src-tauri/src/lib.rs`.
- **Change Request Applied via Visualizer:** `164.9s` (`1` SI edit turn across `81` sandboxed tool calls + `pnpm run type-check` + `pnpm run dev` restart + live Chromium `1280x800` & `390x844` verification).
- **Live Verification Verdict:** `passed: true`, `0` console errors, `0` page errors, `0 px` desktop overflow, `0 px` mobile overflow, `4/4` interactions passed, and staged roles survive page reloads (`localStorage`).

### Visualizer Screenshots & SI-Emitted Architecture

![Collab Finder Understanding in Visualizer](screenshots/stage-2-understanding-1280.png)

![Collab Finder Shaping in Visualizer](screenshots/stage-3-shaping-1280.png)

![Collab Finder Architecture SVG](diagrams/architecture.svg)

![Collab Finder Running Edited in Visualizer](screenshots/stage-5-running-edited-1280.png)
