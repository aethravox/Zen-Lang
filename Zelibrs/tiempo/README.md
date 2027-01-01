# tiempo (`v0.2.0`)

Utilidades de tiempo, cronómetro, calendario gregoriano ISO-8601 y medidor de benchmarks en Zen puro.

## Instalación

```bash
mazen add tiempo ruta "../Zelibrs/tiempo"
```

O en `Make.mz`:

```mz
dep tiempo ruta "../Zelibrs/tiempo"
```

## Estructura

```
tiempo/
├── Make.mz
├── mod.zen          # Cronometro, ms_a_segundos, formatear_duracion_humana, formatear_hhmmss
├── calendario.zen   # Fecha, es_bisiesto, dias_en_mes, conversión epoch-días, día de semana, ISO-8601
├── medicion.zen     # MedidorTiempo (min, max, promedio y resumen de benchmarks)
├── README.md
└── pruebas/
    └── test_tiempo.zen
```

## API principal

- **Cronómetro y formato (`mod.zen`)**: `Cronometro`, `iniciar_cronometro`, `detener_cronometro`, `cronometro_ms`, `ms_a_segundos`, `formatear_duracion_humana`, `formatear_hhmmss`.
- **Calendario (`calendario.zen`)**: `Fecha`, `es_bisiesto`, `dias_en_mes`, `fecha_valida`, `fecha_a_epoch_dias`, `epoch_dias_a_fecha`, `dia_semana_nombre`, `formatear_iso_fecha`.
- **Medición (`medicion.zen`)**: `MedidorTiempo`, `crear_medidor`, `medidor_registrar`, `medidor_min_ms`, `medidor_max_ms`, `medidor_promedio_ms`, `medidor_resumen`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    sea f: Fecha = Fecha(2027, 1, 1)
    mostrar formatear_iso_fecha(f) + " (" + dia_semana_nombre(f) + ")"
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_tiempo.zen
```
