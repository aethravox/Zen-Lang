use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use zen_lang::core::translate::translate_zen_source;
use zen_lang::core::Lang;
use zen_lang::hz::apk::build_android_apk_with_manifest;
use zen_lang::hz::manifest::{emit_platform_manifest, load_or_create_app_manifest};
use zen_lang::hz::registry::{
    clear_credentials, ensure_target_installed, extract_json_string, get_registry_url,
    global_bin_dir, install_global_package, install_target_module, list_installed_summary,
    publish_project, save_credentials, save_registry_url, search_registry, uninstall_global_item,
    ALL_TARGET_GROUPS,
};
use zen_lang::hz::{
    add_dependency_to_manifest, expand_workspace_members, find_manifest, parse_make_zen,
    resolve_project_dependencies, run_czl, scaffold_new_project,
};
use zen_lang::llvmz::{assemble_link_linux_x64, compile_target, detect_jobs, TargetPlatform};
use zen_lang::load_project_with_deps;
use zen_lang::sz::ZenShader;
use zen_lang::vmz::{execute_programs_with_args, execute_programs_with_args_and_limit, Val};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return;
    }

    let sub = args[0].as_str();
    let rest = &args[1..];

    let exit_code = match sub {
        "compilar" | "build" => cmd_build(rest, false),
        "ejecutar" | "run" => cmd_build(rest, true),
        "llvm-zen" | "backend-zen" => cmd_llvm_zen(rest),
        "check" | "revisar" | "verificar" | "comprobar" => cmd_check(rest),
        "apk" => cmd_apk(rest),
        "vm" => cmd_vm(rest),
        "nuevo" | "new" => cmd_new(rest),
        "agregar" | "add" => cmd_add(rest),
        "instalar" | "install" => cmd_install(rest),
        "desinstalar" | "uninstall" => cmd_uninstall(rest),
        "instalados" | "list" => cmd_list(),
        "target" | "targets" | "plataforma" => cmd_target(rest),
        "czl" | "contar" => cmd_czl(rest),
        "mz" | "make" => cmd_mz(rest),
        "shader" | "sz" => cmd_shader(rest),
        "limpiar" | "clean" => cmd_clean(rest),
        "system" | "sistema" => cmd_system(rest),
        "traducir" | "translate" => cmd_translate(rest),
        "login" | "iniciar-sesion" => cmd_login(rest),
        "logout" | "cerrar-sesion" => cmd_logout(),
        "registro" | "registry" => cmd_registry(rest),
        "publicar" | "publish" => cmd_publish(rest),
        "buscar" | "search" => cmd_search(rest),
        "version" | "--version" => {
            println!(
                "Zen Lang 0.1.0 — Backend: LLVM 23 | Núcleos detectados: {}",
                detect_jobs(None)
            );
            Ok(())
        }
        other => {
            if other.ends_with(".zen") {
                cmd_build(&args, true)
            } else {
                Err(format!(
                    "Subcomando desconocido '{}'. Usa `zen --help`.",
                    other
                ))
            }
        }
    };

    if let Err(err) = exit_code {
        eprintln!("{}", err);
        process::exit(1);
    }
}

fn print_help() {
    println!(
        "Zen Lang (zen) — Compilador bilingüe multiplataforma sobre LLVM 23\n\
\n\
Uso:\n\
  zen compilar <Main.zen> [--target <lista>] [-j <N>] [--rebuild]\n\
  zen ejecutar <Main.zen> [-j <N>]         Compila y ejecuta; usa VMZ si falta un ejecutable nativo\n\
  zen llvm-zen <Main.zen> [modulo.zen...]  Genera LLVM IR con el backend experimental escrito en Zen\n\
                                           Descubre automáticamente módulos registrados si no se indican\n\
                                           Añade --bootstrap para compilar fuentes del propio compilador\n\
                                           Añade --run para ensamblar, enlazar y ejecutar en Linux x86_64\n\
  zen check [Main.zen | carpeta]           Revisa sintaxis, imports y tipos al instante (sin compilar)\n\
  zen apk <Main.zen> [--keystore <ruta>]   Compila para Android (requiere target-android)\n\
  zen vm <Main.zen>                        Ejecuta al instante en la Máquina Virtual VMZ\n\
  zen nuevo <carpeta>                      Crea un proyecto Zen con Main.zen, Make.mz y Manifest.zm\n\
  zen agregar <nombre> <ruta|git|version>  Declara dependencia en Make.mz y la instala en zentarget/\n\
  zen install [<paquete> [ver] | target-X] Instala deps de Make.mz, un módulo global o un target\n\
  zen uninstall <paquete | target-X>       Desinstala un módulo global o plataforma de ~/.zen/\n\
  zen list                                 Lista targets, módulos y binarios instalados\n\
  zen target <list|install|remove> [X]     Gestiona módulos de plataformas (android, windows, etc.)\n\
  zen traducir <español|english> <ruta> [-w]  Traduce código .zen entre español e inglés\n\
  zen system [--user] [--remove]           Instala `zen` globalmente en /usr/local/bin/ (o ~/.local/bin)\n\
  zen login [--token <tok>] [--url <url>]  Guarda tu token de acceso al registro web de Zen\n\
  zen publicar [--url <url>]               Publica el proyecto actual en el registro (repo GitHub)\n\
  zen buscar <consulta> [--url <url>]      Busca paquetes publicados en el registro de Zen\n\
  zen registro [<url>]                     Muestra o configura la URL del servidor de registro\n\
  zen czl [ruta]                           HZ: Contador de Líneas de Zen (ES/EN)\n\
  zen mz [Make.mz]                         HZ: Make Zen automático\n\
  zen shader [wgsl|glsl]                   SZ: Transpila shader de Zen a WGSL o GLSL\n\
  zen limpiar                              Elimina la carpeta zentarget/\n\
\n\
Opciones:\n\
  -j <N>             Núcleos paralelos (ej: -j1, -j4). Si se omite, usa todos ({} disponibles).\n\
  --target           linux, android, android64, android32, android86_64, windows, macos, wasm, all\n\
  --local            (en `zen install target-X`) Activa el target usando LLVM local del sistema\n\
  --keystore         Ruta explícita a un .keystore o .jks\n\
  --keystore-pass    Contraseña del keystore (por defecto prueba 'android' o vacía)\n\
  --no-apk           Solo compila los .so de Android sin empaquetar .apk",
        detect_jobs(None)
    );
}

struct CommonFlags {
    file: Option<PathBuf>,
    targets: Vec<String>,
    jobs: Option<usize>,
    rebuild: bool,
    keystore: Option<PathBuf>,
    keystore_pass: Option<String>,
    no_apk: bool,
    run_native: bool,
    bootstrap: bool,
    extra_args: Vec<String>,
    native_args: Vec<String>,
}

