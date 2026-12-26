# CZL (en Zen)

Implementación independiente de **CZL — Contador de Líneas de Zen (ES/EN)** escrita íntegramente en Zen, siguiendo las métricas de `src_rust/HZ/czl.rs`.

## Métricas que reporta

Por cada archivo `.zen` y en el resumen **TOTAL**:

- Líneas totales, de código, de comentarios (`#`, `//` y bloques anidados `/* ... */`) y en blanco.
- Cantidad de funciones declaradas (`funcion` / `función` en español, `fn` / `function` / `def` en inglés).
- Conteo de tokens bajo idioma activo (**ES / EN**) y proporción porcentual total.
- Cambios de idioma detectados mediante las directivas `Lenguaje` / `Language`.
- Plataformas declaradas mediante `Plataforma` / `Platform`.

## Uso

Desde la raíz del repositorio:

```bash
# Desde dentro de czl/ con MaZen (estilo Cargo)
cd czl
mazen build
mazen build --release
mazen run -- Main.zen

# Ejecutar en la máquina virtual integrada (VMZ, no requiere llc-23/llc)
zen vm czl/Main.zen -- examples/
```

Opciones: `-h`, `--ayuda`, `--help`.

## Nota

Al pasar directorios (por ejemplo `./app_zen ../../..` o `mazen run --release -- .`), CZL escanea recursivamente todos los `.zen` omitiendo carpetas ocultas (como `.git`, `.zen`), `zentarget`, `target` y `node_modules` de forma 100% nativa (`no_std`, usando `es_directorio` y `listar_dir` sin invocar `ejecutar_comando`).
