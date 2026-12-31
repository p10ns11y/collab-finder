#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-layer.sh tests/tdd
bash scripts/liturgy-node.sh --import ./scripts/liturgy-register.mjs --test tests/tdd/*.test.ts