fn parse_common_flags(args: &[String]) -> CommonFlags {
    let mut file: Option<PathBuf> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut jobs: Option<usize> = None;
    let mut rebuild = false;
    let mut keystore: Option<PathBuf> = None;
    let mut keystore_pass: Option<String> = None;
    let mut no_apk = false;
    let mut run_native = false;
    let mut bootstrap = false;
    let mut extra_args: Vec<String> = Vec::new();
    let mut native_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            native_args.extend(args[i + 1..].iter().cloned());
            break;
        } else if a == "-j" && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                jobs = Some(n.max(1));
            }
            i += 2;
            continue;
        } else if let Some(rest) = a.strip_prefix("-j") {
            if let Ok(n) = rest.parse::<usize>() {
                jobs = Some(n.max(1));
            }
            i += 1;
            continue;
        } else if (a == "--jobs" || a == "--nucleos") && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                jobs = Some(n.max(1));
            }
            i += 2;
            continue;
        } else if (a == "--target" || a == "--plataforma") && i + 1 < args.len() {
            for part in args[i + 1].split(',') {
                let p = part.trim();
                if !p.is_empty() {
                    targets.push(p.to_string());
                }
            }
            i += 2;
            continue;
        } else if a == "--keystore" && i + 1 < args.len() {
            keystore = Some(PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        } else if a == "--keystore-pass" && i + 1 < args.len() {
            keystore_pass = Some(args[i + 1].clone());
            i += 2;
            continue;
        } else if a == "--no-apk" {
            no_apk = true;
            i += 1;
            continue;
        } else if a == "--run" || a == "--ejecutar" {
            run_native = true;
            i += 1;
            continue;
        } else if a == "--bootstrap" {
            bootstrap = true;
            i += 1;
            continue;
        } else if a == "--rebuild" || a == "--recompilar" {
            rebuild = true;
            i += 1;
            continue;
        } else if !a.starts_with('-') && file.is_none() {
            file = Some(PathBuf::from(a));
        } else if file.is_some() {
            extra_args.push(args[i].clone());
        }
        i += 1;
    }

    CommonFlags {
        file,
        targets,
        jobs,
        rebuild,
        keystore,
        keystore_pass,
        no_apk,
        run_native,
        bootstrap,
        extra_args,
        native_args,
    }
}

fn find_std_root(entry: &Path) -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Zen-Lang/src"),
        PathBuf::from("src"),
        entry
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("../src"),
    ];
    for c in candidates {
        if c.is_dir() && c.join("3DZ").is_dir() {
            return Some(c);
        }
    }
    None
}

fn resolve_zentarget_root(entry: &Path) -> PathBuf {
    let base = entry.parent().unwrap_or_else(|| Path::new("."));
    if base.as_os_str().is_empty() {
        PathBuf::from("zentarget")
    } else {
        base.join("zentarget")
    }
}

fn resolve_entry_deps(
    entry: &Path,
    zentarget_root: &Path,
    force_refresh: bool,
) -> Result<HashMap<String, PathBuf>, String> {
    let project_dir = entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let pkgs = resolve_project_dependencies(project_dir, zentarget_root, force_refresh)?;
    let mut map = HashMap::new();
    if !pkgs.is_empty() {
        for p in &pkgs {
            let tag = if p.cached { "LOCKED" } else { "DESCARGADO" };
            println!(
                "[HZ · Cargo] [{}] {} ({}: {}, hash {})",
                tag, p.name, p.source_kind, p.source_spec, p.lock_hash
            );
            map.insert(p.name.clone(), p.root_dir.clone());
        }
    }
    Ok(map)
}

fn cmd_apk(args: &[String]) -> Result<(), String> {
    ensure_target_installed("android")?;
    let mut adjusted = args.to_vec();
    if !adjusted
        .iter()
        .any(|a| a == "--target" || a == "--plataforma")
    {
        adjusted.push("--target".to_string());
        adjusted.push("android".to_string());
    }
    cmd_build(&adjusted, false)
}

fn cmd_build(args: &[String], run_after: bool) -> Result<(), String> {
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| PathBuf::from("Main.zen"));
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;

    let project = load_project_with_deps(&entry, std_root.as_deref(), &dep_roots)?;

    let project_dir = entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let manifest_cfg = find_manifest(project_dir).and_then(|p| parse_make_zen(&p).ok());
    let fallback_name = manifest_cfg
        .as_ref()
        .map(|c| c.name.as_str())
        .or_else(|| entry.file_stem().and_then(|s| s.to_str()))
        .unwrap_or("zen_app");
    let app_manifest = load_or_create_app_manifest(project_dir, fallback_name, true)?;
    let zm_origin = if app_manifest.auto_created {
        "creado por defecto"
    } else {
        "leído"
    };
    let zm_path_disp = app_manifest
        .source_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Manifest.zm (memoria)".to_string());
    println!(
        "[HZ · Manifest] {} ({}) | App: \"{}\" ({}) | v{} ({}) | Orientación: {} | Permisos: {}",
        zm_path_disp,
        zm_origin,
        app_manifest.name,
        app_manifest.package_id,
        app_manifest.version,
        app_manifest.version_code,
        app_manifest.orientation,
        app_manifest.permissions.len()
    );

    let target_strings = if !flags.targets.is_empty() {
        flags.targets
    } else if !project.platforms.is_empty() {
        project.platforms.clone()
    } else {
        vec![TargetPlatform::host_default().name().to_string()]
    };

    let targets = TargetPlatform::parse_list(&target_strings);
    fs::create_dir_all(&zentarget_root)
        .map_err(|e| format!("No se pudo crear {}: {}", zentarget_root.display(), e))?;

    let mut host_bin: Option<String> = None;
    let mut android_abis: Vec<(&'static str, PathBuf)> = Vec::new();
    for t in targets {
        let res = compile_target(
            &project.programs,
            &project.checked_map,
            &entry,
            &zentarget_root,
            t,
            flags.jobs,
            flags.rebuild,
        )?;
        println!(
            "[LLVMZ] Target {} ({}) | {} | -j{} | {} ms",
            res.target.name(),
            res.target.triple(),
            res.llvm_version,
            res.jobs_used,
            res.total_ms
        );
        for m in &res.modules {
            let state = if m.cached { "CACHED" } else { "COMPILED" };
            println!(
                "  [{}] {} -> {} ({} ms)",
                state, m.source_path, m.obj_path, m.elapsed_ms
            );
        }
        println!("  => {} ({})", res.output_artifact, res.artifact_kind);

        if t.android_abi().is_none() {
            let target_dir = zentarget_root.join(t.name());
            if let Some(mpath) = emit_platform_manifest(t.name(), &target_dir, &app_manifest) {
                println!("  [HZ · Manifest] => {}", mpath.display());
            }
        }

        if let Some(abi) = t.android_abi() {
            android_abis.push((abi, PathBuf::from(&res.output_artifact)));
        }
        if can_run_native(t, res.is_executable) {
            host_bin = Some(res.output_artifact);
        }
    }

    if !android_abis.is_empty() && !flags.no_apk {
        let explicit_ks = flags.keystore.or_else(|| {
            manifest_cfg
                .as_ref()
                .and_then(|c| c.keystore.as_ref().map(PathBuf::from))
        });
        let ks_pass = flags
            .keystore_pass
            .or_else(|| manifest_cfg.as_ref().and_then(|c| c.keystore_pass.clone()));

        let report = build_android_apk_with_manifest(
            project_dir,
            &zentarget_root,
            &app_manifest,
            &android_abis,
            explicit_ks.as_deref(),
            ks_pass.as_deref(),
        )?;

        let ks_status = if report.keystore_auto_created {
            "Creado automáticamente".to_string()
        } else if report.keystore_matches_count > 1 {
            format!(
                "{} keystores idénticos verificados",
                report.keystore_matches_count
            )
        } else {
            "Keystore existente verificado".to_string()
        };
        println!(
            "[HZ · APK] => {} ({} bytes) | ABIs: {} | ZipAlign: 16KB | Firma: APK v2",
            report.apk_path.display(),
            report.apk_size,
            report.abis.join(", ")
        );
        if report.permissions_count > 0 {
            println!(
                "  [Permisos] {} permiso(s) inyectados en AndroidManifest.xml ({})",
                report.permissions_count, app_manifest.package_id
            );
        }
        println!(
            "  [Keystore] {} ({}) | SHA-256: {}",
            report.keystore_path.display(),
            ks_status,
            report.keystore_fingerprint
        );
        println!("  [DEX] {}", report.dex_mode);
    }

    if run_after {
        if let Some(bin_path) = host_bin {
            println!("--- Ejecución nativa no_std ({}) ---", bin_path);
            let abs_bin = fs::canonicalize(&bin_path).unwrap_or_else(|_| PathBuf::from(&bin_path));
            let run_dir = entry
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let out = Command::new(&abs_bin)
                .args(&flags.extra_args)
                .current_dir(run_dir)
                .output()
                .map_err(|e| format!("Error ejecutando {}: {}", bin_path, e))?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if !out.status.success() {
                return Err(format!(
                    "El binario salió con código {:?}",
                    out.status.code()
                ));
            }
        } else {
            println!("[VMZ Fallback] No se generó un ejecutable Linux x86_64; ejecutando en VMZ:");
            let mut vm_args = vec![entry.to_string_lossy().into_owned()];
            vm_args.extend(flags.extra_args.clone());
            let vm_res = execute_programs_with_args(&project.programs, &vm_args)
                .map_err(|d| project.source_map.format_diagnostic(&d))?;
            for line in vm_res.stdout {
                println!("{}", line);
            }
        }
    }

    Ok(())
}

