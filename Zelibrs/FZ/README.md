# FZ (`v0.2.0`)

Motor de físicas 2D y 3D en Zen puro (`zen_fz`): cuerpos rígidos, colisiones esfera/OBB/malla, BVH, broadphase espacial, articulaciones (`joints`), cuerpos blandos, personajes y fluidos SPH.

## Instalación

```bash
mazen add zen_fz ruta "../Zelibrs/FZ"
```

O en `Make.mz`:

```mz
dep zen_fz ruta "../Zelibrs/FZ"
```

> `FZ` declara `dep zen_3dz ruta "../3DZ"` en su `Make.mz` para reutilizar `Vec3`, `Quat`, `Mat4` y `Aabb`.

## Estructura

```
FZ/
├── Make.mz
├── mod.zen           # PhysicsWorld3D, RigidBody 2D/3D, step, raycast y sphere-cast
├── body.zen          # Definición e integración de cuerpos rígidos 3D
├── broadphase.zen    # Rejilla espacial broadphase
├── bvh.zen           # Árbol BVH para mallas estáticas
├── character.zen     # Controlador cinemático de personaje
├── collide_ext.zen   # Colisiones esfera-esfera, esfera-OBB, OBB-OBB y esfera-malla
├── geom.zen          # Primitivas geométricas y triángulos
├── joints.zen        # Uniones fixed, ball-socket, distance-spring y hinge
├── manifold.zen      # Manifolds y resolución de contactos
├── mesh_query.zen    # Raycast y penetración contra mallas cerradas/abiertas
├── softbody.zen      # Simulación de telas/cuerpos blandos
├── sph_fluid.zen     # Fluidos SPH (Smoothed Particle Hydrodynamics)
├── README.md
└── pruebas/
    └── test_fz.zen
```

## Pruebas

```bash
ZEN_MAZEN=1 zen vm pruebas/test_fz.zen
```
