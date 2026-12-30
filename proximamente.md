# Próximamente — Hoja de ruta completa de Zen Lang (`src/`)

Este documento reúne **absolutamente todo** lo que falta por mejorar, completar y migrar en el compilador puro en Zen (`zen-lang-repo/src/`, sin modificar `src_rust/`), incluyendo la comparación real contra los repositorios originales en Rust (`arxi`, `forja3d`, `forja3d-physics`).

**Estado actual estimado del compilador vs Rust (sin ecosistema): revisado en código (`~68–74 / 200` donde `100` = `rustc` en producción; `~46–54 / 200` con ecosistema).** *(Ya conectado: `mir_bridge.zen` en `ZenLLVM`, `instrumentar_seguridad_ir_llvm` + DWARF `!DISubprogram`/`!DILocation` sin warnings de LLVM 23 en `LLVMZ/mod.zen`, `ZenIRVerifier` con `defs_dup`/`overflow`/`null`/`dwarf`, `ZenParserMatchExpr` completo (guardas, rangos `..=`/`..`, `u8`, booleanos, tuplas, brazos inalcanzables), `ZenBorrow/Polonius-CFG` (`borrow.zen`, `borrow_p1..p7.zen`) con carga inter-modular de firmas, HRTB `for<'a>`/`para<'a>`, inferencia automática de varianza en structs genéricos, solver Polonius-lite por punto fijo sobre CFG MIR, slices disjuntos y movimiento parcial completo, fix de `sino si` en `VMZ` (**6/6 VMZ y 6/6 LLVMZ**), y bootstrap reproducible **Stage 2 == Stage 3 == Stage 4** bit-a-bit bajo `ulimit -v 786432`).*

---

## 1. Compilador Core: Sistema de tipos, genéricos y rasgos (`src/core/`)

Ya implementado en `src/`:
- Anchos exactos `i8..u128`, `f32`, `f64`, rangos de literales, covarianza `&mut T -> &T` (`expr.zen`, `semantic.zen`).
- Coherencia de rasgos, métodos/aridades/retornos con `Self`/`Mismo`, super-rasgos, bounds `<T: Rasgo>`, *orphan rules* para rasgos builtin sobre primitivos, aridad de GATs (`generics.zen`).
- Monomorfización multiparámetro, `Self::AssocType`, `impl<T>`, macros `regla_macro!`/`macro_rules!` multi-patrón con repeticiones `$(...),*`/`$(...)+` y `#[derivar(Mostrar, Igualdad, Orden, Clonar, Defecto)]` (`desugar.zen`).

**Lo que falta:**
- [ ] **Subtipado completo de varianza** (covarianza, contravarianza e invarianza) sobre structs genéricos anidados y parámetros de funciones.
- [ ] **Coherencia global / *orphan rules* entre paquetes externos** (cuando un paquete Zelibrs implementa un rasgo de otro paquete).
- [ ] **Inferencia de tipos estilo Hindley-Milner completa** en lugar de inferencia local/por pasadas (lambdas complejas, genéricos encadenados sin anotar).
- [ ] **Tipos de orden superior (HRTB `for<'a>`) y GATs completos** con bounds `where` dependientes del parámetro genérico asociado *(validación de cabeceras `for<'a>`/`para<'a>` y escape de retorno ya añadida en `borrow_p7.zen`; falta resolución completa en el checker/backend de traits).*
- [ ] **CTFE completo (evaluación `const fn` en compilación)** ejecutando MIR/AST constante durante el chequeo de tipos (tamaños de arreglos `[T; N]`, *const generics*).
- [ ] **Macros higiénicas reales sobre `TokenTree`** (evitar captura accidental de identificadores locales) y **proc-macros** (`derive`, `attribute`, `function-like`).
- [ ] **Tipos de estado / `impl Trait` en posición de argumento y retorno** con resolución unificada en backend.
- [x] **Exhaustividad completa de `match`/`coincidir`** incluyendo guardas `si`/`if`, rangos numéricos fusionables (`..=`/`..`, cobertura `u8`), booleanos, comodín de tuplas, deduplicación de variantes y detección de `brazos_inalcanzables` (`src/core/parser/match_expr.zen`, `tests/match_exhaustiveness_test.zen` **PASS en VMZ y LLVMZ**; pendiente conectar en todos los sitios de `semantic.zen` para tuplas anidadas arbitrarias).
- [ ] **Reemplazar análisis basado en líneas/texto** de `generics.zen`/`desugar.zen` por pases puros sobre AST/HIR tipado.