fn can_run_native(target: TargetPlatform, is_executable: bool) -> bool {
    target.is_host_linux_x64() && is_executable
}

fn zen_text_literal(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

fn zen_string_literal(value: &Path) -> String {
    zen_text_literal(&value.to_string_lossy())
}

fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.contains(&path) {
        paths.push(path);
    }
}

fn cmd_llvm_zen(args: &[String]) -> Result<(), String> {
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| PathBuf::from("Main.zen"));
    let entry_canon = fs::canonicalize(&entry)
        .map_err(|e| format!("No se pudo abrir '{}': {}", entry.display(), e))?;
    let project_dir = entry_canon
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;

    let mut modules = Vec::new();
    let discovered = load_project_with_deps(&entry_canon, std_root.as_deref(), &dep_roots)
        .map_err(|e| format!("Error descubriendo módulos del proyecto: {}", e))?;
    for discovered_program in &discovered.programs {
        let module_path = PathBuf::from(&discovered_program.path);
        let module_canon = fs::canonicalize(&module_path).unwrap_or(module_path);
        if module_canon != entry_canon {
            push_unique_path(&mut modules, module_canon);
        }
    }
    for extra in &flags.extra_args {
        let module = PathBuf::from(extra);
        let module_canon = fs::canonicalize(&module)
            .map_err(|e| format!("No se pudo abrir el módulo '{}': {}", module.display(), e))?;
        push_unique_path(&mut modules, module_canon);
    }

    let output_ir = project_dir.join("target").join("GeneratedZenBackend.ll");
    fs::create_dir_all(output_ir.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| format!("No se pudo crear target/: {}", e))?;
    match fs::remove_file(&output_ir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "No se pudo quitar el IR anterior {}: {}",
                output_ir.display(),
                e
            ))
        }
    }

    let temp_entry = project_dir.join(format!(".zen-llvm-zen-{}.zen", process::id()));
    let mut wrapper = String::new();
    wrapper.push_str("Lenguaje \"español\"\n");
    wrapper.push_str("importar \"ZenLLVM\"\n\n");
    wrapper.push_str("funcion principal():\n");
    wrapper.push_str("    sea modulos: lista = []\n");
    for module in &modules {
        wrapper.push_str("    agregar_elemento(modulos, ");
        wrapper.push_str(&zen_string_literal(module));
        wrapper.push_str(")\n");
    }
    wrapper.push_str(if flags.bootstrap {
        "    sea resultado: lista = compilar_archivos_bootstrap_llvm("
    } else {
        "    sea resultado: lista = compilar_archivos_proyecto_llvm("
    });
    wrapper.push_str(&zen_string_literal(&entry_canon));
    wrapper.push_str(", modulos)\n");
    wrapper.push_str("    si longitud(resultado) != 1:\n");
    wrapper.push_str(
        "        mostrar \"Error: el backend LLVM escrito en Zen no produjo un resultado\"\n",
    );
    wrapper.push_str("        retornar 70\n");
    wrapper.push_str("    si resultado[0].tipo != 21:\n");
    wrapper.push_str("        mostrar resultado[0].detalle\n");
    wrapper.push_str("        retornar 71\n");
    wrapper.push_str("    si escribir_archivo(");
    wrapper.push_str(&zen_string_literal(&output_ir));
    wrapper.push_str(", resultado[0].valor) != 1:\n");
    wrapper.push_str("        mostrar \"Error: no se pudo escribir el LLVM IR generado\"\n");
    wrapper.push_str("        retornar 72\n");
    wrapper.push_str("    mostrar ");
    wrapper.push_str(&zen_text_literal(&format!(
        "LLVM IR generado: {}",
        output_ir.display()
    )));
    wrapper.push('\n');
    fs::write(&temp_entry, wrapper)
        .map_err(|e| format!("No se pudo crear el wrapper LLVM Zen: {}", e))?;

    let result = (|| {
        let project = load_project_with_deps(&temp_entry, std_root.as_deref(), &dep_roots)
            .map_err(|e| format!("Error cargando el backend LLVM escrito en Zen: {}", e))?;
        let vm_result = if flags.bootstrap {
            execute_programs_with_args_and_limit(&project.programs, &flags.native_args, 250_000_000)
        } else {
            execute_programs_with_args(&project.programs, &flags.native_args)
        }
        .map_err(|d| project.source_map.format_diagnostic(&d))?;
        for line in &vm_result.stdout {
            println!("{}", line);
        }
        if let Val::Int(code) = vm_result.exit_val {
            if code != 0 {
                return Err(format!(
                    "El wrapper del backend Zen terminó con código {}",
                    code
                ));
            }
        }
        Ok::<(), String>(())
    })();

    let _ = fs::remove_file(&temp_entry);
    result?;

    if output_ir.is_file() {
        println!("[Zen LLVM] {}", output_ir.display());
        if flags.run_native {
            let native_dir = project_dir.join("target").join("zen-backend-native");
            let binary = assemble_link_linux_x64(&output_ir, &native_dir)
                .map_err(|e| format!("No se pudo construir el binario LLVM Zen: {}", e))?;
            println!("[Zen LLVM Native] {}", binary.display());
            let abs_binary = fs::canonicalize(&binary).unwrap_or_else(|_| binary.clone());
            let run = Command::new(&abs_binary)
                .current_dir(&project_dir)
                .args(&flags.native_args)
                .output()
                .map_err(|e| format!("Error ejecutando {}: {}", binary.display(), e))?;
            print!("{}", String::from_utf8_lossy(&run.stdout));
            if !run.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&run.stderr));
            }
            println!("[Zen LLVM Native Exit] {}", run.status.code().unwrap_or(-1));
        }
        Ok(())
    } else {
        Err(format!(
            "El backend LLVM escrito en Zen no generó {}",
            output_ir.display()
        ))
    }
}

