# Zelibrs — Librerías oficiales de Zen Lang

Cada carpeta aquí es una librería o herramienta **independiente y publicable** por separado (con su propio `Make.mz`).

## Paquetes incluidos (16)

Todas las librerías base están en versión **`0.2.0`**, organizadas en múltiples módulos y con su propio `README.md` y carpeta `pruebas/`.

### Gráficos, Físicas, 3D, Shaders y Red
- **`VGZ/`** (`zen_vgz`): ventana gráfica, framebuffer RGB, primitivas 2D (`primitivas.zen`), widgets UI (`ui_basico.zen`) y exportación PPM.
- **`FZ/`** (`zen_fz`): motor de físicas 2D/3D (broadphase, BVH, joints, manifolds, softbody, fluidos SPH). Declara `dep zen_3dz`.
- **`3DZ/`** (`zen_3dz`): matemáticas 3D (`math_core.zen`), escena, mallas procedurales (`geometria.zen`) y ray picking (`picking.zen`).
- **`SZ/`** (`zen_sz`): transpilador WGSL/GLSL, biblioteca FX (`biblioteca_fx.zen`) y validador estático (`validador_sz.zen`).
- **`RZ/`** (`zen_rz`): endpoints TCP/UDP, cliente HTTP/1.1 (`http_cliente.zen`), utilidades de plataforma (`plataforma_rz.zen`) e IR de sockets multi-target (`sockets_ir.zen`).

### Librerías estándar
- **`matematicas/`** (`matematicas`): cálculo numérico, `estadistica.zen`, `matrices.zen` (2x2/3x3), `mcd`/`mcm`, `es_primo`, `Vector2D` y `Vector3D`.
- **`texto/`** (`texto`): manipulación de cadenas, `formato.zen` (mayúsculas, slugify, truncar, sangrar) y `plantillas.zen` (`{{clave}}` + escape HTML).
- **`json/`** (`json`): serialización, extractores rápidos y `parser.zen` (parser recursivo `NodoJson` con validación y consultas por ruta).
- **`colecciones/`** (`colecciones`): `Pila`, `Cola`, `Conjunto`, álgebra de conjuntos (`cola_ops.zen`), `TablaTextoEntero` y ordenamiento (`algoritmos.zen`).
- **`tiempo/`** (`tiempo`): `Cronometro`, `calendario.zen` (gregoriano ISO-8601 y epoch días) y `medicion.zen` (`MedidorTiempo`).
- **`pruebas/`** (`pruebas`): `SuitePruebas`, aserciones extendidas (`aserciones_ext.zen`) y `codigo_salida_suite`.
- **`red_http/`** (`red_http`): HTTP/1.1, `headers.zen` (headers insensibles a mayúsculas y query params) y `router.zen` (`:param`).
- **`cripto/`** (`cripto`): `sha256.zen` (SHA-256 / HMAC-SHA256), `crc32.zen` (CRC-32 / Adler-32 / Base64URL), FNV-1a, DJB2, Hex y Base64.

### Herramientas (`tipo "bin"`)
- **`zconv/`** (`zconv`): conversor y librería Rust → Zen en Zen puro.
- **`czl/`** (`czl`): contador de líneas multilenguaje estilo `tokei`.
- **`mazen/`** (`mazen`): wrapper externo de MaZen en Zen.

## Cómo usarlas

Las **Zelibrs** son librerías (`tipo "lib"`). Para agregarlas a un proyecto usa:

```bash
mazen add zen_vgz ruta "../Zelibrs/VGZ"
mazen add matematicas ruta "../Zelibrs/matematicas"
```

O decláralas directamente en `Make.mz`:

```mz
dep matematicas ruta "../Zelibrs/matematicas"
dep json ruta "../Zelibrs/json"
```

> `mazen install <paquete>` solo instala paquetes globales que produzcan un binario o tengan punto de entrada ejecutable (`principal` / `main`). Para dependencias de librería usa `mazen add`.
