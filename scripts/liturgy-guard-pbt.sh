#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-layer.sh tests/pbt
bash scripts/liturgy-node.sh --import ./scripts/liturgy-register.mjs --test tests/pbt/*.test.ts
(
  cd packages/core
  node --test test/properties.test.ts
)
