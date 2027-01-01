# texto (`v0.2.0`)

Librería estándar de manipulación de cadenas, formato ASCII, slugs, plantillas `{{clave}}` y escape HTML en Zen puro.

## Instalación

```bash
mazen add texto ruta "../Zelibrs/texto"
```

O en `Make.mz`:

```mz
dep texto ruta "../Zelibrs/texto"
```

## Estructura

```
texto/
├── Make.mz
├── mod.zen           # División, unión, reemplazo, recorte, relleno, búsqueda y conversión segura a entero
├── formato.zen       # Mayúsculas/minúsculas ASCII, capitalizar, slugify, truncar, sangrar, invertir, líneas
├── plantillas.zen    # Escape HTML seguro y renderizado de plantillas {{clave}}
├── README.md
└── pruebas/
    └── test_texto.zen
```

## API principal

- **Base (`mod.zen`)**: `txt_es_vacio`, `txt_empieza_con`, `txt_termina_con`, `txt_repetir`, `txt_rellenar_izq`, `txt_rellenar_der`, `txt_dividir`, `txt_unir`, `txt_reemplazar`, `txt_recortar`, `txt_a_entero_seguro`, `txt_contar_ocurrencias`.
- **Formato (`formato.zen`)**: `txt_a_mayusculas`, `txt_a_minusculas`, `txt_capitalizar`, `txt_slugify`, `txt_truncar`, `txt_sangrar`, `txt_invertir`, `txt_lineas`.
- **Plantillas (`plantillas.zen`)**: `txt_escapar_html`, `txt_plantilla_reemplazar`, `txt_renderizar_plantilla`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea slug: texto = txt_slugify("Hola Mundo Zen 2027!")
    sea html: texto = txt_renderizar_plantilla("<p>{{msg}}</p>", ["msg"], [txt_escapar_html("<b>OK</b>")])
    mostrar slug + " -> " + html
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_texto.zen
```