---

## 2. Seguridad de memoria, MIR y Backend LLVM (`src/core/`, `src/LLVMZ/`)

Ya implementado en `src/`:
- CFG MIR con bordes `if`/`else if`/`else` y ciclos (`mientras`/`para`/`bucle`), alcanzabilidad BFS, NLL extendido a ciclos y detección XOR de movimientos condicionales (`mir.zen`, `mir_verify.zen` con flujo inter-bloque MUST/MAYBE).
- Borrow Checker `ZenBorrow/Polonius-CFG` (`borrow.zen`, `borrow_p1..p7.zen`, ~82–86/100 vs `rustc`): solver **Polonius-lite por punto fijo** sobre `BloqueBasicoMIR`, **carga inter-modular de firmas y structs (`importar "..."`, incluyendo transitivos)**, **validación HRTB (`for<'a>`/`para<'a>`)**, **inferencia automática de varianza en structs genéricos de usuario (covarianza/invarianza/contravarianza propagada)**, slices numéricos disjuntos (`[0..2]` vs `[2..4]`), error de valor completo tras movimiento parcial, firmas inter-procedurales `FnSigOwn`, escape `Vec<&local>`, escape directo `retornar Guard(&local)`, guards estáticos de `RefCell`/`RwLock`, invarianza de contenedores genéricos, `impl<'a>`, représtamos, *two-phase borrows*, Drop-Check LIFO, *deref-move* (`E0507`), closures `Fn`/`FnMut`/`FnOnce`, fix de cabeceras `*entero` y `Send`/`Sync` estructural (**76/76 casos + 6/6 pruebas VMZ + 6/6 pruebas LLVMZ + 0 falsos positivos en 199 archivos del compilador**).
- Elaboración LIFO de drops en `raii.zen` (incluyendo `retornar`/`romper`/`continuar`) y subcomando `zen raii-ir`.
- Runtime LLVM IR de smart pointers (`%zen.Rc`, `%zen.Arc` atómico con `acq_rel` + `fence acquire`, `%zen.Mutex` con `cmpxchg`, `%zen.RefCell`) con enlace automático en `LLVMZ/mod.zen`.
- **Instrumentación de seguridad conectada en debug (`LLVMZ/mod.zen` → `instrumentar_seguridad_ir_llvm`):** trampas de overflow (`@llvm.{sadd,ssub,smul}.with.overflow.{i8..i128}` → `@zen_rt_panic_overflow()`), división/módulo por cero en **`sdiv`/`srem`/`udiv`/`urem`** (`@zen_rt_panic_div_zero()`), trampa **`INT_MIN / -1`**, declaraciones deduplicadas automáticas, y remapeo SSA multi-arista de `phi` (incluyendo `, %lbl]` y `, %lbl ]`).
- **`mir_bridge.zen` conectado al backend activo (`ZenLLVM` / `llvm.zen` y `llvm_p7.zen`):** `alloca`s con alineación explícita (`alineacion_llvm_de_tipo_ir`) y declaraciones de intrinsics signed/unsigned `i64`.
- Lowering **`MIR -> LLVM 23 IR`** (`bajar_mir_a_llvm_ir`, subcomando `zen mir-ir <archivo.zen>`) con tipos de ancho exacto (`i8..i128`, `f32`, `f64`, `i1`, `ptr`), allocas, **operaciones binarias reales**, **`%__zen_ret_slot`**, **materialización de `%__drop_flag_*`**, helper de *bounds check* (`emitir_chequeo_limites_slice_ir`) y metadatos DWARF con **`!dbg !N` / `!DILocation` por instrucción**.
- Helpers LLVM IR de **aritmética sin signo comprobada (`uadd`/`usub`/`umul.with.overflow`), `wrapping_*` y `saturating_*`** (`zen arith-ir`).

