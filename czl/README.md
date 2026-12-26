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
# Ejecutar en la máquina virtual integrada (VMZ)
./target/release/zen vm czl/main.zen -- examples/Main.zen examples/Lexer.zen

# Compilar y ejecutar
./target/release/zen ejecutar czl/main.zen -- examples/Main.zen czl/main.zen

# Compilar proyecto usando Make.mz
./target/release/zen mz czl/Make.mz
```

Opciones: `-h`, `--ayuda`, `--help`.

## Limitación actual

Zen aún no incluye una función integrada para listar directorios (`listar_dir`), por lo que las rutas de los archivos `.zen` deben pasarse explícitamente como argumentos de línea de comandos.