fn cmd_vm(args: &[String]) -> Result<(), String> {
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| PathBuf::from("Main.zen"));
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;
    let project = load_project_with_deps(&entry, std_root.as_deref(), &dep_roots)?;

    let mut vm_args = vec![entry.to_string_lossy().into_owned()];
    vm_args.extend(flags.extra_args.clone());
    let res = execute_programs_with_args(&project.programs, &vm_args)
        .map_err(|d| project.source_map.format_diagnostic(&d))?;
    for line in &res.stdout {
        println!("{}", line);
    }
    println!(
        "[VMZ] Finalizado en {} pasos | Memoria manual: {} allocs, {} frees, {} fugas",
        res.steps, res.manual_allocs, res.manual_frees, res.leaks_detected
    );
    Ok(())
}

fn cmd_new(args: &[String]) -> Result<(), String> {
    let dir_str = args
        .first()
        .ok_or_else(|| "Uso: zen nuevo <nombre_carpeta>".to_string())?;
    let dir = PathBuf::from(dir_str);
    let pkg_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proyecto_zen");
    scaffold_new_project(&dir, pkg_name)?;
    println!(
        "[HZ · Cargo] Proyecto '{}' creado en {}\n  -> Main.zen, Make.mz y Manifest.zm listos.\n  -> Ejecuta: zen ejecutar {}/Main.zen",
        pkg_name,
        dir.display(),
        dir.display()
    );
    Ok(())
}

fn cmd_add(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "Uso: zen agregar <nombre_paquete> <ruta_o_url_git> [--rama <rama>]".to_string(),
        );
    }
    let dep_name = &args[0];
    let target_spec = &args[1];
    let mut git_ref: Option<&str> = None;
    let mut i = 2usize;
    while i + 1 < args.len() {
        if matches!(args[i].as_str(), "--rama" | "--branch" | "--tag") {
            git_ref = Some(args[i + 1].as_str());
            i += 2;
        } else {
            i += 1;
        }
    }

    let project_dir = PathBuf::from(".");
    let manifest = add_dependency_to_manifest(&project_dir, dep_name, target_spec, git_ref)?;
    println!(
        "[HZ · Cargo] Dependencia '{}' agregada en {}",
        dep_name,
        manifest.display()
    );
    let pkgs = resolve_project_dependencies(&project_dir, Path::new("zentarget"), false)?;
    for p in pkgs {
        let tag = if p.cached { "LOCKED" } else { "DESCARGADO" };
        println!(
            "  [{}] {} -> {} (hash {})",
            tag,
            p.name,
            p.root_dir.display(),
            p.lock_hash
        );
    }
    Ok(())
}

