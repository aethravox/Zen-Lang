use std::collections::HashMap;
use std::path::{Path, PathBuf};

use zen_lang::hz::resolve_project_dependencies;
use zen_lang::llvmz::detect_jobs;

pub(crate) struct CommonFlags {
    pub(crate) file: Option<PathBuf>,
    pub(crate) targets: Vec<String>,
    pub(crate) jobs: Option<usize>,
    pub(crate) rebuild: bool,
    pub(crate) release: bool,
    pub(crate) keystore: Option<PathBuf>,
    pub(crate) keystore_pass: Option<String>,
    pub(crate) no_apk: bool,
    pub(crate) run_native: bool,
    pub(crate) bootstrap: bool,
    pub(crate) verbose: bool,
    pub(crate) extra_args: Vec<String>,
    pub(crate) native_args: Vec<String>,
}

pub(crate) fn print_help() {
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
  zen install <mazen | target-X>           Instala herramienta oficial (`mazen`) o target de plataforma\n\
  zen uninstall <paquete | target-X>       Desinstala un módulo global o plataforma de ~/.zen/\n\
  zen list                                 Lista targets, módulos y binarios instalados\n\
  zen target <list|install|remove> [X]     Gestiona módulos de plataformas (android, windows, etc.)\n\
  zen traducir <español|english> <ruta> [-w]  Traduce código .zen entre español e inglés\n\
  zen system [--user] [--remove]           Instala `zen` globalmente en /usr/local/bin/ (o ~/.local/bin)\n\
  zen login [--token <tok>] [--url <url>]  Guarda tu token de acceso al registro web de Zen\n\
  zen publicar [--url <url>]               Publica el proyecto actual en el registro (repo GitHub)\n\
  zen buscar <consulta> [--url <url>]      Busca paquetes publicados en el registro de Zen\n\
  zen registro [<url>]                     Muestra o configura la URL del servidor de registro\n\
  zen czl [ruta] [-f] [-e dir]             HZ: Contador de Líneas multilenguaje\n\
  zen mz [Make.mz]                         HZ: Make Zen automático\n\
  zen shader [wgsl|glsl]                   SZ: Transpila shader de Zen a WGSL o GLSL\n\
  zen limpiar                              Elimina la carpeta zentarget/\n\
\n\
Opciones:\n\
  -j <N>             Núcleos paralelos (ej: -j1, -j4). Si se omite, usa todos ({} disponibles).\n\
  --target           linux, android, android64, android32, android86_64, windows, macos, wasm, declared, all\n\
  --local            (en `zen install target-X`) Activa el target usando LLVM local del sistema\n\
  --keystore         Ruta explícita a un .keystore o .jks\n\
  --keystore-pass    Contraseña del keystore (por defecto prueba 'android' o vacía)\n\
  --no-apk           Solo compila los .so de Android sin empaquetar .apk",
        detect_jobs(None)
    );
}

pub(crate) fn parse_common_flags(args: &[String]) -> CommonFlags {
    let mut file: Option<PathBuf> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut jobs: Option<usize> = None;
    let mut rebuild = false;
    let mut release = false;
    let mut keystore: Option<PathBuf> = None;
    let mut keystore_pass: Option<String> = None;
    let mut no_apk = false;
    let mut run_native = false;
    let mut bootstrap = false;
    let mut verbose = false;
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
        } else if a == "--release" || a == "--lanzamiento" {
            release = true;
            i += 1;
            continue;
        } else if a == "--verbose" || a == "--detallado" || a == "-v" {
            verbose = true;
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
        release,
        keystore,
        keystore_pass,
        no_apk,
        run_native,
        bootstrap,
        verbose,
        extra_args,
        native_args,
    }
}

pub(crate) fn find_std_root(entry: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("Zen-Lang/src"),
        PathBuf::from("src"),
        entry
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("../src"),
    ];
    if let Ok(canon) = std::fs::canonicalize(entry) {
        if let Some(parent) = canon.parent() {
            candidates.push(parent.join("../src"));
            if let Some(grand) = parent.parent() {
                candidates.push(grand.join("src"));
            }
        }
    }
    for c in candidates {
        if c.is_dir() && (c.join("LLVMZ").is_dir() && c.join("core").is_dir()) {
            return Some(c);
        }
    }
    None
}

pub(crate) fn resolve_zentarget_root(_entry: &Path) -> PathBuf {
    PathBuf::from("zentarget")
}

pub(crate) fn resolve_entry_deps(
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
            if !p.cached {
                println!(
                    "[HZ · Cargo] [DESCARGADO] {} ({}: {}, hash {})",
                    p.name, p.source_kind, p.source_spec, p.lock_hash
                );
            }
            map.insert(p.name.clone(), p.root_dir.clone());
        }
    }
    Ok(map)
}

pub(crate) fn parse_url_flag(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == "--url" || args[i] == "--registry" {
            return Some(args[i + 1].clone());
        }
        i += 1;
    }
    None
}
