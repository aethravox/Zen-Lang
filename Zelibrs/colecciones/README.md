# colecciones (`v0.2.0`)

Estructuras de datos y algoritmos en Zen puro: `Pila`, `Cola`, `Conjunto`, `TablaTextoEntero`, ordenamiento, búsqueda binaria y operaciones de conjuntos.

## Instalación

```bash
mazen add colecciones ruta "../Zelibrs/colecciones"
```

O en `Make.mz`:

```mz
dep colecciones ruta "../Zelibrs/colecciones"
```

## Estructura

```
colecciones/
├── Make.mz
├── mod.zen           # Pila, Cola, Conjunto, ordenar_enteros, buscar_binario, invertir_lista, sumar/promedio
├── cola_ops.zen      # Operaciones base para pila, cola y álgebra de conjuntos (unión, intersección, diferencia)
├── algoritmos.zen    # TablaTextoEntero, merge sort, deduplicación, rangos y conteo
├── README.md
└── pruebas/
    └── test_colecciones.zen
```

## API principal

- **Estructuras (`mod.zen`)**: `crear_pila`, `pila_apilar`, `pila_desapilar`, `pila_cima`, `pila_vacia`, `crear_cola`, `cola_encolar`, `cola_desencolar`, `cola_frente`, `cola_vacia`, `crear_conjunto`, `conjunto_agregar`, `conjunto_quitar`, `conjunto_contiene`, `conjunto_union`, `conjunto_interseccion`, `conjunto_diferencia`.
- **Algoritmos (`algoritmos.zen`)**: `TablaTextoEntero`, ordenamiento estable y utilidades de listas.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea p: Pila = crear_pila()
    p = pila_apilar(p, 10)
    p = pila_apilar(p, 20)
    mostrar "cima=" + entero_a_cadena(pila_cima(p))
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_colecciones.zen
```