**Lo que falta:**
- [ ] **Reemplazar el emisor principal AST→LLVM** (`core/backend/llvm.zen`) por el pipeline completo `AST -> HIR -> THIR -> MIR -> LLVM IR` con resolución total de llamadas y expresiones complejas.
- [ ] **Extender *drop flags* y destructores `Drop::soltar` al emisor principal AST→LLVM** (ya materializados en `mir-ir`) con tracking de propiedad/alias para no producir *double-free*.
- [ ] **Chequeo de límites de arreglos/slices en el emisor principal** e integración directa de `checked_*`/`wrapping_*`/`saturating_*` desde sintaxis de usuario (helper IR `emitir_chequeo_limites_slice_ir` ya listo en `mir_llvm_ops.zen`).
- [ ] **Soundness formal de regiones (inferencia Hindley-Milner completa, instanciación HRTB en sitios de llamada, fuzzing)** y soporte sintáctico de `*r = ...` / `&mut w.a` inline en `VMZ`/`stage0`.
- [ ] **Unwinding / `Result<T, E>` nativo con operador `?`**, backtraces legibles en pánico y `#[no_panic]` opcional *(nota: el backend LLVM 23 ya mangla funciones como `@zen_fn_<N>` y falta alinear `verificar_no_panic_ir` al mapeo de nombres manglados)*.
- [x] **Adjuntar `!DISubprogram` únicos y ubicaciones `!DILocation` por llamada** en el emisor dev (`safety_pass.zen` + `LLVMZ/mod.zen`, `ir_verifier.zen` reportando `dwarf=10`, **0 warnings de LLVM 23**; pendiente extender `!DILocation` línea a línea por cada instrucción).
- [ ] **Optimización de layout y nichos completa** para enums con carga útil (`Option<NonZeroU64>`, `Result<Box<T>, E>`) en el backend real, no solo en `ir_types.zen`.
- [ ] **Tipos nativos `i8..u128` y `f32` reales en `core/backend/llvm.zen`** (hoy `mir-ir` ya los mapea e `instrumentar_seguridad_ir_llvm` ya los instrumenta, pero el emisor principal baja casi todo a `i64`/`double`/`ptr`).
- [ ] **LTO (Link-Time Optimization), PGO y compilación paralela real de unidades LLVM** con caché incremental por función/módulo (estilo incr-comp de `rustc`).
- [ ] **Mangling de símbolos estable y ABI C completa** (`extern "C"`, structs por valor `sret`/`byval`, callbacks).

---

## 3. Concurrencia, Async y Runtime `no_std` (`src/LLVMZ/`)

Ya implementado en `src/`:
- Auto-traits `Send`/`Sync` validados en `expr.zen` y `borrow.zen`.
- Primitivas atómicas (`atomicrmw`, `cmpxchg`, `fence`) en `emit_expr.zen`.
- **`futex`** Linux x86_64 (`syscall 202`), **`epoll`/`nanosleep`** (`291`/`233`/`232`/`35`), **`clone`/`sched_yield`** (`56`/`24`), canal atómico **`mpsc` ring-buffer**, canal **`broadcast`** multi-suscriptor, **`RwLock`**, **`OnceLock`**, **`Barrier`**, **`Oneshot`**, **`Condvar`** (futex), **`ThreadHandle`** (`spawn`/`park`/`unpark`/`join`) y **reactor `epoll` integrado en el executor** (`zen_async_poll_with_epoll`) en `collections_ir.zen` con enlace automático deduplicado en `LLVMZ/mod.zen` (`zen async-ir`, `zen epoll-ir`, `zen sync-ir`, `zen reactor-ir`).
- **Asignador de memoria multihilo en Linux x86_64** (`@zen_alloc_lock` spinlock atómico protegiendo `@zen_slab_ptr`, `@zen_slab_rem`, `@zen_free_lists` y cachés de texto en `rt_linux_sys.zen`, tag `nostd-v2-mt-reactor`).

