# red_http (`v0.2.0`)

Construcción y parseo de peticiones/respuestas HTTP/1.1, cabeceras sin distinción de mayúsculas, codificación URL, query params y enrutador con parámetros `:param`.

## Instalación

```bash
mazen add red_http ruta "../Zelibrs/red_http"
```

O en `Make.mz`:

```mz
dep red_http ruta "../Zelibrs/red_http"
```

## Estructura

```
red_http/
├── Make.mz
├── mod.zen        # PeticionHTTP, RespuestaHTTP, GET/POST, estado HTTP y parseo de URL
├── headers.zen    # ParHeader, búsqueda insensible a mayúsculas, url_codificar_segmento, query_obtener_param
├── router.zen     # División de rutas, coincidencia de patrones y extracción de :param
├── README.md
└── pruebas/
    └── test_red_http.zen
```

## API principal

- **Base (`mod.zen`)**: `PeticionHTTP`, `RespuestaHTTP`, `construir_peticion_get`, `construir_peticion_post`, `http_construir_respuesta`, `parsear_host_url`, `parsear_ruta_url`, `http_es_exitoso`, `http_parsear_estado`, `http_parsear_cuerpo`, `texto_estado_http`.
- **Headers y query (`headers.zen`)**: `ParHeader`, `hdr_obtener`, `url_codificar_segmento`, `query_obtener_param`.
- **Router (`router.zen`)**: `dividir_ruta_http`, `ruta_coincide`, `ruta_extraer_param`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    si ruta_coincide("/usuarios/:id", "/usuarios/42"):
        mostrar "id=" + ruta_extraer_param("/usuarios/:id", "/usuarios/42", "id")
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_red_http.zen
```
