#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-node.sh --import ./scripts/liturgy-register.mjs scripts/liturgy-coverage.mjs