**Lo que falta:**
- [x] **Handle de hilos OS Linux x86_64 (`clone`), `CreateThread` en Windows, `pthread` en macOS/Android y pool work-stealing multi-cola** (`rt_worksteal_io.zen`, `rt_windows_concur.zen`, `rt_macos.zen`, `rt_portable_android_io.zen`; comando `zen worksteal-ir`).
- [x] **Reactor `epoll` integrado en el executor + bindings `io_uring` (Linux), `IOCP` (Windows) y `kqueue` (macOS)** (`rt_worksteal_io.zen`, `zen io-uring-ir`, `zen iocp-ir`, `zen kqueue-ir`).
- [x] **Canal `broadcast` atómico + `RwLock`/`Barrier` con bloqueo `futex` bajo contención** (`@zen_rwlock_futex_*`, `@zen_barrier_futex_*` en `zen sync-futex-ir`).
- [x] **Transformación de `async fn` / `await` a máquinas de estado en LLVM IR** (`rt_arena_async.zen`, `zen async-sm-ir`; pendiente reemplazar completamente el desugaring en texto dentro del emisor AST→LLVM heredado).
- [x] **E/S nativa WASI Preview 1 en WASM** (`path_open`, `fd_close`, `fd_filestat_get`, `path_create_directory`, `path_unlink_file`, `environ_get` en `rt_wasm.zen`; pendiente `list_dir`/`fd_readdir` y pruebas end-to-end por plataforma).
- [x] **Arenas per-thread (`@zen_tls_arena_get`/`@zen_arena_alloc`/`@zen_arena_reset`)** sin contención sobre `@zen_alloc_lock` (`rt_arena_async.zen`, `zen arena-ir`).
- [x] **Contador/rastreador de fugas (`@zen_rt_alloc_tracked`, `@zen_rt_free_tracked`, `@zen_rt_leak_check`)** para binarios compilados (`zen leak-ir`; pendiente integrarlo automáticamente en `ZenVM`).

---

## 4. Tooling, LSP, `mazen` y Autosuficiencia

Ya implementado en `src/`:
- Soporte dual `principal`/`main`, bilingüe ES/EN (`traduct`), `mazen build --release` multi-plataforma según `Make.mz`, `plataformas_debug`/`plataformas_release`, default a plataforma actual, solicitud explícita de clave de keystore APK.
- `zen lsp-check`, `zen lsp-symbols`, `zen lsp-hover`, `zen lsp-def`, `zen lsp-complete`, `zen lsp-fmt`, `zen lsp-actions` y servidor JSON-RPC `zen lsp-stdio` (`initialize`, `diagnostic`, `documentSymbol`, `hover`, `definition`, `completion`, `formatting`, `codeAction`, caché en memoria para `didOpen`/`didChange`, `didSave`, `shutdown`/`exit` y respuesta con `Content-Length` cuando el cliente usa framing).

**Lo que falta:**
- [ ] **LSP completo (nivel `rust-analyzer`):**
  - [x] *Framing* de salida `Content-Length: N\r\n\r\n` auto-detectado (pendiente lectura exacta por bytes multi-línea en `stdin`).
  - [x] Estado en memoria para `didOpen`/`didChange` completo (sin requerir guardar en disco; pendiente edición por rangos incrementales).
  - [x] `textDocument/hover` básico (firma y línea de declaración; pendiente inferencia de tipos por expresión).
  - [x] `textDocument/definition` básico en el archivo actual (pendiente resolución cruzada multi-archivo, `references` y `rename`).
  - [x] `textDocument/completion` básico (palabras clave bilingües ES/EN + símbolos del documento; pendiente campos de structs/métodos de traits).
  - [x] `textDocument/formatting` y `textDocument/codeAction` básicos (tabs/espacios y bloque `inseguro:`; pendiente *inlay hints* y *quick fixes* semánticos).
- [ ] **Compilador 100% autosuficiente (toolchain embebido):**
  - Empaquetar/distribuir `libLLVM` + `ld.lld` (o un emisor ELF/PE/Mach-O/DEX propio a futuro).
  - Empaquetar o reemplazar `javac`/`kotlinc`/`keytool`/`aapt2`/`d8` para compilar y firmar APKs Android sin depender de instalaciones externas.
  - [x] Verificación real end-to-end de **auto-hospedaje (bootstrap stage 0 → stage 1 → stage 2 == stage 3 == stage 4 bit-a-bit idénticos)**.
