// MaZen (mazen) — Wrapper ultraligero estilo Cargo para Zen Lang.
// No enlaza zen_lang, libLLVM.so ni LLD: solo delega en el ejecutable `zen`.

use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::{self, Command};

fn print_err_red(msg: &str) {
    let use_color = io::stderr().is_terminal()
        && !env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if use_color {
        eprintln!("\x1b[1;31merror:\x1b[0m \x1b[1m{}\x1b[0m", msg);
    } else {
        eprintln!("error: {}", msg);
    }
}

fn print_help() {
    println!(
        "MaZen (mazen) — Gestor de proyectos estilo Cargo para Zen Lang\n\
(Wrapper ligero que delega la compilación en `zen`)\n\
\n\
Uso:\n\
  mazen build [--release] [--target <lista>] [-j <N>] [--rebuild]\n\
  mazen run [--release] [-- <args...>]     Compila y ejecuta usando `zen`\n\
  mazen check [ruta]                       Revisa sintaxis, imports y tipos\n\
  mazen new <carpeta>                      Crea un proyecto Zen con Make.mz\n\
  mazen add <nombre> <ruta|git|version>    Declara dependencia en Make.mz\n\
  mazen install [<paquete> | target-X]     Instala deps, paquete o target\n\
  mazen uninstall <paquete | target-X>     Desinstala paquete o target\n\
  mazen list                               Lista targets y módulos instalados\n\
  mazen clean                              Elimina zentarget/\n\
  mazen czl [ruta] [-f] [-e dir]           Contador de Líneas multilenguaje\n\
  mazen apk [Main.zen] [--keystore <ruta>] Compila y firma APK Android\n\
  mazen vm <Main.zen>                      Ejecuta en la VM integrada\n\
  mazen shader [wgsl|glsl]                 Transpila shader a WGSL/GLSL\n\
  mazen system [--user|--global|--remove]  Instala `mazen` en ~/.zen/bin (sin sudo)\n\
  mazen target <list|install|remove> <X>   Gestiona toolchains de plataformas\n\
  mazen login | logout | registry | publish | search\n\
\n\
Opciones:\n\
  --release          Compila en modo optimizado (-O3) en zentarget/release/\n\
  --rebuild          Ignora la caché de compilación\n\
  -j <N>             Núcleos paralelos\n\
  --target <lista>   linux, android, windows, macos, wasm, all"
    );
}

