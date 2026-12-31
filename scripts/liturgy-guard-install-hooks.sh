#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
hook_dir="$root/.git/hooks"
if [[ ! -d "$hook_dir" ]]; then
  echo "missing .git/hooks" >&2
  exit 1
fi
cat > "$hook_dir/pre-push" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
if command -v pnpm >/dev/null 2>&1; then
  pnpm run liturgy:guard
else
  bash scripts/liturgy-guard.sh
fi
EOF
chmod +x "$hook_dir/pre-push"
echo "installed .git/hooks/pre-push"
