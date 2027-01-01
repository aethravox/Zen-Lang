# Zelibrs — Librerías oficiales de Zen Lang

Cada carpeta aquí es una librería o herramienta **independiente y publicable** por separado (con su propio `Make.mz`).

## Paquetes incluidos (16)

### Gráficos, Físicas, 3D, Shaders y Red
- **`VGZ/`** (`zen_vgz`): ventana gráfica, framebuffer RGB y exportación PPM/canvas.
- **`FZ/`** (`zen_fz`): motor de físicas 2D/3D (broadphase, BVH, joints, manifolds, softbody, fluidos SPH).
- **`3DZ/`** (`zen_3dz`): matemáticas 3D (`math_core.zen`), escena y vectores.
- **`SZ/`** (`zen_sz`): transpilador y biblioteca de shaders (WGSL / GLSL).
- **`RZ/`** (`zen_rz`): utilidades de red (TCP/UDP, URL y HTTP/1.1 puro en Zen).

### Librerías estándar
- **`matematicas/`** (`matematicas`): funciones matemáticas, Newton-Raphson `raiz_cuadrada`, trigonometría por Taylor, `mcd`/`mcm`, `es_primo`, `Vector2D` y `Vector3D`.
- **`texto/`** (`texto`): manipulación de cadenas (`txt_dividir`, `txt_unir`, `txt_reemplazar`, `txt_rellenar_izq/der`, `txt_a_entero_seguro`).
- **`json/`** (`json`): escape seguro, serialización (`json_objeto`, `json_lista`, `json_par`) y extracción de campos (`json_extraer_texto`).
- **`colecciones/`** (`colecciones`): `Pila`, `Cola`, `Conjunto`, `ordenar_enteros`, `buscar_binario`, `invertir_lista`, `sumar_enteros` y `promedio_enteros`.
- **`tiempo/`** (`tiempo`): `Cronometro`, `ms_a_segundos`, `formatear_duracion_humana` y `formatear_hhmmss`.
- **`pruebas/`** (`pruebas`): `SuitePruebas`, `afirmar`, `afirmar_igual_ent`, `afirmar_igual_txt` y `resumen_suite`.
- **`red_http/`** (`red_http`): construcción de peticiones/respuestas HTTP/1.1 y parseo de URLs (`parsear_host_url`, `parsear_ruta_url`).
- **`cripto/`** (`cripto`): hashes `fnv1a_32_texto`, `djb2_hash_texto`, conversión hexadecimal y codificación Base64.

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
