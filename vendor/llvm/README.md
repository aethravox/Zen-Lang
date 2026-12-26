# Embeber `libLLVM.so` y `lld` dentro de `zen` y `mazen`

Al ejecutar `cargo build --release`, `build.rs` busca automáticamente:

1. **LLVM (`libLLVM*.so` / `.dylib`):**
   - `ZEN_EMBED_LLVM_SO` (ruta explícita)
   - `vendor/llvm/`
   - Sistema (`llvm-config-23` … `llvm-config --libdir`, `/usr/lib/llvm-*/lib`, `/usr/lib/x86_64-linux-gnu`, `/usr/lib64`, `/usr/lib`, Homebrew, Termux)
2. **Enlazador LLD (`lld` / `ld.lld`):**
   - `ZEN_EMBED_LLD` (ruta explícita)
   - `vendor/llvm/`
   - Sistema (`llvm-config-23` … `llvm-config --bindir`, `/usr/lib/llvm-*/bin`, Homebrew, Termux, `PATH`)

Ambos se incrustan dentro del propio ejecutable y, al ejecutarse, se extraen una sola vez a `~/.zen/llvm/lib/` y `~/.zen/llvm/bin/` (con enlaces `ld.lld`, `lld-link`, `ld64.lld` y `wasm-ld` cuando el binario es `lld` multicall).

Para compilar rápido sin embeber LLVM ni LLD:

```bash
ZEN_NO_EMBED_LLVM=1 cargo check
```
