#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
dir="$1"
shift
if [[ ! -d "$dir" ]] || [[ -z "$(find "$dir" -type f \( -name '*.mjs' -o -name '*.js' -o -name '*.ts' -o -name '*.spec.ts' \) | head -n 1)" ]]; then
  echo "missing tests in $dir" >&2
  exit 1
fi
