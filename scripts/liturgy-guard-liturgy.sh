#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-node.sh apps/web/scripts/liturgy-check.ts
