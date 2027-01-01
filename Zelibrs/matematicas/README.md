# matematicas (`v0.2.0`)

Librería matemática pura en Zen para cálculo numérico, estadística descriptiva, álgebra lineal 2x2/3x3, teoría de números y vectores 2D/3D.

## Instalación

```bash
mazen add matematicas ruta "../Zelibrs/matematicas"
```

O en `Make.mz`:

```mz
dep matematicas ruta "../Zelibrs/matematicas"
```

## Estructura

```
matematicas/
├── Make.mz
├── mod.zen            # Constantes, aritmética, Newton-Raphson, Taylor, MCD/MCM, primos, Vector2D/3D
├── estadistica.zen    # Mínimo, máximo, suma, media, mediana, varianza, desviación estándar, percentiles, combinatoria
├── matrices.zen       # Matriz2x2 y Matriz3x3 (identidad, determinante, inversa 2x2, transpuesta, traza, multiplicación)
├── README.md
└── pruebas/
    └── test_matematicas.zen
```

## API principal

- **Base (`mod.zen`)**: `mat_pi`, `mat_tau`, `mat_e`, `abs_ent`, `abs_dec`, `min_ent`, `max_ent`, `limitar_ent`, `limitar_dec`, `interpolar`, `potencia_ent`, `raiz_cuadrada`, `seno`, `coseno`, `normalizar_angulo`, `mcd`, `mcm`, `es_primo`, `Vector2D`, `Vector3D`.
- **Estadística (`estadistica.zen`)**: `est_min_dec`, `est_max_dec`, `est_suma_dec`, `est_media_dec`, `est_ordenar_dec`, `est_mediana_dec`, `est_varianza_dec`, `est_desviacion_dec`, `est_percentil_dec`, `est_factorial`, `est_combinaciones`.
- **Matrices (`matrices.zen`)**: `Matriz2x2`, `Matriz3x3`, `mat2_identidad`, `mat2_det`, `mat2_multiplicar`, `mat2_inversa`, `mat2_transpuesta`, `mat3_identidad`, `mat3_det`, `mat3_traza`, `mat3_transpuesta`, `mat3_multiplicar`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea m: Matriz2x2 = Matriz2x2(4.0, 7.0, 2.0, 6.0)
    sea d: decimal = mat2_det(m) # 10.0
    sea datos: lista = [1.0, 2.0, 3.0, 4.0, 5.0]
    mostrar "media=" + decimal_a_cadena(est_media_dec(datos)) + " mediana=" + decimal_a_cadena(est_mediana_dec(datos))
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_matematicas.zen
```
