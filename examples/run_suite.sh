#!/usr/bin/env bash
set -euo pipefail

ZEN_BIN="${1:-./target/debug/zen}"
SUITE_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ ! -x "$ZEN_BIN" ]; then
  echo "Error: no se encontró ejecutable zen en '$ZEN_BIN'" >&2
  exit 1
fi

pass=0
fail=0

for dir in "$SUITE_DIR"/*/; do
  name="$(basename "$dir")"
  entry="${dir}Main.zen"
  [ -f "$entry" ] || continue

  if ! "$ZEN_BIN" check "$entry" >/dev/null 2>&1; then
    echo "[FAIL check] $name"
    "$ZEN_BIN" check "$entry" 2>&1 | sed 's/^/  /' || true
    fail=$((fail + 1))
    continue
  fi

  if out="$("$ZEN_BIN" vm "$entry" 2>&1)"; then
    if echo "$out" | grep -q "^PASS "; then
      echo "[PASS] $name"
      pass=$((pass + 1))
    else
      echo "[FAIL assert] $name"
      echo "$out" | sed 's/^/  /'
      fail=$((fail + 1))
    fi
  else
    echo "[FAIL vm] $name"
    echo "$out" | sed 's/^/  /'
    fail=$((fail + 1))
  fi
done

echo ""
echo "Resumen suite examples/: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
