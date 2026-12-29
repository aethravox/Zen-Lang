# Suite de Pruebas de Zen Lang (`examples/`)

Esta carpeta reemplaza los ejemplos sueltos por una **suite organizada en 24 carpetas independientes**, cada una con su `Make.mz`, `Main.zen` y módulos auxiliares `.zen`.

## Ejecutar toda la suite

```bash
bash examples/run_suite.sh ./target/debug/zen
```

Cada suite se valida primero con `zen check` y luego se ejecuta con `zen vm`.

## Carpetas incluidas

- `01_fundamentos_y_variables/`
- `02_tipos_y_conversiones/`
- `03_operadores_y_bits/`
- `04_condicionales_y_ternario/`
- `05_bucles_y_rangos/`
- `06_funciones_y_parametros/`
- `07_closures_y_callbacks/`
- `08_estructuras_y_campos/`
- `09_metodos_e_impl/`
- `10_enumeraciones_y_match/`
- `11_tuplas_y_desestructuracion/`
- `12_genericos_y_bounds/`
- `13_rasgos_y_polimorfismo/`
- `14_listas_y_metodos_funcionales/`
- `15_mapas_y_diccionarios/`
- `16_cadenas_y_utf8/`
- `17_modulos_y_visibilidad/`
- `18_ownership_y_movimientos/`
- `19_prestamos_y_referencias/`
- `20_manejo_errores_y_try/`
- `21_sintaxis_ingles/`
- `22_bloques_llaves_y_estilo/`
- `23_recursividad_y_algoritmos/`
- `24_mini_compilador_y_parser/`