- [ ] **Zelibrs / `mazen`:**
  - Registro remoto con checksums SHA-256, lockfile `Make.lock`, resolución semántica de versiones (SemVer), *workspaces* multi-paquete y caché local.
  - **Depurador, profiler y benchmarks** (`mazen bench`, `mazen doc` generador de documentación HTML/MD).
- [ ] **Tests automáticos del compilador en CI:** suite completa ejecutando `zen` compilado nativamente contra `tests/` (compilar y correr cada prueba en Linux/Windows/Android/WASM).
- [ ] **Idea futura (Zelibrs opcional):** mini lenguaje bilingüe sencillo que compile a bytecode Android DEX idéntico al generado por Kotlin al empaquetar un APK.

---

## 5. Migración de subsistemas desde Rust (`arxi`, `forja3d`, `forja3d-physics`)

| Módulo Zen | Líneas hoy | Origen en Rust | Líneas en Rust | Estado |
|---|---:|---|---:|---|
| `src/FZ/` | ~2,630 (12 arch.) | `forja3d-physics/src/` | 7,705 (27 arch.) | ~46% portado (+BVH mesh/contacts) |
| `src/VMZ/` | ~1,405 (7 arch.) | Intérprete propio | — | Completo para Zen |
| `src/3DZ/` | 360 → ampliado | `forja3d/src/` + `arxi/src/scene/` | 39,528 (123 arch.) | Base math + escena mejorada |
| `src/VGZ/` | 270 (1 arch.) + IR | `arxi/src/{platform,backend,ui2d,graph,resources}/` | 24,036 (116 arch.) | Framebuffer software / PPM |
| `src/SZ/` | 59 → ampliado | `arxi/src/shaders/` + `shader_preprocessor.rs` | ~700 (7 arch.) | Biblioteca PBR/Post/Sky/UI2D/Compute |
| `src/RZ/` | 59 → ampliado | Sin crate de red subido | — | Syscalls socket + HTTP/1.1 puro |

### 5.1 `SZ` — Shaders (origen: `arxi/src/shaders/` y `arxi/src/resources/shader_preprocessor.rs`)
- [x] Biblioteca GLSL multi-target (`DesktopGl110`, `Gles100`, `DesktopGl330`, `DesktopGl430`, `Gles300`, `Gles310`).
- [x] Shaders reales: **PBR** (GGX, Smith, Fresnel Schlick, PCF 3x3 shadow, 8 point lights, 48-bone skinning), **Sky dome** + gizmo lines, **Post-proceso** (bloom extract, blur 9-tap, ACES filmic tonemap + FXAA), **UI2D** (solid, tex, SDF text, rounded SDF box, TTF alpha + variante GLSL 1.10/ES 1.00), **Compute** (partículas, tela Verlet, frustum culling).
- [x] Preprocesador real (`#ifdef`, `#ifndef`, `#else`, `#endif`, `#include` con detección de ciclos y límite de profundidad 16, inyección de `#define`).
- [ ] **Parser / AST real del lenguaje de shaders Zen** que transpile una única fuente Zen a **GLSL / WGSL / HLSL / MSL / SPIR-V**.
- [ ] **Reflexión automática** de *uniforms*, atributos, *bindings* y *layouts* (`std140`/`std430`).
- [ ] **Compilación directa a SPIR-V binario** desde Zen puro (para Vulkan/WebGPU sin `glslang`/`naga`).