fn find_zen_bin() -> String {
    if let Ok(explicit) = env::var("ZEN_BIN") {
        let t = explicit.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }

    let bin_name = if cfg!(windows) { "zen.exe" } else { "zen" };

    // 1. Misma carpeta que `mazen`
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return sibling.to_string_lossy().into_owned();
            }
        }
    }

    // 2. Ubicaciones estándar en ~/.zen/bin, ~/.local/bin y sistema
    #[cfg(unix)]
    {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(zh) = env::var("ZEN_HOME") {
            let trimmed = zh.trim();
            if !trimmed.is_empty() {
                dirs.push(PathBuf::from(trimmed).join("bin"));
            }
        }
        if let Ok(home) = env::var("HOME") {
            dirs.push(PathBuf::from(&home).join(".zen").join("bin"));
            dirs.push(PathBuf::from(&home).join(".local").join("bin"));
        }
        dirs.push(PathBuf::from("/usr/local/bin"));
        if let Ok(prefix) = env::var("PREFIX") {
            dirs.push(PathBuf::from(prefix).join("bin"));
        }
        for d in dirs {
            let cand = d.join(bin_name);
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }

    #[cfg(windows)]
    {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(zh) = env::var("ZEN_HOME") {
            let trimmed = zh.trim();
            if !trimmed.is_empty() {
                dirs.push(PathBuf::from(trimmed).join("bin"));
            }
        }
        if let Ok(profile) = env::var("USERPROFILE") {
            dirs.push(PathBuf::from(&profile).join(".zen").join("bin"));
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Zen").join("bin"));
        }
        for d in dirs {
            let cand = d.join(bin_name);
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }

    // 3. PATH del sistema
    bin_name.to_string()
}

fn default_zen_bin_dir() -> Result<PathBuf, String> {
    if let Ok(zh) = env::var("ZEN_HOME") {
        let t = zh.trim();
        if !t.is_empty() {
            return Ok(PathBuf::from(t).join("bin"));
        }
    }
    if let Ok(home) = env::var("HOME") {
        let t = home.trim();
        if !t.is_empty() {
            return Ok(PathBuf::from(t).join(".zen").join("bin"));
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        let t = profile.trim();
        if !t.is_empty() {
            return Ok(PathBuf::from(t).join(".zen").join("bin"));
        }
    }
    if cfg!(windows) {
        if let Ok(local) = env::var("LOCALAPPDATA") {
            return Ok(PathBuf::from(local).join("Zen").join("bin"));
        }
    }
    Err("No se encontró ZEN_HOME ni $HOME para instalar en ~/.zen/bin.".to_string())
}

fn cmd_system(args: &[String]) -> Result<(), String> {
    let mut user_mode = false;
    let mut global_mode = false;
    let mut remove_mode = false;
    let mut custom_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--user" | "--usuario" => user_mode = true,
            "--global" | "--system" | "--sistema" => global_mode = true,
            "--remove" | "--uninstall" | "--desinstalar" => remove_mode = true,
            "--dir" if i + 1 < args.len() => {
                custom_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            other => {
                return Err(format!(
                    "Opción desconocida '{}' en `mazen system`. Usa: mazen system [--user] [--global] [--dir <ruta>] [--remove]",
                    other
                ));
            }
        }
        i += 1;
    }

    let bin_name = if cfg!(windows) { "mazen.exe" } else { "mazen" };
    let target_dir = if let Some(dir) = custom_dir {
        dir
    } else if user_mode {
        if let Ok(home) = env::var("HOME") {
            PathBuf::from(home).join(".local").join("bin")
        } else {
            default_zen_bin_dir()?
        }
    } else if global_mode {
        if cfg!(windows) {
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
        }
    } else {
        default_zen_bin_dir()?
    };

    let dest = target_dir.join(bin_name);
    if remove_mode {
        if dest.exists() {
            fs::remove_file(&dest).map_err(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    format!(
                        "Permiso denegado al eliminar {}. Prueba con: sudo mazen system --global --remove",
                        dest.display()
                    )
                } else {
                    format!("Error eliminando {}: {}", dest.display(), e)
                }
            })?;
            println!("[mazen system] Binario eliminado de {}", dest.display());
        } else {
            println!("[mazen system] No había binario en {}", dest.display());
        }
        return Ok(());
    }

    let current_exe = env::current_exe()
        .map_err(|e| format!("No se pudo localizar el ejecutable actual: {}", e))?;

    if let (Ok(src_can), Ok(dst_can)) = (fs::canonicalize(&current_exe), fs::canonicalize(&dest)) {
        if src_can == dst_can {
            println!(
                "[mazen system] `mazen` ya está instalado en {}",
                dest.display()
            );
            return Ok(());
        }
    }

    fs::create_dir_all(&target_dir).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "Permiso denegado creando {}. Usa `{} system` (sin sudo, en ~/.zen/bin) o `sudo {} system --global`.",
                target_dir.display(),
                current_exe.display(),
                current_exe.display()
            )
        } else {
            format!("No se pudo crear {}: {}", target_dir.display(), e)
        }
    })?;

    let tmp = target_dir.join(format!(".mazen_tmp_{}", process::id()));
    fs::copy(&current_exe, &tmp).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "Permiso denegado escribiendo en {}. Usa `{} system` (sin sudo, en ~/.zen/bin) o `sudo {} system --global`.",
                dest.display(),
                current_exe.display(),
                current_exe.display()
            )
        } else {
            format!("Error copiando binario: {}", e)
        }
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
    }

    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Error finalizando instalación en {}: {}", dest.display(), e)
    })?;

    println!(
        "[mazen system] Instalado en {} (sin sudo · wrapper ligero -> `zen`).",
        dest.display()
    );
    if !global_mode {
        println!(
            "  -> Asegúrate de incluir {} en tu PATH para ejecutar `mazen` desde cualquier carpeta.",
            target_dir.display()
        );
    }
    Ok(())
}

fn forward_to_zen(args: &[String]) -> ! {
    let zen_bin = find_zen_bin();
    match Command::new(&zen_bin).env("ZEN_MAZEN", "1").args(args).status() {
        Ok(status) => process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            print_err_red(&format!(
                "no se pudo ejecutar `{}` ({}). Asegúrate de tener `zen` instalado en el PATH o junto a `mazen`.",
                zen_bin, e
            ));
            process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return;
    }

    let sub = args[0].as_str();
    let rest = &args[1..];

    match sub {
        "system" | "sistema" => {
            if let Err(err) = cmd_system(rest) {
                print_err_red(&err);
                process::exit(1);
            }
        }
        "version" | "--version" | "-V" => {
            println!("MaZen 0.1.0 (wrapper ligero para `zen`)");
            let zen_bin = find_zen_bin();
            if let Ok(status) = Command::new(&zen_bin).arg("--version").status() {
                if !status.success() {
                    process::exit(status.code().unwrap_or(1));
                }
            }
        }
        other if other.ends_with(".mz") => {
            let mut forwarded = Vec::with_capacity(args.len() + 1);
            forwarded.push("mz".to_string());
            forwarded.extend(args);
            forward_to_zen(&forwarded);
        }
        "build" | "compilar" | "run" | "ejecutar" | "check" | "revisar" | "verificar"
        | "comprobar" | "new" | "nuevo" | "add" | "agregar" | "install" | "instalar"
        | "uninstall" | "desinstalar" | "list" | "instalados" | "target" | "targets"
        | "plataforma" | "clean" | "limpiar" | "czl" | "contar" | "apk" | "vm" | "shader"
        | "sz" | "mz" | "make" | "llvm-zen" | "backend-zen" | "login" | "iniciar-sesion"
        | "logout" | "cerrar-sesion" | "registry" | "registro" | "publicar" | "publish"
        | "search" | "buscar" => {
            forward_to_zen(&args);
        }
        other => {
            print_err_red(&format!(
                "subcomando desconocido '{}'. Usa `mazen --help`.",
                other
            ));
            process::exit(1);
        }
    }
}
