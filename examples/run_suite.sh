#!/usr/bin/env bash
set -euo pipefail

ZEN_BIN="${1:-./target/debug/zen}"
MODE="${2:-vm}"
SUITE_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ ! -x "$ZEN_BIN" ]; then
  echo "Error: no se encontró ejecutable zen en '$ZEN_BIN'" >&2
  exit 1
fi

pass=0
fail=0

run_check_out() {
  local label="$1"
  local out="$2"
  if echo "$out" | grep -q "^PASS "; then
    echo "[PASS $label] $name"
    pass=$((pass + 1))
  else
    echo "[FAIL assert $label] $name"
    echo "$out" | sed 's/^/  /'
    fail=$((fail + 1))
  fi
}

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

  if [ "$MODE" = "vm" ] || [ "$MODE" = "--vm" ] || [ "$MODE" = "all" ] || [ "$MODE" = "--all" ] || [ "$MODE" = "--ambos" ]; then
    if out="$("$ZEN_BIN" vm "$entry" 2>&1)"; then
      run_check_out "vm" "$out"
    else
      echo "[FAIL vm] $name"
      echo "$out" | sed 's/^/  /'
      fail=$((fail + 1))
    fi
  fi

  if [ "$MODE" = "llvm" ] || [ "$MODE" = "--llvm" ] || [ "$MODE" = "all" ] || [ "$MODE" = "--all" ] || [ "$MODE" = "--ambos" ]; then
    if out="$("$ZEN_BIN" build "$entry" --run 2>&1)"; then
      run_check_out "llvm" "$out"
    else
      echo "[FAIL llvm] $name"
      echo "$out" | sed 's/^/  /'
      fail=$((fail + 1))
    fi
  fi
done

echo ""
echo "Resumen suite examples/ ($MODE): $pass passed, $fail failed"
[ "$fail" -eq 0 ]