### 5.2 `3DZ` — Escena y motor 3D (origen: `arxi/src/scene/` + `forja3d/src/`)
- [x] Núcleo matemático `math_core.zen` (`Vec3`, `Quat`, `Mat4`, `Aabb`, trig/sqrt `no_std`).
- [x] `Camera3D` + `OrbitController3D` (`look_at`, `perspective`, `orthographic`, `view_proj`, órbita con inercia/zoom).
- [x] `DirectionalLight3D` (con matriz de sombra ortográfica *texel-snapped*), `PointLight3D`, `LightRig3D` (`OBSIDIAN_DUSK`, `ARCTIC_STUDIO`, `SOLAR_FORGE`).
- [x] `PbrMaterial3D` (`titanium`, `anodized_gold`, `obsidian_monolith`, `emissive_core`).
- [x] `SceneGraph3D` jerárquico (nodos padre-hijo + propagación de matrices `world`).
- [ ] Portar el resto de `arxi/src/scene/`: `animation.rs`, `camera_rig.rs`, `gizmo.rs`, `ibl.rs`, `particles.rs`, `physics_bridge.rs`, `picking.rs`, `presets.rs`, `shadow_cascade.rs`, `sky.rs`, `terrain.rs`.
- [ ] Portar geometría desde `arxi/src/geometry/`: `bvh.rs`, `curves.rs`, `instancing.rs`, `lod.rs`, `primitives.rs`, `procedural_tex.rs`, `shapes_ext.rs`, `subdivide.rs`, `tangents.rs`.
- [ ] Portar sistemas clave de `forja3d/src/`: cargadores **glTF / OBJ / PNG**, `sculpt.rs`, `topology_bevel.rs`, `navmesh_path_codec.rs`, `behavior_tree.rs`, `dialogue_graph.rs`, `project_codec_part.rs`.
- [ ] *Frustum culling* y `Ray` picking (`mat4_inverse`) exactos desde `arxi/src/math/bounds.rs`.

### 5.3 `VGZ` — Ventanas, RHI, Render Graph y UI2D (origen: `arxi/src/{platform,backend,graph,resources,ui2d}/`)
- [ ] **Plataforma nativa real** (`arxi/src/platform/`): `os_linux_x11.rs` (y Wayland opcional), `os_windows.rs` (Win32), `frame_loop.rs`, `input.rs` (teclado/ratón/scroll/resize), `surface.rs`, `window_host.rs`.
- [ ] **Backends RHI reales** (`arxi/src/backend/`): `cpu_software.rs` (rasterizador de triángulos/z-buffer completo), `gl_loader.rs`/`gl_native.rs`/`gl.rs`, `vulkan.rs`, `dx12.rs`, `metal.rs`, `webgpu.rs`/`webgl2.rs`.
- [ ] **Core RHI y recursos** (`arxi/src/core/` + `resources/`): handles con generación, pools, `buffer`, `texture`, `atlas`, `mipmap`, `render_target`, `pipeline`, `binding`, `sampler_cache`, `tracker`.
- [ ] **Render Graph** (`arxi/src/graph/`): `render_graph.rs`, `pass_scheduler.rs`, `render_queue.rs`, `sort_key.rs`, `command.rs`, `command_validator.rs`, `post_process.rs`, `frame_profiler.rs`, `pipeline_cache.rs`.
- [ ] **UI2D completa** (`arxi/src/ui2d/`): `ttf_font.rs`, `sdf_font.rs`, `font_utf8.rs`, `batch.rs`, `layout.rs`, `dock_layout.rs`, `widgets.rs`, `text_edit.rs`, `multiline_edit.rs`, `theme.rs`, `gpu_renderer.rs` (y actualizar Zen Studio IDE con esto).

### 5.4 `FZ` — Física (origen: `forja3d-physics/src/`, 7,705 líneas)
Ya portado (~46%): `geom`, `broadphase`, `bvh`, `body`, `manifold`, `collide_ext`, `joints`, `character`, `softbody`, `sph_fluid`, **CCD (`sphere_cast` + `ccd_step`)**, **queries (`raycast_ex`, `sensor_overlaps`, `overlap_sphere`)** en `src/FZ/mod.zen`, y **mallas triangulares BVH (`mesh_query.zen`)**.

