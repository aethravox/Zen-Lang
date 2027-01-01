#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

ZEN_BIN="${1:-}"
if [ -z "$ZEN_BIN" ]; then
  for cand in ./bootstrap/stage4/zen ./zentarget/linux-x86_64/Main ./target/debug/zen ./target/release/zen; do
    if [ -x "$cand" ]; then
      ZEN_BIN="$cand"
      break
    fi
  done
fi

if [ -z "$ZEN_BIN" ] || [ ! -x "$ZEN_BIN" ]; then
  echo "Error: pasa la ruta del binario zen como primer argumento." >&2
  echo "Uso: bash scripts/verify_phase1.sh <ruta_zen_bin> [--bootstrap]" >&2
  exit 1
fi

RUN_BOOTSTRAP="${2:-}"
IS_LINUX_X64=0
if [ "$(uname -s)" = "Linux" ] && [ "$(uname -m)" = "x86_64" ]; then
  IS_LINUX_X64=1
fi

echo "=== [Fase 1] 1/5 Check del compilador, herramientas y 13 Zelibrs ==="
"$ZEN_BIN" check src/cli/Main.zen
for tool in Zelibrs/czl/Main.zen Zelibrs/zconv/Main.zen Zelibrs/mazen/Main.zen; do
  "$ZEN_BIN" check "$tool"
done
for lib in Zelibrs/*/mod.zen; do
  "$ZEN_BIN" check "$lib"
done

echo "=== [Fase 1] 2/5 Suite examples/ ==="
if [ "$IS_LINUX_X64" -eq 1 ]; then
  bash examples/run_suite.sh "$ZEN_BIN" --all
else
  bash examples/run_suite.sh "$ZEN_BIN" --vm
fi

echo "=== [Fase 1] 3/5 Suite tests/ ==="
if [ "$IS_LINUX_X64" -eq 1 ]; then
  "$ZEN_BIN" test tests --ambos
else
  "$ZEN_BIN" test tests
fi

echo "=== [Fase 1] 4/5 Pipeline AST->HIR->THIR->MIR ==="
"$ZEN_BIN" pipeline tests/pipeline_cfg_test.zen
"$ZEN_BIN" pipeline-ir tests/pipeline_cfg_test.zen >/dev/null
"$ZEN_BIN" pipeline tests/safety_no_panic_test.zen
"$ZEN_BIN" pipeline tests/types_structs_test.zen
"$ZEN_BIN" pipeline tests/rust_50_parity_test.zen

if [ "$RUN_BOOTSTRAP" = "--bootstrap" ]; then
  echo "=== [Fase 1] 5/5 Verificación --bootstrap (Stage-1 vs Stage-2) ==="
  ZEN_MAZEN=1 "$ZEN_BIN" build src/cli/Main.zen --bootstrap
else
  echo "=== [Fase 1] 5/5 Bootstrap omitido (usa --bootstrap para ejecutarlo) ==="
fi

echo ""
echo "FASE 1 COMPLETADA OK con $ZEN_BIN"
