#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

canonical_layers=(bdd tdd mbt pbt mutate coverage crap formal rc drift)

is_canonical_layer() {
  local candidate="$1"
  local layer
  for layer in "${canonical_layers[@]}"; do
    if [[ "$layer" == "$candidate" ]]; then
      return 0
    fi
  done
  return 1
}

select_layers() {
  selected_layers=()
  if [[ -z "${LITURGY_LAYERS+x}" || -z "${LITURGY_LAYERS}" ]]; then
    selected_layers=("${canonical_layers[@]}")
    return 0
  fi
  local raw="${LITURGY_LAYERS}"
  local part
  local trimmed
  local -A seen=()
  IFS=',' read -ra requested <<< "$raw"
  if [[ ${#requested[@]} -eq 0 ]]; then
    echo "LITURGY_LAYERS is empty after parsing" >&2
    return 1
  fi
  for part in "${requested[@]}"; do
    trimmed="${part#"${part%%[![:space:]]*}"}"
    trimmed="${trimmed%"${trimmed##*[![:space:]]}"}"
    if [[ -z "$trimmed" ]]; then
      echo "LITURGY_LAYERS contains an empty layer name" >&2
      return 1
    fi
    if ! is_canonical_layer "$trimmed"; then
      echo "unknown liturgy layer: $trimmed" >&2
      return 1
    fi
    seen["$trimmed"]=1
  done
  local layer
  for layer in "${canonical_layers[@]}"; do
    if [[ -n "${seen[$layer]:-}" ]]; then
      selected_layers+=("$layer")
    fi
  done
}

if ! select_layers; then
  exit 1
fi

for layer in "${selected_layers[@]}"; do
  script="scripts/liturgy-guard-${layer}.sh"
  if [[ ! -f "$script" ]]; then
    echo "missing $script" >&2
    exit 1
  fi
  echo "liturgy layer $layer"
  bash "$script"
done

echo "liturgy guard passed"
