# Visualizer existing-project run, 31 Dec 2026

## Why this exists

This folder lets a reader compare the quality of Visualizer's artifacts with the quality of the result. Without both side by side, it is hard to tell whether a good artifact led to a good change.

## The run

The agy agent on laptop-1 drove this run as part of [Visualizer PR #281](https://github.com/p10ns11y/visualizer/pull/281). Visualizer and the direct comparison both used the `opencode` harness with `opencode/iceman-free`.

The baseline was collab-finder `main` at `9bc8314c6d700ddb878f92ad5b9998893f9eaf76`. Visualizer opened a disposable checkout through **Open folder** and reached Running in 100.2 s.

Visualizer and the direct harness then received the same change request:

> `On the Discover screen, add a Quick Intake card above the opportunity empty state where you can enter a role title or URL, choose a priority (High, Normal, Watch), and click Stage Role to add it to a local staged-roles list with remove buttons so the browser preview is immediately useful offline, keeping desktop 1280px and mobile 390px clean with zero horizontal overflow.`

The Visualizer change took 164.9 s and made 81 sandboxed tool calls. Verification passed: 4/4 interactions, no console or page errors, and no horizontal overflow at 1280 px or 390 px. Staged roles survived a page reload. The direct change took 170.2 s, and its staged roles did not survive a reload.

## Included

| File | Contents |
| --- | --- |
| [REPORT.md](REPORT.md) | Baseline, Visualizer fixes, timings and verification. |
| [diagrams/architecture.svg](diagrams/architecture.svg) | Five-node architecture diagram from the Shaping stage. |
| [screenshots/](screenshots/) | Four Visualizer stage screenshots, plus the baseline and edited app at 1280 px and 390 px. |
| [comparison/REPORT.md](comparison/REPORT.md) | Direct harness compared with Visualizer on the same change request. |
| [comparison/screenshots/](comparison/screenshots/) | Direct harness result at 1280 px and 390 px. |
| [benchmark-summary.json](benchmark-summary.json) | Timings for each turn and verification results. |
| [run-visualizer-benchmarks.mjs](run-visualizer-benchmarks.mjs) | The script that drove the run from the Visualizer repository. It also contains a separate benchmark for a building-plan app. |

The comparison report and `benchmark-summary.json` originally included a separate building-plan app. Those parts were removed here.

Three archived desktop screenshots were renamed by removing `-desktop` from their filenames. The scan mistook those names for host names. The script keeps the original output names.

## Missing

- The journey folder, which held the briefs, plans, design candidates and run records, was in a temporary folder on laptop-1. That folder has since been cleared. The data could not be collected.
- The code result, as a diff or a branch, was also in a temporary folder on laptop-1 that has since been cleared. It could not be collected. [The edited Running screenshot](screenshots/stage-5-running-edited-1280.png) shows that Visualizer reported an update to `apps/desktop/src/view/screens/discover-screen.tsx`. This does not show the full set of changed files.
- The raw harness transcript is not included because it may contain local paths and credentials.

Nothing in this folder reconstructs the missing files. The script created its Visualizer data folder with `mkdtempSync` under the system temporary directory. It deleted that folder when it finished. A rerun with a persistent Visualizer data folder (`VISUALIZER_DATA_DIR`) would capture the journey data. The rerun must also save the code diff before it clears the checkout.

## Artifacts and results

This table pairs artifacts with results. A pair shows sequence or context. The missing journey records prevent a stronger claim about cause.

| Artifact | Result it led to |
| --- | --- |
| Baseline app: [1280 px](screenshots/baseline-1280.png), [390 px](screenshots/baseline-mobile-390.png) | Starting point before the change. Compare with the edited app below. |
| [Stage 2: Understanding](screenshots/stage-2-understanding-1280.png) | Visualizer described the four workspaces and planned its path. Next came the [Shaping stage](screenshots/stage-3-shaping-1280.png). |
| [Stage 3: Shaping](screenshots/stage-3-shaping-1280.png) | Edited app with Quick Intake: [1280 px](screenshots/app-edited-1280.png), [390 px](screenshots/app-edited-mobile-390.png). The architecture was sent as context for the edit. |
| [Architecture diagram](diagrams/architecture.svg) | Verification recorded in [REPORT.md](REPORT.md). Visualizer mapped five files and later passed its browser checks. |
| [Stage 5: Running, baseline](screenshots/stage-5-running-baseline-1280.png) | Visualizer reported that the app was running, but the preview area in this screenshot is blank. The change request was sent after this stage. |
| [Stage 5: Running, edited](screenshots/stage-5-running-edited-1280.png) | Quick Intake card inside Visualizer, followed by the standalone [edited app screenshots](screenshots/app-edited-1280.png). |
| [Run report](REPORT.md) | Recorded verification: 4/4 interactions passed and staged roles survived a reload. |
| Timings | [benchmark-summary.json](benchmark-summary.json): 30.6 s for Understanding, 63.0 s for Shaping and 157.9 s for the edit turn. |
| [Comparison report](comparison/REPORT.md) | Direct result: [1280 px](comparison/screenshots/collab-direct-1280.png), [390 px](comparison/screenshots/collab-direct-mobile-390.png). Compare with the Visualizer edited app. |
| [Benchmark script](run-visualizer-benchmarks.mjs) | The stage screenshots, architecture diagram, edited app screenshots and timings. |

## Scoring

Score each artifact and each result from 1 (poor) to 5 (excellent). No scores have been entered.

1. Read the artifact.
   Why: judging the artifact first keeps the result from changing your view of it.
2. Compare the artifact with its result.
   Why: a clear diagram or plan is useful only if it helps produce the requested change.
3. Enter both scores in the table.
   Why: separate scores show where artifact quality and result quality differ.
4. Write notes about any mismatch.
   Why: the notes explain what to change in the next run.

| Artifact | Artifact quality (1-5) | Result it led to | Result quality (1-5) | Notes |
| --- | --- | --- | --- | --- |
| | | | | |
| | | | | |
| | | | | |
| | | | | |
| | | | | |

**Done when:** every artifact under review and its result have a score, and each mismatch has a note.
