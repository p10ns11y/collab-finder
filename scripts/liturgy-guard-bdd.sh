#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
bash scripts/liturgy-layer.sh tests/bdd
pnpm --filter @kanithanj/web build
(
  cd apps/web
  npx playwright test --config playwright.bdd.config.ts
)
