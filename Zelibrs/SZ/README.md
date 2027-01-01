# SZ (`v0.2.0`)

Transpilador, preprocesador y biblioteca de shaders multi-target de Zen (`zen_sz`): WGSL, GLSL 110..430 y GLES 100..310.

## Instalación

```bash
mazen add zen_sz ruta "../Zelibrs/SZ"
```

O en `Make.mz`:

```mz
dep zen_sz ruta "../Zelibrs/SZ"
```

## Estructura

```
SZ/
├── Make.mz
├── mod.zen             # WGSL/GLSL, targets, preprocesador (#ifdef/#include), PBR, sky, post-proceso, UI2D SDF, compute
├── biblioteca_fx.zen   # Shaders extra: Toon/Cel, agua animada, ruido de valor 2D, partículas billboard y contorno outline
├── validador_sz.zen    # Diagnóstico estático GLSL (balanceo de llaves, directiva #version, conteo de uniforms/entradas)
├── README.md
└── pruebas/
    └── test_sz.zen
```

## API principal

- **Transpilación y preprocesador (`mod.zen`)**: `shader_pbr_defecto`, `shader_a_wgsl`, `shader_a_glsl`, `directiva_version_sz`, `preprocesar_shader_sz`, `shader_forja_pbr_sz`, `shader_sky_dome_sz`, `shader_tonemap_fxaa_sz`, `shader_ui2d_sz`, `shader_compute_particulas_sz`.
- **Biblioteca FX (`biblioteca_fx.zen`)**: `shader_toon_cel_sz`, `shader_agua_ondas_sz`, `shader_ruido_valor_sz`, `shader_particula_billboard_sz`, `shader_outline_sz`.
- **Validador (`validador_sz.zen`)**: `DiagnosticoShaderSZ`, `validar_llaves_sz`, `tiene_directiva_version_sz`, `validar_shader_glsl_sz`, `validar_programa_sz`.

## Pruebas

```bash
zen vm pruebas/test_sz.zen
```
