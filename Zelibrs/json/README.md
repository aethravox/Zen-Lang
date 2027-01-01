# json (`v0.2.0`)

Serializador y parser recursivo de JSON en Zen puro (`NodoJson`, objetos y arreglos anidados, escapes, validación y consultas por ruta).

## Instalación

```bash
mazen add json ruta "../Zelibrs/json"
```

O en `Make.mz`:

```mz
dep json ruta "../Zelibrs/json"
```

## Estructura

```
json/
├── Make.mz
├── mod.zen        # Serialización segura (json_objeto, json_lista, json_par, json_escapar) y extractores rápidos
├── parser.zen     # Parser recursivo completo (NodoJson, CursorJson, json_parsear, json_es_valido, json_obtener_ruta)
├── README.md
└── pruebas/
    └── test_json.zen
```

## API principal

- **Serialización (`mod.zen`)**: `json_escapar`, `json_texto`, `json_entero`, `json_bool`, `json_nulo`, `json_par`, `json_objeto`, `json_lista`.
- **Extracción rápida (`mod.zen`)**: `json_tiene_clave`, `json_extraer_texto`, `json_extraer_entero`, `json_extraer_bool`.
- **Parser completo (`parser.zen`)**: `NodoJson`, `json_parsear`, `json_es_valido`, `json_obtener_campo`, `json_obtener_indice`, `json_obtener_ruta`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea doc: texto = json_objeto([json_par("app", json_texto("Zen")), json_par("ver", json_entero(2))])
    si json_es_valido(doc):
        mostrar doc
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_json.zen
```
