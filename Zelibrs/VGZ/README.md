# VGZ (`v0.3.0`)

Ventana Gráfica de Zen (`zen_vgz`): framebuffer RGB en Zen puro, fuente bitmap 5x7, exportación PPM/SVG/HTML, primitivas 2D, widgets interactivos y soporte nativo completo para **Linux (`X11 AF_UNIX / FBDev / PPM`)**, **Web (`wasm32`)** y **Android (`NativeActivity` / `ANativeWindow` / `AInputQueue`)**.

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
├── ui_basico.zen    # PaletaUI oscura, panel, botón, botón interactivo, barra, slider, interruptor y etiqueta
├── linux.zen        # ConfigLinuxVGZ, DisplayX11VGZ, EventoLinuxVGZ, BGRA8888, XRGB8888 LE, mapeo teclas/puntero y .desktop
├── web.zen          # ViewportWeb, EstadoEntradaWeb, mapeo CSS->FB, RGBA8888, BMP, SVG y cargador HTML/WASM
├── android.zen      # ConfigAndroidVGZ, RectEncajeVGZ, EventoToqueAndroid, dp->px, RGBA8888 LE, RGB565 y Manifest
├── README.md
└── pruebas/
    └── test_vgz.zen
```

## Builtins nativos de VGZ

- **Ventana y dibujo**: `abrir_ventana`, `limpiar_ventana`, `dibujar_rect`, `dibujar_linea`, `dibujar_circulo`, `dibujar_texto`, `renderizar_ventana` (con alias EN `open_window`, `clear_window`, `draw_rect`, `draw_line`, `draw_circle`, `draw_text`, `render_window`).
- **Estado y entrada**: `ancho_ventana`, `alto_ventana`, `ventana_activa`, `puntero_x`, `puntero_y`, `puntero_activo`, `tecla_actual`, `sondear_eventos` (alias EN `window_width`, `window_height`, `window_active`, `pointer_x`, `pointer_y`, `pointer_down`, `current_key`, `poll_events`).

## API principal (`Zelibrs/VGZ`)

- **Framebuffer y texto (`mod.zen`)**: `crear_ventana_spec`, `backend_hint_vgz`, `crear_framebuffer`, `limpiar_framebuffer`, `rellenar_rect_fb`, `dibujar_texto_fb`, `exportar_ppm_p3`, `guardar_ppm_fb`.
- **Primitivas (`primitivas.zen`)**: `ColorRGB`, `crear_color_rgb`, `poner_pixel_fb`, `obtener_pixel_fb`, `poner_pixel_alfa_fb`, `dibujar_linea_fb`, `dibujar_rect_borde_fb`, `dibujar_circulo_fb`, `rellenar_circulo_fb`, `rellenar_rect_redondeado_fb`, `degradado_vertical_fb`.
- **UI interactiva (`ui_basico.zen`)**: `PaletaUI`, `paleta_oscura_vgz`, `punto_en_rect_vgz`, `ui_panel_fb`, `ui_boton_fb`, `ui_boton_interactivo_fb`, `ui_barra_progreso_fb`, `ui_slider_fb`, `ui_interruptor_fb`, `ui_etiqueta_centrada_fb`.
- **Linux (`linux.zen`)**: `crear_config_linux_vgz`, `parsear_display_x11`, `ruta_socket_x11`, `fb_a_bgra8888_bytes`, `fb_a_xrgb8888_le_u32`, `mapear_codigo_tecla_x11`, `mapear_puntero_linux_vgz`, `generar_desktop_entry_linux_vgz`.
- **Web / WASM (`web.zen`)**: `crear_viewport_web`, `mapear_puntero_web_vgz`, `fb_a_rgba8888_bytes`, `fb_a_bmp_bytes`, `exportar_svg_fb`, `guardar_svg_fb`, `exportar_html_canvas_fb`, `guardar_html_canvas_fb`, `generar_html_wasm_vgz`.
- **Android / NDK (`android.zen`)**: `crear_config_android_vgz`, `dp_a_px_android`, `calcular_encaje_pantalla_vgz`, `mapear_toque_android_vgz`, `fb_a_rgba8888_le_u32`, `fb_a_rgb565_bytes`, `generar_manifest_android_vgz`.

## Compilación Linux, Web y Android

```bash
zen build --target linux-x86_64 app.zen
zen build --target linux-arm64 app.zen
zen build --target wasm32 app.zen
zen build --target android-arm64 --apk app.zen
```

## Pruebas

```bash
zen vm pruebas/test_vgz.zen
```
