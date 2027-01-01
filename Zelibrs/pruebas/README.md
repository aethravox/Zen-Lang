# pruebas (`v0.2.0`)

Framework minimalista de pruebas unitarias para proyectos y librerías en Zen.

## Instalación

```bash
mazen add pruebas ruta "../Zelibrs/pruebas"
```

O en `Make.mz`:

```mz
dep pruebas ruta "../Zelibrs/pruebas"
```

## Estructura

```
pruebas/
├── Make.mz
├── mod.zen              # SuitePruebas y aserciones principales + codigo_salida_suite
├── aserciones_ext.zen   # Comparadores auxiliares para decimales, booleanos, subcadenas y listas
├── README.md
└── pruebas/
    └── test_pruebas.zen
```

## API principal

- `crear_suite(nombre)`, `resumen_suite(suite)`, `codigo_salida_suite(suite)`
- `afirmar`, `afirmar_igual_ent`, `afirmar_no_igual_ent`, `afirmar_mayor_ent`
- `afirmar_igual_bool`, `afirmar_cerca_dec`
- `afirmar_igual_txt`, `afirmar_contiene_txt`, `afirmar_no_vacio_txt`
- `afirmar_igual_lista_ent`

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea s: SuitePruebas = crear_suite("demo")
    s = afirmar_igual_ent(s, 4, 2 + 2, "suma")
    mostrar resumen_suite(s)
    retornar codigo_salida_suite(s)
```

## Pruebas

```bash
zen vm pruebas/test_pruebas.zen
```
