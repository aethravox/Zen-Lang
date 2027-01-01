# CZL (en Zen)

Herramienta independiente **CZL — Contador de Líneas Multilenguaje** escrita íntegramente en Zen (`Main.zen`, sin dependencias externas).

## Características

- Tabla resumen estilo `tokei` por defecto (Lenguaje, Archivos, Líneas, Código, Comentarios, Blancas y Funciones).
- Soporta más de 30 lenguajes y manifiestos: **Zen (ES/EN)**, **MZ**, **ZM**, Rust, C, C++, Go, HTML, XML, SVG, CSS, SCSS, JavaScript, TypeScript, Python, Shell, Java, Kotlin, Swift, Zig, C#, Dart, SQL, Lua, Ruby, PHP, TOML, YAML, JSON, JSONC y Markdown.
- Conteo de tokens bajo idioma activo (**ES / EN**) en archivos `.zen` mediante `Lenguaje` / `Language`.
- Escaneo recursivo nativo omitiendo carpetas ocultas (`.*`), `zentarget`, `target`, `node_modules`, `__pycache__` y `dist`.

## Instalación y Uso

```bash
# Instalar como herramienta independiente con MaZen (en ~/.zen/bin/czl)
mazen install czl

# O compilar localmente desde esta carpeta
cd Zelibrs/czl
mazen build --release
mazen run --release -- .
```

Opciones:
- `-f`, `--archivos`, `--files`, `-v`: muestra detalle archivo por archivo antes de la tabla.
- `-s`, `--resumen`, `--summary`: muestra únicamente la tabla resumen (por defecto).
- `-e`, `--exclude <carpeta>`: excluye una carpeta del escaneo.
- `--solo-zen`, `--zen`: cuenta únicamente archivos `.zen`.
- `-h`, `--ayuda`, `--help`: muestra la ayuda.