fn cmd_install(args: &[String]) -> Result<(), String> {
    let refresh = args.iter().any(|a| a == "--refresh" || a == "--actualizar");
    let local_only = args.iter().any(|a| a == "--local");
    let explicit_url = parse_url_flag(args);

    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--url" || a == "--registry" {
            i += 2;
            continue;
        }
        if !a.starts_with('-') {
            positional.push(a.to_string());
        }
        i += 1;
    }

    // 1. Modo proyecto local (`zen install` sin args o pasando una carpeta existente con Make.mz)
    let is_local_dir = positional
        .first()
        .map(|s| Path::new(s).is_dir() && find_manifest(Path::new(s)).is_some())
        .unwrap_or(false);

    if positional.is_empty() || is_local_dir {
        let project_dir = positional
            .first()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let zentarget_root = project_dir.join("zentarget");
        let pkgs = resolve_project_dependencies(&project_dir, &zentarget_root, refresh)?;
        if pkgs.is_empty() {
            println!("[HZ · Cargo] No hay dependencias declaradas en Make.mz.");
        } else {
            println!(
                "[HZ · Cargo] {} dependencia(s) instaladas y bloqueadas en Zen.lock:",
                pkgs.len()
            );
            for p in pkgs {
                let tag = if p.cached { "LOCKED" } else { "DESCARGADO" };
                println!(
                    "  [{}] {} ({}: {}, hash {})",
                    tag, p.name, p.source_kind, p.source_spec, p.lock_hash
                );
            }
        }
        return Ok(());
    }

    let first = &positional[0];

    // 2. Modo módulo de plataforma (`zen install target-android`, `zen install target-all`, etc.)
    if first.starts_with("target-") || first.starts_with("target_") {
        let raw = first
            .trim_start_matches("target-")
            .trim_start_matches("target_");
        if raw.eq_ignore_ascii_case("all") || raw.eq_ignore_ascii_case("todas") {
            for &g in ALL_TARGET_GROUPS {
                let p = install_target_module(g, local_only, explicit_url.as_deref())?;
                println!("[zen target] '{}' listo en {}", g, p.display());
            }
        } else {
            let p = install_target_module(raw, local_only, explicit_url.as_deref())?;
            println!("[zen target] '{}' instalado en {}", raw, p.display());
        }
        return Ok(());
    }

    // 3. Modo paquete/módulo global (`zen install mi_lib [version]` o `zen install mi_lib@1.1.0`)
    let ver_arg = positional.get(1).map(|s| s.as_str());
    let installed = install_global_package(first, ver_arg, explicit_url.as_deref(), refresh)?;
    let status = if installed.cached {
        "CACHE"
    } else {
        "INSTALADO"
    };
    println!(
        "[HZ · Global] [{}] {} v{} -> {}",
        status,
        installed.name,
        installed.version,
        installed.module_dir.display()
    );
    println!(
        "  -> Ya puedes usar `importar \"{}\"` desde cualquier proyecto sin rutas.",
        installed.name
    );

    // Si tiene punto de entrada ejecutable (`Main.zen` o `Make.mz` entrada con `principal`/`main`), compilar binario global en ~/.zen/bin/
    let entry_file = find_manifest(&installed.module_dir)
        .and_then(|m| parse_make_zen(&m).ok())
        .map(|cfg| cfg.entry)
        .unwrap_or_else(|| installed.module_dir.join("Main.zen"));

    if entry_file.is_file() {
        let std_root = find_std_root(&entry_file);
        let pkg_zentarget = installed.module_dir.join("zentarget");
        if let Ok(dep_roots) = resolve_entry_deps(&entry_file, &pkg_zentarget, false) {
            if let Ok(proj) = load_project_with_deps(&entry_file, std_root.as_deref(), &dep_roots) {
                let has_main = proj
                    .programs
                    .iter()
                    .flat_map(|p| p.functions.iter())
                    .any(|f| f.name == "principal" || f.name == "main");
                if has_main {
                    let host_target = TargetPlatform::host_default();
                    match compile_target(
                        &proj.programs,
                        &proj.checked_map,
                        &entry_file,
                        &pkg_zentarget,
                        host_target,
                        None,
                        false,
                    ) {
                        Ok(build_res) => {
                            if let Ok(bin_dir) = global_bin_dir() {
                                let _ = fs::create_dir_all(&bin_dir);
                                let exe_name = if cfg!(windows) {
                                    format!("{}.exe", installed.name)
                                } else {
                                    installed.name.clone()
                                };
                                let dest_bin = bin_dir.join(&exe_name);
                                if fs::copy(&build_res.output_artifact, &dest_bin).is_ok() {
                                    #[cfg(unix)]
                                    {
                                        use std::os::unix::fs::PermissionsExt;
                                        let _ = fs::set_permissions(
                                            &dest_bin,
                                            fs::Permissions::from_mode(0o755),
                                        );
                                    }
                                    println!(
                                        "  -> Binario compilado en {} (añade {} a tu PATH para ejecutar `{}` directo)",
                                        dest_bin.display(),
                                        bin_dir.display(),
                                        installed.name
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            println!(
                                "  -> Nota: Instalado como librería (no se compiló binario nativo: {})",
                                e
                            );
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

fn cmd_uninstall(args: &[String]) -> Result<(), String> {
    let target = args
        .first()
        .ok_or_else(|| "Uso: zen uninstall <paquete | target-<plataforma>>".to_string())?;
    let msg = uninstall_global_item(target)?;
    println!("[HZ · Global] {}", msg);
    Ok(())
}

fn cmd_list() -> Result<(), String> {
    let summary = list_installed_summary();
    println!(
        "=== Zen Lang — Entorno Modular (Host: {}) ===",
        summary.host_target
    );
    println!("\n[Plataformas / Targets]");
    for (name, installed, note) in summary.targets {
        let mark = if installed { "✓" } else { " " };
        println!("  [{}] {:<10} ({})", mark, name, note);
    }
    println!("\n[Módulos globales (~/.zen/modules/)]");
    if summary.modules.is_empty() {
        println!("  (ninguno)");
    } else {
        for (name, ver, path) in summary.modules {
            println!("  • {} v{} ({})", name, ver, path.display());
        }
    }
    println!("\n[Ejecutables globales (~/.zen/bin/)]");
    if summary.bins.is_empty() {
        println!("  (ninguno)");
    } else {
        for (name, path) in summary.bins {
            println!("  • {} ({})", name, path.display());
        }
    }
    Ok(())
}

fn cmd_target(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "list" || args[0] == "listar" {
        return cmd_list();
    }
    let action = args[0].as_str();
    let local_only = args.iter().any(|a| a == "--local");
    let explicit_url = parse_url_flag(args);
    let target_name = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| {
            "Uso: zen target <list|install|remove> <linux|android|windows|macos|wasm|all>"
                .to_string()
        })?;

    match action {
        "install" | "instalar" | "add" | "agregar" => {
            if target_name.eq_ignore_ascii_case("all") || target_name.eq_ignore_ascii_case("todas")
            {
                for &g in ALL_TARGET_GROUPS {
                    let p = install_target_module(g, local_only, explicit_url.as_deref())?;
                    println!("[zen target] '{}' listo en {}", g, p.display());
                }
            } else {
                let p = install_target_module(target_name, local_only, explicit_url.as_deref())?;
                println!(
                    "[zen target] '{}' instalado en {}",
                    target_name,
                    p.display()
                );
            }
            Ok(())
        }
        "remove" | "uninstall" | "eliminar" | "desinstalar" => {
            let formatted = if target_name.starts_with("target-") {
                target_name.clone()
            } else {
                format!("target-{}", target_name)
            };
            let msg = uninstall_global_item(&formatted)?;
            println!("[zen target] {}", msg);
            Ok(())
        }
        other => Err(format!(
            "Acción desconocida '{}' en `zen target`. Usa: list, install o remove.",
            other
        )),
    }
}

fn cmd_czl(args: &[String]) -> Result<(), String> {
    let paths: Vec<PathBuf> = if args.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        args.iter().map(PathBuf::from).collect()
    };

    let summary = run_czl(&paths)?;
    println!("=== HZ · CZL (Contador de Líneas de Zen) ===");
    for f in &summary.files {
        println!(
            "{} | total: {} | código: {} | comentarios: {} | funciones: {} | ES:{} / EN:{} (cambios: {})",
            f.path,
            f.total_lines,
            f.code_lines,
            f.comment_lines,
            f.functions,
            f.spanish_tokens,
            f.english_tokens,
            f.language_switches
        );
    }
    println!(
        "TOTAL ({} archivos): {} líneas ({} código, {} comentarios, {} blancas) | {} funciones | tokens ES:{} / EN:{}",
        summary.files.len(),
        summary.total_lines,
        summary.total_code,
        summary.total_comments,
        summary.total_blank,
        summary.total_functions,
        summary.total_spanish_tokens,
        summary.total_english_tokens
    );
    Ok(())
}

fn check_single_entry(entry: &Path) -> Result<(usize, usize, usize), String> {
    let std_root = find_std_root(entry);
    let zentarget_root = resolve_zentarget_root(entry);
    let dep_roots = resolve_entry_deps(entry, &zentarget_root, false)?;
    let project = load_project_with_deps(entry, std_root.as_deref(), &dep_roots)?;
    let files = project.programs.len();
    let fns: usize = project.programs.iter().map(|p| p.functions.len()).sum();
    let structs: usize = project.programs.iter().map(|p| p.structs.len()).sum();
    Ok((files, fns, structs))
}

fn collect_zen_files_in_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(
                name,
                ".git" | "target" | "zentarget" | "node_modules" | ".zen"
            ) {
                continue;
            }
            collect_zen_files_in_dir(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("zen") {
            out.push(p);
        }
    }
}

fn cmd_check(args: &[String]) -> Result<(), String> {
    let start = std::time::Instant::now();
    let target_arg = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);
    let target = target_arg.unwrap_or_else(|| PathBuf::from("."));

    if target.is_file() {
        let (files, fns, structs) = check_single_entry(&target)?;
        println!(
            "[Zen Check] OK ({}) — {} archivo(s), {} función(es), {} estructura(s) sin errores ({} ms).",
            target.display(),
            files,
            fns,
            structs,
            start.elapsed().as_millis()
        );
        return Ok(());
    }

    if !target.is_dir() {
        return Err(format!(
            "[Zen Check] No existe el archivo o carpeta '{}'",
            target.display()
        ));
    }

    if let Some(mz_path) = find_manifest(&target) {
        let cfg = parse_make_zen(&mz_path)?;
        if !cfg.workspace_members.is_empty() {
            let ws_dir = mz_path.parent().unwrap_or(&target);
            let members = expand_workspace_members(ws_dir, &cfg.workspace_members);
            let mut total_targets = 0usize;
            for mdir in &members {
                let m_entry = find_manifest(mdir)
                    .and_then(|p| parse_make_zen(&p).ok())
                    .map(|c| c.entry)
                    .unwrap_or_else(|| mdir.join("Main.zen"));
                if m_entry.is_file() {
                    let (files, fns, structs) = check_single_entry(&m_entry)?;
                    println!(
                        "[Zen Check · Workspace] OK ({}) — {} archivo(s), {} función(es), {} estructura(s)",
                        m_entry.display(),
                        files,
                        fns,
                        structs
                    );
                    total_targets += 1;
                } else {
                    let mut zfiles = Vec::new();
                    collect_zen_files_in_dir(mdir, &mut zfiles);
                    for zf in zfiles {
                        let (files, fns, structs) = check_single_entry(&zf)?;
                        println!(
                            "[Zen Check · Workspace] OK ({}) — {} archivo(s), {} función(es), {} estructura(s)",
                            zf.display(),
                            files,
                            fns,
                            structs
                        );
                        total_targets += 1;
                    }
                }
            }
            if cfg.entry.is_file() {
                let (files, fns, structs) = check_single_entry(&cfg.entry)?;
                println!(
                    "[Zen Check · Workspace] OK ({}) — {} archivo(s), {} función(es), {} estructura(s)",
                    cfg.entry.display(),
                    files,
                    fns,
                    structs
                );
                total_targets += 1;
            }
            if total_targets == 0 {
                return Err(format!(
                    "[Zen Check] Workspace '{}' no contiene archivos .zen para verificar.",
                    mz_path.display()
                ));
            }
            println!(
                "[Zen Check] Workspace '{}' OK — {} objetivo(s) verificados ({} ms).",
                cfg.name,
                total_targets,
                start.elapsed().as_millis()
            );
            return Ok(());
        } else if cfg.entry.is_file() {
            let (files, fns, structs) = check_single_entry(&cfg.entry)?;
            println!(
                "[Zen Check] OK ({}) — {} archivo(s), {} función(es), {} estructura(s) sin errores ({} ms).",
                cfg.entry.display(),
                files,
                fns,
                structs,
                start.elapsed().as_millis()
            );
            return Ok(());
        }
    }

    let main_candidate = target.join("Main.zen");
    if main_candidate.is_file() {
        let (files, fns, structs) = check_single_entry(&main_candidate)?;
        println!(
            "[Zen Check] OK ({}) — {} archivo(s), {} función(es), {} estructura(s) sin errores ({} ms).",
            main_candidate.display(),
            files,
            fns,
            structs,
            start.elapsed().as_millis()
        );
        return Ok(());
    }

    let mut zfiles = Vec::new();
    collect_zen_files_in_dir(&target, &mut zfiles);
    if zfiles.is_empty() {
        return Err(format!(
            "[Zen Check] No se encontraron archivos .zen en '{}'",
            target.display()
        ));
    }
    for zf in &zfiles {
        let (files, fns, structs) = check_single_entry(zf)?;
        println!(
            "[Zen Check] OK ({}) — {} archivo(s), {} función(es), {} estructura(s)",
            zf.display(),
            files,
            fns,
            structs
        );
    }
    println!(
        "[Zen Check] {} archivo(s) verificados sin errores ({} ms).",
        zfiles.len(),
        start.elapsed().as_millis()
    );
    Ok(())
}

fn cmd_mz(args: &[String]) -> Result<(), String> {
    let mz_path = args
        .first()
        .map(PathBuf::from)
        .or_else(|| find_manifest(Path::new(".")))
        .unwrap_or_else(|| PathBuf::from("Make.mz"));
    let cfg = parse_make_zen(&mz_path)?;
    println!(
        "=== HZ · MZ (Make Zen): {} v{} ({}) ===",
        cfg.name,
        cfg.version,
        mz_path.display()
    );

    if cfg.run_czl {
        let dir = mz_path.parent().unwrap_or_else(|| Path::new("."));
        let _ = cmd_czl(&[dir.display().to_string()]);
    }

    if !cfg.workspace_members.is_empty() {
        let ws_dir = mz_path.parent().unwrap_or_else(|| Path::new("."));
        let members = expand_workspace_members(ws_dir, &cfg.workspace_members);
        println!(
            "[HZ · Workspace] {} miembro(s) encontrado(s)",
            members.len()
        );
        for mdir in &members {
            let member_cfg = find_manifest(mdir).and_then(|p| parse_make_zen(&p).ok());
            let entry = member_cfg
                .as_ref()
                .map(|c| c.entry.clone())
                .unwrap_or_else(|| mdir.join("Main.zen"));
            if !entry.is_file() {
                continue;
            }
            let mut build_args = vec![entry.display().to_string()];
            let plats = member_cfg
                .as_ref()
                .filter(|c| !c.platforms.is_empty())
                .map(|c| c.platforms.clone())
                .unwrap_or_else(|| cfg.platforms.clone());
            if !plats.is_empty() {
                build_args.push("--target".to_string());
                build_args.push(plats.join(","));
            }
            if let Some(j) = member_cfg.as_ref().and_then(|c| c.jobs).or(cfg.jobs) {
                build_args.push("-j".to_string());
                build_args.push(j.to_string());
            }
            let run_vm = member_cfg.as_ref().map(|c| c.run_vm).unwrap_or(cfg.run_vm);
            cmd_build(&build_args, run_vm)?;
        }
        if !cfg.entry.is_file() {
            return Ok(());
        }
    }

    let mut build_args = vec![cfg.entry.display().to_string()];
    if !cfg.platforms.is_empty() {
        build_args.push("--target".to_string());
        build_args.push(cfg.platforms.join(","));
    }
    if let Some(j) = cfg.jobs {
        build_args.push("-j".to_string());
        build_args.push(j.to_string());
    }
    cmd_build(&build_args, cfg.run_vm)?;

    if cfg.emit_shaders {
        let sh = ZenShader::default_pbr("zen_default");
        let sz_dir = resolve_zentarget_root(&cfg.entry).join("shaders");
        fs::create_dir_all(&sz_dir).map_err(|e| e.to_string())?;
        fs::write(sz_dir.join("default.wgsl"), sh.to_wgsl()).map_err(|e| e.to_string())?;
        fs::write(sz_dir.join("default.glsl"), sh.to_glsl()).map_err(|e| e.to_string())?;
        println!("[SZ] Shaders generados en {}", sz_dir.display());
    }

    Ok(())
}

fn cmd_shader(args: &[String]) -> Result<(), String> {
    let mode = args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "wgsl".into());
    let sh = ZenShader::default_pbr("zen_escena");
    if mode == "glsl" {
        print!("{}", sh.to_glsl());
    } else {
        print!("{}", sh.to_wgsl());
    }
    Ok(())
}

fn cmd_clean(args: &[String]) -> Result<(), String> {
    let target = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("zentarget"));
    if target.exists() {
        fs::remove_dir_all(&target)
            .map_err(|e| format!("Error eliminando {}: {}", target.display(), e))?;
        println!("Carpeta {} eliminada.", target.display());
    } else {
        println!("No existe {}.", target.display());
    }
    Ok(())
}

fn cmd_system(args: &[String]) -> Result<(), String> {
    let mut user_mode = false;
    let mut remove_mode = false;
    let mut custom_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--user" | "--usuario" => user_mode = true,
            "--remove" | "--uninstall" | "--desinstalar" => remove_mode = true,
            "--dir" if i + 1 < args.len() => {
                custom_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            other => {
                return Err(format!(
                    "Opción desconocida '{}' en `zen system`. Usa: zen system [--user] [--dir <ruta>] [--remove]",
                    other
                ));
            }
        }
        i += 1;
    }

    let bin_name = if cfg!(windows) { "zen.exe" } else { "zen" };
    let target_dir = if let Some(dir) = custom_dir {
        dir
    } else if user_mode {
        if let Ok(home) = env::var("HOME") {
            PathBuf::from(home).join(".local").join("bin")
        } else if let Ok(profile) = env::var("USERPROFILE") {
            PathBuf::from(profile).join(".zen").join("bin")
        } else {
            return Err("No se encontró $HOME para instalar en modo usuario.".to_string());
        }
    } else if cfg!(windows) {
        let base = env::var("LOCALAPPDATA")
            .or_else(|_| env::var("USERPROFILE"))
            .map(PathBuf::from)
            .map_err(|_| "No se encontró %LOCALAPPDATA% ni %USERPROFILE%.".to_string())?;
        base.join("Zen").join("bin")
    } else if let Ok(termux_prefix) = env::var("PREFIX") {
        let p = PathBuf::from(termux_prefix).join("bin");
        if p.is_dir() {
            p
        } else {
            PathBuf::from("/usr/local/bin")
        }
    } else {
        PathBuf::from("/usr/local/bin")
    };

    let dest_path = target_dir.join(bin_name);

    if remove_mode {
        if dest_path.exists() {
            fs::remove_file(&dest_path).map_err(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    format!(
                        "Permiso denegado al eliminar {}. Prueba con: sudo zen system --remove",
                        dest_path.display()
                    )
                } else {
                    format!("Error eliminando {}: {}", dest_path.display(), e)
                }
            })?;
            println!("[zen system] Binario eliminado de {}", dest_path.display());
        } else {
            println!(
                "[zen system] No había binario instalado en {}",
                dest_path.display()
            );
        }
        return Ok(());
    }

    let current_exe = env::current_exe()
        .map_err(|e| format!("No se pudo localizar el ejecutable actual: {}", e))?;

    if let (Ok(src_can), Ok(dst_can)) =
        (fs::canonicalize(&current_exe), fs::canonicalize(&dest_path))
    {
        if src_can == dst_can {
            println!(
                "[zen system] `zen` ya está instalado y activo en {}",
                dest_path.display()
            );
            return Ok(());
        }
    }

    fs::create_dir_all(&target_dir).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "Permiso denegado creando {}. Ejecuta con `sudo {} system` o usa `{} system --user`.",
                target_dir.display(),
                current_exe.display(),
                current_exe.display()
            )
        } else {
            format!("No se pudo crear {}: {}", target_dir.display(), e)
        }
    })?;

    let tmp_path = target_dir.join(format!(".zen_install_tmp_{}", process::id()));
    fs::copy(&current_exe, &tmp_path).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "Permiso denegado escribiendo en {}. Ejecuta con `sudo {} system` o usa `{} system --user`.",
                dest_path.display(),
                current_exe.display(),
                current_exe.display()
            )
        } else {
            format!("Error copiando binario a {}: {}", tmp_path.display(), e)
        }
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o755));
    }

    fs::rename(&tmp_path, &dest_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!(
            "Error finalizando instalación en {}: {}",
            dest_path.display(),
            e
        )
    })?;

    println!(
        "[zen system] Instalado correctamente en {}\n  -> La librería estándar (3DZL, VGZL, FZL, etc.) viaja integrada dentro del binario.\n  -> Ya puedes ejecutar `zen` desde cualquier carpeta.",
        dest_path.display()
    );
    if user_mode {
        println!(
            "  -> Asegúrate de que '{}' esté en tu PATH.",
            target_dir.display()
        );
    }
    Ok(())
}

