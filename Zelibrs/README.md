# Zelibrs — Librerías oficiales independientes de Zen

Cada carpeta aquí es una librería **independiente y publicable** por separado (con su propio `Make.mz` y `mod.zen`). No forman parte del núcleo del compilador (`src/`).

## Librerías incluidas

- **`VGZ/`** (`zen_vgz`): ventana gráfica, framebuffer RGB y exportación PPM/canvas.
- **`FZ/`** (`zen_fz`): motor de físicas 2D/3D (broadphase, BVH, joints, manifolds, softbody, fluidos SPH).
- **`3DZ/`** (`zen_3dz`): matemáticas 3D (`math_core.zen`), escena y vectores.
- **`SZ/`** (`zen_sz`): transpilador y biblioteca de shaders (WGSL / GLSL).
- **`RZ/`** (`zen_rz`): utilidades de red (TCP/UDP, URL y HTTP/1.1 puro en Zen).

## Cómo usarlas

Las **Zelibrs** son librerías (no ejecutables). Para agregarlas a un proyecto usa:

```bash
mazen add zen_vgz ruta "../Zelibrs/VGZ"
mazen add zen_fz ruta "../Zelibrs/FZ"
```

> `mazen install <paquete>` solo instala paquetes globales que produzcan un binario o tengan punto de entrada ejecutable (`principal` / `main`). Para dependencias de librería usa `mazen add`.
