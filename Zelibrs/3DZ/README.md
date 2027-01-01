# 3DZ (`v0.2.0`)

Núcleo 3D de Zen (`zen_3dz`): matemáticas vectoriales/matriciales/cuaterniones, cámara orbital, luces y sombras texel-snapped, materiales PBR, grafo de escena jerárquico, mallas procedurales y ray picking.

## Instalación

```bash
mazen add zen_3dz ruta "../Zelibrs/3DZ"
```

O en `Make.mz`:

```mz
dep zen_3dz ruta "../Zelibrs/3DZ"
```

## Estructura

```
3DZ/
├── Make.mz
├── mod.zen          # Scene3D, Camera3D, OrbitController3D, LightRig3D, PbrMaterial3D, SceneGraph3D
├── math_core.zen    # Funciones trig/sqrt puras, Vec3, Quat, Mat4 y Aabb
├── geometria.zen    # Malla3DZ, normales de cara, AABB de malla, cubo unitario, plano XZ y cuadrícula
├── picking.zen      # Rayo3DZ, Esfera3DZ, intersecciones rayo-esfera/rayo-AABB/rayo-plano y visibilidad en cono
├── README.md
└── pruebas/
    └── test_3dz.zen
```

## API principal

- **Matemáticas (`math_core.zen`)**: `Vec3`, `Quat`, `Mat4`, `Aabb`, `z3d_sin`, `z3d_cos`, `z3d_sqrt`, `mat4_from_trs`, `aabb_overlaps`.
- **Escena y cámara (`mod.zen`)**: `mat4_look_at_3dz`, `mat4_perspective_3dz`, `nuevo_orbit_3dz`, `orbit_actualizar_3dz`, `light_rig_obsidian_dusk_3dz`, `mat_pbr_titanium_3dz`, `sg3d_actualizar_mundos`.
- **Geometría (`geometria.zen`)**: `Malla3DZ`, `malla_cubo_unitario_3dz`, `malla_plano_xz_3dz`, `malla_cuadricula_lineas_3dz`, `normal_cara_3dz`, `malla_calcular_aabb_3dz`.
- **Picking (`picking.zen`)**: `Rayo3DZ`, `Esfera3DZ`, `ImpactoRayo3DZ`, `rayo_esfera_3dz`, `rayo_aabb_3dz`, `rayo_plano_3dz`, `esfera_en_cono_3dz`.

## Pruebas

```bash
zen vm pruebas/test_3dz.zen
```