**Lo que falta portar desde `forja3d-physics/src/`:**
- [x] `physics_sweep.rs` (base analítica + `fz_mesh_sphere_cast_bvh` en `mesh_query.zen`).
- [x] `physics_mesh_contacts.rs` y `physics_mesh_query.rs` (`src/FZ/mesh_query.zen`: `fz_is_point_inside_closed_mesh`, `fz_closest_interior_escape`, `fz_mesh_point_penetration`, `fz_mesh_raycast_bvh`, `fz_mesh_sphere_cast_bvh`, `fz_mesh_push_contact_dedup`, `fz_collect_mesh_vs_mesh_contacts`; falta detección de *open shell* con BTreeMap e integración automática dentro de `physics_world_step`).
- [x] `physics_queries.rs` (base: `physics_world_raycast_ex` con OBB/cápsula/`ignore_body`, `physics_world_sensor_overlaps` y `physics_world_overlap_sphere`; faltan filtros de capas/máscaras y raycast de malla).
- [ ] `physics_contact_collect.rs` y `physics_solver.rs` — *warm starting*, *contact caching* y solver iterativo completo.
- [ ] `presets.rs` y `presets_ragdoll.rs` — presets listos de escena y **ragdolls** articulados.
- [ ] `softbody_coupling.rs` y refinamiento de `fluid_sph_step.rs` — acoplamiento bidireccional entre *soft bodies*, fluidos y cuerpos rígidos.
- [ ] Portar los tests de validación (`physics_tests.rs`, `physics_phase2_ccd_tests.rs`, `physics_mesh_ramp_tests.rs`, `fluid_sph_tests.rs`, `softbody_tests.rs`).

### 5.5 `RZ` — Red y HTTP (sin crate Rust original en el repo)
- [x] Syscalls Linux x86_64 completas en IR (`socket`, `connect`, `bind`, `listen`, `accept`, `sendto`, `recvfrom`, `shutdown`, `setsockopt`, `close`).
- [x] Parser/builder HTTP/1.1 puro en Zen (`parsear_url_rz`, `construir_peticion_http_rz`, `parsear_respuesta_http_rz`), empaquetador IPv4 (`empacar_ipv4_entero_rz`) y codificación de `sockaddr_in`.
- [ ] **Resolver DNS puro en Zen** (UDP puerto 53 + lectura de `/etc/hosts` y `/etc/resolv.conf`).
- [ ] **Cliente y servidor TCP/UDP ejecutables en `no_std`** (eliminando la dependencia de `curl` y `bash /dev/tcp` en `http_get_rz` y `probar_tcp_rz`).
- [ ] **Soporte HTTP/1.1 *chunked transfer encoding*, redirecciones 301/302 y *keep-alive***.
- [ ] **TLS 1.3** (mínimo X25519 + HKDF + ChaCha20-Poly1305/AES-GCM para HTTPS real sin OpenSSL).
- [ ] **WebSockets (RFC 6455)** y **HTTP/2** opcionales.
- [ ] **Equivalente de sockets para Windows (Winsock2)** en `rt_windows`.

### 5.6 `VMZ` — Intérprete Zen (`src/VMZ/`)
- [x] Ejecución completa del lenguaje, estado, colecciones, *closures* y *builtins* (corregido salto del nodo envoltorio `sino_si` en `src/VMZ/mod_p3.zen`; **6/6 pruebas VMZ PASS** incluyendo `pipeline_cfg_test.zen`).
- [ ] **Compilar a bytecode compacto en VM** (en vez de caminar AST) para acelerar `zen vm` y `zen test`.
- [ ] **Depurador paso a paso** (*breakpoints*, inspección de variables, *stack trace* con archivo y línea).
- [ ] **Paridad exacta de semántica** entre `VMZ` y el backend `LLVMZ` (mismos códigos de error, overflow en debug y soporte de *smart pointers*/`async`).

---

## 6. Orden recomendado de ejecución

1. **Inmediato (alto impacto):** Terminar `SZ`, `3DZ` y `RZ` base *(iniciado en esta sesión)* → completar `FZ` (`sweep`/CCD + `mesh_contacts` + `presets_ragdoll`).
2. **Core del compilador hacia 85/100:** `MIR -> LLVM IR` unificado, anchos reales `i8..u128`/`f32` en `backend/llvm.zen`, *drop flags* automáticos seguros, DWARF básico y `Result`/`?`.
3. **Concurrencia real hacia 90/100:** *alloc* thread-safe, hilos OS (`clone`/`CreateThread`), `epoll`/`io_uring` y `mpsc`/`RwLock`.
4. **Tooling hacia 95/100:** LSP con `Content-Length` + `didChange` en memoria + *hover*/*go-to-def*/*completion*, bootstrap reproducible y `mazen` con lockfile/SemVer.
5. **Motor gráfico nativo (`VGZ`):** `platform/` X11/Win32 + `backend/cpu_software.rs` + `ui2d/` + OpenGL/Vulkan.
