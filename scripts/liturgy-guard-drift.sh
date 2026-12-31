#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if [[ ! -d tests/mbt ]] || [[ ! -d tests/pbt ]]; then
  echo "missing tests/mbt or tests/pbt" >&2
  exit 1
fi
bash scripts/liturgy-layer.sh tests/mbt
bash scripts/liturgy-layer.sh tests/pbt
bash scripts/liturgy-layer.sh tests/bdd
bash scripts/liturgy-layer.sh tests/tdd
bash scripts/liturgy-node.sh --import ./scripts/liturgy-register.mjs scripts/liturgy-drift.mjs
