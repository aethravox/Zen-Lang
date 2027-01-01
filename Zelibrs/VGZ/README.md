# VGZ (`v0.2.0`)

Ventana Gráfica de Zen (`zen_vgz`): framebuffer RGB en Zen puro, fuente bitmap 5x7, exportación PPM P3, primitivas 2D y widgets básicos de interfaz con paleta oscura.

## Instalación

```bash
mazen add zen_vgz ruta "../Zelibrs/VGZ"
```

O en `Make.mz`:

```mz
dep zen_vgz ruta "../Zelibrs/VGZ"
```

## Estructura

```
VGZ/
├── Make.mz
├── mod.zen          # WindowSpec, Framebuffer, limpieza, rectángulos, glifos 5x7, texto y exportación PPM P3
├── primitivas.zen   # ColorRGB, píxeles con bounds-check, alfa blend, línea Bresenham, círculos, rect redondeado, degradado
├── ui_basico.zen    # PaletaUI oscura, panel, botón, barra de progreso y etiqueta centrada
├── README.md
└── pruebas/
    └── test_vgz.zen
```

## API principal

- **Framebuffer y texto (`mod.zen`)**: `crear_ventana_spec`, `backend_hint_vgz`, `crear_framebuffer`, `limpiar_framebuffer`, `rellenar_rect_fb`, `dibujar_texto_fb`, `exportar_ppm_p3`, `guardar_ppm_fb`.
- **Primitivas (`primitivas.zen`)**: `ColorRGB`, `crear_color_rgb`, `poner_pixel_fb`, `obtener_pixel_fb`, `poner_pixel_alfa_fb`, `dibujar_linea_fb`, `dibujar_rect_borde_fb`, `dibujar_circulo_fb`, `rellenar_circulo_fb`, `rellenar_rect_redondeado_fb`, `degradado_vertical_fb`.
- **UI básica (`ui_basico.zen`)**: `PaletaUI`, `paleta_oscura_vgz`, `ui_panel_fb`, `ui_boton_fb`, `ui_barra_progreso_fb`, `ui_etiqueta_centrada_fb`.

## Pruebas

```bash
zen vm pruebas/test_vgz.zen
```
