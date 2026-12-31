#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if [[ ! -f docs/invariants.md ]]; then
  echo "missing docs/invariants.md" >&2
  exit 1
fi
if [[ ! -s docs/invariants.md ]]; then
  echo "empty docs/invariants.md" >&2
  exit 1
fi
bash scripts/liturgy-node.sh scripts/liturgy-formal.mjs