fn cmd_translate(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "Uso: zen traducir <español|english> <archivo_o_carpeta> [-w|--in-place] [--out <ruta>]"
                .to_string(),
        );
    }

    let target_lang = Lang::from_directive(&args[0]).ok_or_else(|| {
        format!(
            "Idioma destino '{}' no reconocido. Usa 'español' (es) o 'english' (en).",
            args[0]
        )
    })?;

    let mut target_path: Option<PathBuf> = None;
    let mut in_place = false;
    let mut out_path: Option<PathBuf> = None;

    let mut i = 1usize;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-w" || a == "--in-place" || a == "--escribir" {
            in_place = true;
        } else if (a == "-o" || a == "--out") && i + 1 < args.len() {
            out_path = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if !a.starts_with('-') && target_path.is_none() {
            target_path = Some(PathBuf::from(a));
        } else {
            return Err(format!("Argumento desconocido '{}' en `zen traducir`.", a));
        }
        i += 1;
    }

    let input =
        target_path.ok_or_else(|| "Falta el archivo o carpeta .zen a traducir.".to_string())?;
    if input.is_dir() {
        if !in_place {
            return Err(
                "Para traducir una carpeta completa usa `-w` / `--in-place` (ej: zen traducir english ./src -w)."
                    .to_string(),
            );
        }
        let mut zen_files = Vec::new();
        collect_zen_files_recursive(&input, &mut zen_files)?;
        if zen_files.is_empty() {
            println!("No se encontraron archivos .zen en {}", input.display());
            return Ok(());
        }
        for f in &zen_files {
            let src = fs::read_to_string(f)
                .map_err(|e| format!("Error leyendo {}: {}", f.display(), e))?;
            let translated = translate_zen_source(&src, target_lang)?;
            fs::write(f, translated)
                .map_err(|e| format!("Error escribiendo {}: {}", f.display(), e))?;
            println!("[traducido -> {}] {}", target_lang.label(), f.display());
        }
        return Ok(());
    }

    let src = fs::read_to_string(&input)
        .map_err(|e| format!("No se pudo leer '{}': {}", input.display(), e))?;
    let translated = translate_zen_source(&src, target_lang)?;

    if in_place {
        fs::write(&input, translated)
            .map_err(|e| format!("Error escribiendo '{}': {}", input.display(), e))?;
        println!("[traducido -> {}] {}", target_lang.label(), input.display());
    } else if let Some(out) = out_path {
        fs::write(&out, translated)
            .map_err(|e| format!("Error escribiendo '{}': {}", out.display(), e))?;
        println!(
            "[traducido -> {}] {} -> {}",
            target_lang.label(),
            input.display(),
            out.display()
        );
    } else {
        print!("{}", translated);
    }

    Ok(())
}

