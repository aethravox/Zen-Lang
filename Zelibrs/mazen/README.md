# MaZen (en Zen)

Versión modular de **MaZen** escrita en Zen como herramienta **externa** (fuera de `src/`).

- No incluye el compilador ni `libLLVM.so`: solo reenvía los comandos (`build`, `run`, `check`, `apk`, `new`, `add`, `install`, `clean`, etc.) al ejecutable `zen`.
- Las herramientas propias de compilación/empaquetado (como **`apk`**) viven dentro de `src/tools/` junto al núcleo (`src/core/`), la VM (`src/VMZ/`) y el backend LLVM (`src/LLVMZ/`).

## Compilar / ejecutar

```bash
cd Zelibrs/mazen
mazen build --release --target linux-x86_64
zen vm Main.zen -- version
```

Nota: `czl` no está integrado en MaZen porque es una Zelibrs independiente (`Zelibrs/czl/`).
