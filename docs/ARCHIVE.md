# Archive ledger, part 1

Removed paths from `main` `11dd245`. Restore a file with `git show <sha>:<path>`.
PR #169 restore SHAs were reused where the rows match.

| path | reason | restore SHA |
|---|---|---|
| `apps/web/src/compare.tsx` | Compare page is off the one journey. | `383e1740e2940eb99c3c4e876511268ec64f5896` |
| `apps/web/src/compare-copy.ts` | Compare page copy. | `cdb56bc761976023b1fd6cf64741337a2dcbcb8c` |
| `apps/web/src/main.tsx` | partial: removed the `/compare` branch and lazy compare import. | `f835b78dd76ec234d772e5389b48dba0bf880df0` |
| `apps/web/src/App.tsx` | partial: removed the header and footer “Compare with career-ops” links. | `3ab6ee5f1c97d21ea0b4057a954151084e118c30` |
| `apps/web/vercel.json` | partial: removed the `/compare` rewrite. | `377b091333aad47e2c14526633f97daab8d5198b` |
| `apps/web/check/compare.test.ts` | Compare page check. | `90a4ef2409524682c79fbe03fdcfba5ba05ad704` |
| `apps/web/tests/compare.spec.ts` | Compare page browser test. | `9bc8314c6d700ddb878f92ad5b9998893f9eaf76` |
| `docs/COMPARE.md` | Compare page document. | `cdb56bc761976023b1fd6cf64741337a2dcbcb8c` |
| `README.md` | partial: removed the compare sentence and the `docs/COMPARE.md` docs row. | `377b091333aad47e2c14526633f97daab8d5198b` |
| `apps/web/src/direction-move-card.tsx` | partial: removed the “Scoring details” block and `pointsText`. | `3ab6ee5f1c97d21ea0b4057a954151084e118c30` |
| `apps/web/tests/results.spec.ts` | partial: removed the scoring-details assertions. | `5b58c7dd39b830ea647e90bfff9002774066f613` |
| `apps/web/tests/web.spec.ts` | partial: removed the scoring-details assertions in the root reveal case. | `293d836252be3abd4343d9c47dc1335ab9aac398` |
| `apps/web/src/results-machine.ts` | Unused by the live screen. | `8189ecf405ce3b67612cbdc4bd1ab46bb3af0471` |
| `apps/web/check/results-liturgy.test.ts` | Results machine check. | `1f453248f290258d63efd189115bc644f62ce56a` |
| `docs/liturgy/results-graph.snapshot.json` | Results machine snapshot. | `9031358647a9a4b2b4523a36c5dcd3b35382b3b7` |
| `docs/liturgy/results-intent.json` | Results machine intent. | `9031358647a9a4b2b4523a36c5dcd3b35382b3b7` |
| `apps/web/scripts/liturgy-check.ts` | partial: dropped the results case. | `5b58c7dd39b830ea647e90bfff9002774066f613` |
| `apps/web/scripts/liturgy-export-graph.ts` | partial: dropped the results graph export. | `1f453248f290258d63efd189115bc644f62ce56a` |
| `apps/web/check/liturgy.test.ts` | partial: dropped the results graph assertion. | `1f453248f290258d63efd189115bc644f62ce56a` |
| `apps/web/harness/si-session.ts` | partial: dropped the results machine path. | `3ab6ee5f1c97d21ea0b4057a954151084e118c30` |
| `apps/web/src/direction-local.ts` | No live importer. | `4c6af0f942575ef22692ea47dbc9b87f6af41842` |
| `apps/web/check/connector-registry.test.ts` | partial: dropped the `direction-local.ts` cases. | `c6659d06c931030ecf325e3f8e92e263a27b65be` |
| `apps/web/src/components/ui/popover.tsx` | Unused `LayoutPopover`. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `apps/web/src/lib/media.ts` | Used only by unused `FilterBar` and `LayoutPopover`. | `8189ecf405ce3b67612cbdc4bd1ab46bb3af0471` |
| `apps/web/src/ui/index.ts` | partial: removed the `LayoutPopover` export. | `8189ecf405ce3b67612cbdc4bd1ab46bb3af0471` |
| `apps/web/scripts/generate-llms.ts` | No caller. | `7075749a9ec41bf05e974c16dd567df5a0a27f6d` |
| `apps/web/scripts/flow-mutants.sh` | Manual script with no caller. | `739e219b862ecc1817aa4743530c0620da0f6a21` |
| `apps/web/scripts/source-gap-mutants.sh` | Manual script with no caller. | `e7c9fa3a9f85860f3b22afaf53d178e10149a76a` |
| `docs/screenshots/results-1280.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-1280-ask.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-1280-hidden.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-1280-role.png` | Older results screen screenshot. No kept doc linked it. | `52bbd7d3db606f868af4f78167eb099651219583` |
| `docs/screenshots/results-390.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-390-ask.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-390-hidden.png` | Older results screen screenshot. No kept doc linked it. | `dbf6d8653ac76aab8198ab262cd3ef17aeaace5c` |
| `docs/screenshots/results-390-role.png` | Older results screen screenshot. No kept doc linked it. | `52bbd7d3db606f868af4f78167eb099651219583` |
| `apps/web/src/ui/layout.tsx` | partial: `FilterBar` no longer imports `media.ts`. | `8189ecf405ce3b67612cbdc4bd1ab46bb3af0471` |
| `apps/web/vite.config.ts` | partial: dropped the `results-machine` chunk tag. | `82ece3e2283a04744fc1e8f1f52efbd6a95da956` |
| `apps/web/tests/direction-kd.spec.ts` | partial: dropped `/compare` from the light-scheme route list. | `c6659d06c931030ecf325e3f8e92e263a27b65be` |
| `docs/si-workflow.md` | partial: dropped `docs/liturgy/results-intent.json` from the Liturgy read list. | `1f453248f290258d63efd189115bc644f62ce56a` |
| `scripts/liturgy-snapshot.sh` | partial: dropped the results snapshot write. | `1f453248f290258d63efd189115bc644f62ce56a` |

## Part 2

Removed the leftover matcher that sat behind `/?all`. Restore a file with `git show <sha>:<path>`.

| path | reason | restore SHA |
|---|---|---|
| `apps/web/src/flow.ts` | Older matcher machine. Live page uses the direction machine. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/stage.tsx` | Older matcher results panel. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/source-gaps.tsx` | Older matcher source-gap panel. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/person-confirm.tsx` | Older matcher confirm pane. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/cards.tsx` | Older matcher cards and ProofProvider. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/breadth.ts` | Older matcher localStorage writer. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/sdk-path.tsx` | UI SDK path for the older form. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/ui-sdk-flag.ts` | Flag for the older UI SDK path. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/webmcp.ts` | Page tools that opened `/?all`. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/tool-catalog.ts` | Catalog for those page tools. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/regions.ts` | Region list used only by the older form and page tools. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/webmcp-attrs.d.ts` | Types for the retired page tools. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/person-confirm-retries.d.ts` | Types for the retired confirm pane. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/src/components/ui/card.tsx` | Unused after the older matcher cards left. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/check/flow.test.ts` | Older matcher check. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/check/app-confirm.test.ts` | Older matcher confirm check. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/tests/flow.spec.ts` | Older matcher browser tests. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `apps/web/tests/flow-model.ts` | Older matcher transition oracle. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `docs/liturgy/flow-graph.snapshot.json` | Older matcher liturgy snapshot. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
| `docs/liturgy/flow-intent.json` | Older matcher liturgy intent. | `ae7591e3803f2fd831118270afdb6cc3e6306b53` |