fn collect_zen_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("No se pudo leer {}: {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "zentarget" || name == "target" || name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            collect_zen_files_recursive(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("zen") {
            out.push(p);
        }
    }
    Ok(())
}

fn parse_url_flag(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == "--url" || args[i] == "--registry" {
            return Some(args[i + 1].clone());
        }
        i += 1;
    }
    None
}

fn cmd_login(args: &[String]) -> Result<(), String> {
    let mut token: Option<String> = None;
    let url = parse_url_flag(args);
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--token" || args[i] == "-t") && i + 1 < args.len() {
            token = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        i += 1;
    }

    let final_token = match token {
        Some(t) => t,
        None => {
            print!("Pega tu token de acceso del registro Zen: ");
            io::stdout().flush().map_err(|e| e.to_string())?;
            let mut buf = String::new();
            io::stdin()
                .read_line(&mut buf)
                .map_err(|e| format!("Error leyendo token: {}", e))?;
            buf.trim().to_string()
        }
    };

    let cred_path = save_credentials(&final_token, url.as_deref())?;
    println!(
        "[HZ · Registro] Sesión guardada en {}\n  -> Servidor activo: {}",
        cred_path.display(),
        get_registry_url(url.as_deref())
    );
    Ok(())
}

fn cmd_logout() -> Result<(), String> {
    if clear_credentials()? {
        println!("[HZ · Registro] Sesión cerrada correctamente.");
    } else {
        println!("[HZ · Registro] No había ninguna sesión guardada.");
    }
    Ok(())
}

