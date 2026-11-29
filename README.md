# Zen Lang

Lenguaje de programación compilado nativo (`no_std`), bilingüe (**Español / English**) y multiplataforma sobre **LLVM 23**, con máquina virtual integrada (**VMZ**), framebuffer gráfico unificado (**VGZ**), gestor de proyectos (**HZ / Make.mz**), empaquetador nativo **Android APK** y entorno gráfico nativo (**zen-ide**).

## Características principales

- **Sintaxis bilingüe sobre un mismo AST:** escribe módulos en español (`Lenguaje "español"`, `funcion`, `estructura`, `para`, `mientras`, `mostrar`, `retornar`) o en inglés (`Language "english"`, `fn`, `struct`, `for`, `while`, `print`, `return`). Por claridad en proyectos reales se recomienda mantener un idioma por archivo o módulo.
- **Backend nativo `LLVMZ` (`no_std`):** genera LLVM IR por módulo y compila en paralelo con `llc` y `ld.lld`/`lld-link` para Linux (`x86_64`, `aarch64`), Windows (`x86_64`), Android (`arm64-v8a`, `armeabi-v7a`, `x86_64`), macOS (`arm64`, `x86_64`) y WebAssembly (`wasm32`).
- **VGZ (Ventana Gráfica de Zen):** framebuffer RGB unificado (`abrir_ventana`, `limpiar_ventana`, `dibujar_rect`, `dibujar_texto`, `renderizar_ventana`) con fuente bitmap 5x7 integrada (ASCII + acentos/ñ/¡/¿) y presentación directa en `ANativeWindow` para Android.
- **Empaquetador `zen apk`:** genera el APK alineado a 16 KB, firma con **APK Signature Scheme v2**, compila `.java`/`.kt` si existen (`javac`/`kotlinc`/`d8`) o empaqueta `NativeActivity` puro (`hasCode=false`), y descubre o crea automáticamente `.keystore`/`.jks`.
- **IDE nativo (`zen-ide`):** interfaz en `egui`/`eframe` con el compilador embebido estáticamente, visor VGZ en tiempo real y gestor de `Make.mz`.

## Requisitos

- **Rust / Cargo** para compilar `zen` y `zen-ide`.
- **LLVM (`llc` y `lld`)** en el `PATH` (por ejemplo `llvm-23` + `lld-23` en Debian/Ubuntu, o `pkg install rust` en Termux, que incluye `llc` y `ld.lld`).
- **OpenSSL** en el `PATH` si utilizas `zen apk` para generar/leer keystores y firmar APK v2.

## Compilación rápida

```bash
# Compilar CLI (zen)
cargo build --release

# Compilar IDE nativo (zen-ide)
cargo build --release --manifest-path zen-ide/Cargo.toml
```

## Uso del CLI

```bash
# Ejecutar en la máquina virtual integrada (no requiere LLVM)
./target/release/zen vm examples/Main.zen

# Compilar y ejecutar (usa VMZ si no hay linker nativo disponible)
./target/release/zen ejecutar examples/Main.zen

# Generar LLVM IR con el backend experimental escrito en Zen
./target/release/zen llvm-zen examples/LLVMImportMain.zen examples/LLVMImportModule.zen

# Generar, ensamblar, enlazar y ejecutar el backend escrito en Zen (Linux x86_64)
./target/release/zen llvm-zen --run examples/LLVMImportMain.zen examples/LLVMImportModule.zen

# Pasar argumentos al programa generado después de `--`
./target/release/zen llvm-zen --run examples/LLVMImportMain.zen examples/LLVMImportModule.zen -- zen-backend-argument

# Bootstrap: compilar las fuentes confiables del compilador omitiendo su autochequeo semántico
./target/release/zen llvm-zen --bootstrap --run examples/SelfHostCompiler.zen -- \
  examples/LLVMImportMain.zen examples/target/GeneratedByZenSelfHost.ll examples/LLVMImportModule.zen

También pueden omitirse los módulos explícitos: `llvm-zen` descubre recursivamente los archivos `.zen`
registrados desde el archivo de entrada, incluidos los declarados mediante `Registrar` e `importar`.

# Compilar para un target específico
./target/release/zen compilar examples/Main.zen --target linux64
./target/release/zen compilar examples/Main.zen --target windows64

# Generar APK Android firmado (arm64-v8a, armeabi-v7a, x86_64)
./target/release/zen apk examples/Main.zen

# Compilar proyecto con Make.mz (HZ)
./target/release/zen mz examples/Make.mz
```

## Manifiesto universal (`Manifest.zm`)

Al compilar (`zen compilar` / `zen apk`) o crear un proyecto (`zen nuevo`), Zen lee `Manifest.zm` (o genera uno por defecto automáticamente si no existe) para configurar el nombre, identificador de paquete, versión, orientación y permisos en cada plataforma destino:

- **Android (`.apk`):** inyecta `<uses-permission>`, `package`, `versionCode`, `versionName`, `minSdkVersion`, `targetSdkVersion` y `screenOrientation` directamente en el `AndroidManifest.xml` binario.
- **Windows / macOS / Linux / WASM:** emite `app_zen.exe.manifest`, `Info.plist`, `app_zen.desktop` y `manifest.webmanifest`.

```ini
nombre "MiAppZen"
paquete "com.ejemplo.miapp"
version "1.0"
codigo_version 1
orientacion "auto"

[permisos]
internet
camara
vibracion
```

## Ejemplo mínimo en Zen

```zen
Lenguaje "español"
Plataforma "Linux, Windows, Android"

funcion principal():
    abrir_ventana(320, 180, "Zen VGZ")
    dibujar_rect(24, 24, 272, 132, 16, 185, 129)
    dibujar_texto(40, 76, "HOLA ZEN!", 3, 11, 15, 23)
    renderizar_ventana()
    retornar 0
```

## Frontend experimental escrito en Zen

El frontend experimental vive organizado en `src/core/frontend/` (`lexer.zen`, `parser.zen` y `semantic.zen`), con generación de código en `src/core/codegen/zen.zen` y el backend LLVM en `src/core/backend/llvm.zen`. Cada módulo declara un alias `Registrar` (`ZenLexer`, `ZenParser`, `ZenSemantic`, `ZenCodegen` o `ZenLLVM`) para que otros archivos lo importen por nombre en lugar de depender de una ruta relativa. El frontend construye el AST, realiza comprobaciones iniciales y puede emitir código fuente Zen para el subconjunto soportado, preservando imports y directivas de nivel superior. `compilar_archivo_zen` permite leer una entrada, generar el código y escribirlo en otra ruta.

El ejemplo `examples/Codegen.zen` comprueba la generación en memoria y `examples/CodegenFileDriver.zen` prueba la variante archivo-a-archivo; los archivos `examples/Generated*.zen` son muestras generadas y compilables. El driver depende de que el runtime activo tenga operaciones de sistema de archivos disponibles. La generación fuente-a-fuente aún depende del compilador existente; el backend LLVM descrito abajo es independiente y experimental. Ninguna ruta está conectada al CLI de Zen ni sustituye los comandos de MakeZ/MZ.

`src/core/backend/llvm.zen` añade un backend LLVM experimental para un subconjunto deliberadamente pequeño: varias funciones con parámetros y llamadas, con valores enteros/booleanos/flotantes/texto, variables locales, operaciones escalares, condicionales, bucles `mientras`/`para`, `mostrar` y `retornar`. El wrapper nativo propaga el valor retornado por `principal` entero como código de salida del proceso. Los booleanos se representan internamente como enteros y se muestran como `true`/`false`, igual que en VMZ. Los flotantes admiten literales, variables, parámetros y retornos `f64`, aritmética `+`, `-`, `*`, `/` y comparaciones; no admiten módulo ni `mostrar` mientras el runtime `no_std` carezca de esas operaciones. El soporte de texto incluye literales, variables locales tipadas o inferidas, asignación, parámetros y retornos de funciones, concatenación con `+`, igualdad/desigualdad, orden lexicográfico UTF-8 y `mostrar` (también con escapes y UTF-8). Las listas admiten literales de enteros/booleanos, indexación de lectura y escritura, y las operaciones runtime `longitud`, `agregar_elemento` y `sacar_elemento`; aún no admiten listas anidadas ni elementos texto/flotantes. La rutina `no_std` devuelve cero para índices fuera de rango (VMZ, en cambio, informa un error). El backend también baja las primitivas de cadenas, archivos, argumentos CLI y procesos disponibles en el runtime, como `longitud_cadena`, `subcadena`, `leer_archivo`, `escribir_archivo`, `obtener_arg` y `ejecutar_comando`. Admite estructuras con campos enteros, booleanos, flotantes, texto o listas; pueden construirse, leerse, modificarse y pasarse a funciones, pero aún no anidarse ni retornarse desde funciones.

Los imports se resuelven por alias `Registrar` mediante `compilar_proyecto_llvm`, si el llamador proporciona las fuentes registradas, o `compilar_archivos_proyecto_llvm`, si proporciona las rutas de los módulos. No hay descubrimiento automático de módulos y `compilar_fuente_llvm` individual sigue rechazando imports. `examples/LLVMBackend.zen` genera `target/GeneratedSelfHost.ll` y `target/GeneratedImport.ll`, y ejercita listas, estructuras, imports, archivos, argumentos CLI y ejecución de procesos; el IR se verifica con `llvm-as`/`llc` y se enlaza con el runtime `no_std` existente. El backend aún no está integrado al CLI ni compila el frontend completo: es un primer paso experimental hacia un compilador escrito en Zen, no un bootstrap.

