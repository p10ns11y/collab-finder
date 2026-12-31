#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if node --experimental-strip-types --disable-warning=ExperimentalWarning -e 'process.exit(0)' >/dev/null 2>&1; then
  exec node --experimental-strip-types --disable-warning=ExperimentalWarning "$@"
fi
exec node "$@"
