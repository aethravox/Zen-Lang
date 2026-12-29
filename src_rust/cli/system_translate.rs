use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use zen_lang::core::translate::translate_zen_source;
use zen_lang::core::Lang;

pub(crate) fn cmd_system(args: &[String]) -> Result<(), String> {
    cmd_system_with_bin(args, "zen")
}

pub(crate) fn cmd_system_with_bin(args: &[String], bin_base: &str) -> Result<(), String> {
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
                    "Opción desconocida '{}' en `{} system`. Usa: {} system [--user] [--dir <ruta>] [--remove]",
                    other, bin_base, bin_base
                ));
            }
        }
        i += 1;
    }

    let bin_name = if cfg!(windows) {
        format!("{}.exe", bin_base)
    } else {
        bin_base.to_string()
    };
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
                        "Permiso denegado al eliminar {}. Prueba con: sudo {} system --remove",
                        dest_path.display(),
                        bin_base
                    )
                } else {
                    format!("Error eliminando {}: {}", dest_path.display(), e)
                }
            })?;
            println!("[{} system] Binario eliminado de {}", bin_base, dest_path.display());
        } else {
            println!(
                "[{} system] No había binario instalado en {}",
                bin_base,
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
                "[{} system] `{}` ya está instalado y activo en {}",
                bin_base,
                bin_base,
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

    if let Some(exe_dir) = current_exe.parent() {
        if let Ok(entries) = fs::read_dir(exe_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if (fname.starts_with("libLLVM") || fname.starts_with("LLVM-C"))
                    && (fname.contains(".so") || fname.ends_with(".dylib") || fname.ends_with(".dll"))
                {
                    let dst_lib = target_dir.join(fname);
                    if fs::copy(&p, &dst_lib).is_ok() {
                        println!(
                            "[{} system] Biblioteca LLVM copiada -> {}",
                            bin_base,
                            dst_lib.display()
                        );
                    }
                }
            }
        }
    }

    println!(
        "[{} system] Instalado correctamente en {}\n  -> La librería estándar (3DZL, VGZL, FZL, etc.) viaja integrada dentro del binario.\n  -> Ya puedes ejecutar `{}` desde cualquier carpeta.",
        bin_base,
        dest_path.display(),
        bin_base
    );
    if user_mode {
        println!(
            "  -> Asegúrate de que '{}' esté en tu PATH.",
            target_dir.display()
        );
    }
    Ok(())
}

pub(crate) fn cmd_translate(args: &[String]) -> Result<(), String> {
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
