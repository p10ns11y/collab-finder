#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-node.sh apps/web/scripts/liturgy-export-graph.ts flow --out docs/liturgy/flow-graph.snapshot.json
bash scripts/liturgy-node.sh apps/web/scripts/liturgy-export-graph.ts results --out docs/liturgy/results-graph.snapshot.json
bash scripts/liturgy-node.sh apps/web/scripts/liturgy-export-graph.ts direction --out docs/liturgy/direction-graph.snapshot.json
