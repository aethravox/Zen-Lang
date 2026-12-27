# Librerías estándar de Zen Lang (`libs/`)

Cada librería cuenta con su propio `Make.mz` independiente para compilar, probar y publicar en el registro de paquetes de Zen:

- **`matematicas`** (`v0.1.0`) — Funciones matemáticas, Newton-Raphson `raiz_cuadrada`, trigonometría por Taylor, `mcd`/`mcm`, `es_primo`, `Vector2D` y `Vector3D`.
- **`texto`** (`v0.1.0`) — Manipulación de cadenas (`txt_dividir`, `txt_unir`, `txt_reemplazar`, `txt_rellenar_izq/der`, `txt_a_entero_seguro`).
- **`json`** (`v0.1.0`) — Escape seguro, serialización (`json_objeto`, `json_lista`, `json_par`) y extracción de campos (`json_extraer_texto`).
- **`colecciones`** (`v0.1.0`) — `Pila`, `Cola`, `Conjunto`, `ordenar_enteros`, `buscar_binario`, `invertir_lista`, `sumar_enteros` y `promedio_enteros`.
- **`tiempo`** (`v0.1.0`) — `Cronometro`, `ms_a_segundos`, `formatear_duracion_humana` y `formatear_hhmmss`.
- **`pruebas`** (`v0.1.0`) — `SuitePruebas`, `afirmar`, `afirmar_igual_ent`, `afirmar_igual_txt` y `resumen_suite`.
- **`red_http`** (`v0.1.0`) — Construcción de peticiones/respuestas HTTP/1.1 y parseo de URLs (`parsear_host_url`, `parsear_ruta_url`).
- **`cripto`** (`v0.1.0`) — Hashes `fnv1a_32_texto`, `djb2_hash_texto`, conversión hexadecimal y codificación Base64.

Uso desde cualquier proyecto `Make.mz`:

```mz
dep matematicas ruta "../libs/matematicas"
dep json ruta "../libs/json"
```