fn cmd_registry(args: &[String]) -> Result<(), String> {
    if let Some(new_url) = args.first() {
        let p = save_registry_url(new_url)?;
        println!(
            "[HZ · Registro] URL configurada en {} -> {}",
            p.display(),
            get_registry_url(None)
        );
    } else {
        println!("Registro Zen actual: {}", get_registry_url(None));
    }
    Ok(())
}

fn cmd_publish(args: &[String]) -> Result<(), String> {
    let url = parse_url_flag(args);
    let project_dir = PathBuf::from(".");
    println!(
        "[HZ · Registro] Publicando paquete en {} ...",
        get_registry_url(url.as_deref())
    );
    let resp = publish_project(&project_dir, url.as_deref())?;
    let repo_url = extract_json_string(&resp, "git_url")
        .or_else(|| extract_json_string(&resp, "repo_url"))
        .or_else(|| extract_json_string(&resp, "url"));
    let git_ref = extract_json_string(&resp, "git_ref")
        .or_else(|| extract_json_string(&resp, "branch"))
        .or_else(|| extract_json_string(&resp, "version"));

    if let Some(r) = repo_url {
        println!(
            "[HZ · Registro] ¡Publicado con éxito!\n  -> Repositorio: {}\n  -> Versión/Rama: {}",
            r,
            git_ref.unwrap_or_else(|| "publicada".to_string())
        );
    } else {
        println!("[HZ · Registro] Respuesta del servidor:\n{}", resp);
    }
    Ok(())
}

fn cmd_search(args: &[String]) -> Result<(), String> {
    let url = parse_url_flag(args);
    let query = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
        .unwrap_or("");
    let resp = search_registry(query, url.as_deref())?;
    println!("{}", resp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{can_run_native, parse_common_flags, push_unique_path, TargetPlatform};
    use std::path::PathBuf;

    #[test]
    fn only_runs_a_linked_executable_for_the_host_target() {
        assert!(can_run_native(TargetPlatform::LinuxX64, true));
        assert!(!can_run_native(TargetPlatform::LinuxX64, false));
        assert!(!can_run_native(TargetPlatform::WindowsX64, true));
    }

    #[test]
    fn llvm_zen_separates_modules_from_native_arguments() {
        let args = vec![
            "--bootstrap".to_string(),
            "--run".to_string(),
            "Main.zen".to_string(),
            "Fixture.zen".to_string(),
            "--".to_string(),
            "zen-backend-argument".to_string(),
        ];
        let flags = parse_common_flags(&args);
        assert_eq!(flags.file, Some("Main.zen".into()));
        assert_eq!(flags.extra_args, vec!["Fixture.zen"]);
        assert_eq!(flags.native_args, vec!["zen-backend-argument"]);
        assert!(flags.run_native);
        assert!(flags.bootstrap);
    }

    #[test]
    fn discovered_module_paths_are_deduplicated() {
        let mut paths = Vec::<PathBuf>::new();
        push_unique_path(&mut paths, PathBuf::from("Fixture.zen"));
        push_unique_path(&mut paths, PathBuf::from("Fixture.zen"));
        push_unique_path(&mut paths, PathBuf::from("Other.zen"));
        assert_eq!(
            paths,
            vec![PathBuf::from("Fixture.zen"), PathBuf::from("Other.zen")]
        );
    }
}
