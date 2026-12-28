use std::fs;
use std::path::{Path, PathBuf};

use zen_lang::hz::registry::{
    global_bin_dir, install_global_package, install_target_module, list_installed_summary,
    uninstall_global_item, ALL_TARGET_GROUPS,
};
use zen_lang::hz::{
    add_dependency_to_manifest, find_manifest, parse_make_zen, resolve_project_dependencies,
    scaffold_new_project,
};
use zen_lang::llvmz::{compile_target_with_profile, TargetPlatform};
use zen_lang::load_project_with_deps;

use super::flags::{find_std_root, parse_url_flag, resolve_entry_deps};

pub(crate) fn cmd_new(args: &[String]) -> Result<(), String> {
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

pub(crate) fn cmd_add(args: &[String]) -> Result<(), String> {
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

const ZEN_ALLOWED_INSTALL_TOOLS: &[&str] = &["mazen"];

fn is_zen_allowed_install_tool(name: &str) -> bool {
    ZEN_ALLOWED_INSTALL_TOOLS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(name))
}

pub(crate) fn cmd_install(args: &[String]) -> Result<(), String> {
    let mazen_mode = std::env::var("ZEN_MAZEN").ok().as_deref() == Some("1");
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

    let is_local_dir = positional
        .first()
        .map(|s| Path::new(s).is_dir() && find_manifest(Path::new(s)).is_some())
        .unwrap_or(false);

    if positional.is_empty() || is_local_dir {
        if !mazen_mode {
            return Err(
                "`zen install` solo instala targets (`target-*`) y herramientas oficiales de Zen (ej. `zen install mazen`).\nPara instalar dependencias de Make.mz usa: `mazen install`"
                    .to_string(),
            );
        }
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

    if !mazen_mode && !is_zen_allowed_install_tool(first) {
        return Err(format!(
            "`zen install` solo instala targets (`target-*`) y herramientas oficiales de Zen ({}).\nPara instalar '{}' usa: `mazen install {}`",
            ZEN_ALLOWED_INSTALL_TOOLS.join(", "),
            first,
            first
        ));
    }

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
                    match compile_target_with_profile(
                        &proj.programs,
                        &proj.checked_map,
                        &entry_file,
                        &pkg_zentarget,
                        host_target,
                        None,
                        false,
                        true,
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

pub(crate) fn cmd_uninstall(args: &[String]) -> Result<(), String> {
    let target = args
        .first()
        .ok_or_else(|| "Uso: zen uninstall <paquete | target-<plataforma>>".to_string())?;
    let msg = uninstall_global_item(target)?;
    println!("[HZ · Global] {}", msg);
    Ok(())
}

pub(crate) fn cmd_list() -> Result<(), String> {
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

pub(crate) fn cmd_target(args: &[String]) -> Result<(), String> {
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
