# Direct Harness vs Visualizer Comparison (`opencode` / `opencode/iceman-free`)

Both tracks ran on `laptop-1` using the exact same harness (`opencode`) and model (`opencode/iceman-free`, zero marginal spend).

This copy keeps the parts that cover collab-finder. The separate building-plan app and its screenshots were removed.

## Track 2 — Existing Project (`p10ns11y/collab-finder`): Discover Quick Intake Change Request

**Change request:**

> `On the Discover screen, add a Quick Intake card above the opportunity empty state where you can enter a role title or URL, choose a priority (High, Normal, Watch), and click Stage Role to add it to a local staged-roles list with remove buttons so the browser preview is immediately useful offline, keeping desktop 1280px and mobile 390px clean with zero horizontal overflow.`

### Metrics & Outcomes

| Metric                                    | Direct (`opencode/iceman-free`)                                              | Visualizer (`opencode/iceman-free`)                                                                                                    |
| ----------------------------------------- | ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| **Change request time**                   | `170.2s`                                                                     | **`164.9s` (`5.3s` faster)** (+ `100.2s` one-time Open folder onboarding: understanding, `archify-lite` architecture, live dev server) |
| **Builds & runs**                         | Yes (`pnpm type-check` & `pnpm run build` pass; dev server started manually) | Yes (`pnpm type-check` pass, `pnpm run dev` restarted and verified automatically)                                                      |
| **Console / page errors**                 | `0` / `0`                                                                    | `0` / `0`                                                                                                                              |
| **Horizontal overflow (1280 / 390)**      | `0 px` / `0 px`                                                              | `0 px` / `0 px`                                                                                                                        |
| **Survives page reload (`localStorage`)** | **No** (`false`)                                                             | **Yes** (`true`)                                                                                                                       |
| **Visual & responsive craft**             | `offline` label floated mid-header on desktop; URL truncated on 390px mobile | Clean right-aligned `offline`, compact single-row desktop bar, colored `High`/`Watch` badges, full multi-line wrap on 390px mobile     |
| **Live browser verification**             | None                                                                         | Automatic `1280x800` & `390x844` Chromium verification (`4/4` interactions passed)                                                     |
| **Rollback & architecture context**       | None                                                                         | Grounded 5-node `archify-lite` SVG + one-click `Rewind to v1` file snapshot + sandboxed tool boundary                                  |

### Side-by-Side Screenshots — `collab-finder` Change Request

#### Desktop `1280x800`

| Direct (`opencode/iceman-free`)                                           | Visualizer (`opencode/iceman-free`)                                                         |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| ![Direct Collab Desktop 1280](screenshots/collab-direct-1280.png) | ![Visualizer Collab Desktop 1280](../screenshots/app-edited-1280.png) |

#### Mobile `390x844`

| Direct (`opencode/iceman-free`)                                       | Visualizer (`opencode/iceman-free`)                                                     |
| --------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| ![Direct Collab Mobile 390](screenshots/collab-direct-mobile-390.png) | ![Visualizer Collab Mobile 390](../screenshots/app-edited-mobile-390.png) |

---

## What Visualizer Sent Over ACP, What It Added, What It Lost, and What We Fixed

### ACP Traffic Breakdown

- **`collab-finder` Existing Project (3 ACP turns, `45,836` prompt chars total):**
  1. `folder-understanding` (`30.6s`, `39,978` chars, `0` tools): Breadth-first monorepo overview across all four workspaces.
  2. `folder-shaping` (`63.0s`, `2,279` chars, `0` tools): Cited 5-node `archify-lite` codebase architecture.
  3. `folder-edit` (`157.9s`, `3,579` chars, `81` tools): Focused change prompt with mapped architecture context, `localStorage` persistence guidance, and build/type-check requirement, followed by live Chromium verification.

### What Visualizer Added vs Lost

- **Added:** Cited `archify-lite` architecture diagrams; sandboxed per-call `allow_once` permissions with human consent outside the folder; native ACP desktop/mobile screenshot verification & revision loop; offline `localStorage` persistence and faster turn time on `collab-finder`; one-click `Rewind` checkpoints.
- **Lost (Tradeoff):** On the existing-folder edit, Visualizer was `5.3s` _faster_ than direct once the folder was opened (`164.9s` vs `170.2s`), with a `100.2s` one-time onboarding step when first opening the folder.

### Fixes Made in This Round so Visualizer Beats Direct

1. **Fixed monorepo codebase blindness (`packages/runner/src/journey.ts`):** Replaced depth-first 120-file scanning with breadth-first scanning + sensitive-path exclusion so real monorepos like `collab-finder` surface root manifests and every workspace package accurately.
2. **Fixed deep-file edit detection & added live browser verification for existing-folder edits (`packages/runner/src/journey.ts`):** Replaced the bloated 42 KB file dump on folder edits with a compact architecture-guided prompt, tracked tool-edited paths directly inside `SandboxBoundary`, added `localStorage` guidance, and added headless Chromium `1280x800`/`390x844` verification & revision.
3. **Hardened path redaction & added `acp-trace.json` (`packages/runner/src/journeySandbox.ts`, `packages/runner/src/journey.ts`):** Redacted leading-slash-free host paths and temp sandbox prefixes so every persisted trace and failure record stays leak-free.
