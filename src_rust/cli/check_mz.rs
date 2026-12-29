use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use zen_lang::core::color::{
    amber_bold, cargo_status, cargo_warn, cyan_bold, stderr_color, stdout_color,
};
use zen_lang::core::WorkspaceProgress;
use zen_lang::hz::{expand_workspace_members, find_manifest, parse_make_zen};
use zen_lang::sz::ZenShader;

use super::build::cmd_build_from_mz;
pub(crate) use super::check_cmd::cmd_check;
use super::check_cmd::format_elapsed;
use super::flags::resolve_zentarget_root;

pub(crate) fn cmd_czl(args: &[String]) -> Result<(), String> {
    let color = stdout_color();
    let mut show_files = false;
    let mut zen_only = false;
    let mut excludes: Vec<String> = Vec::new();
    let mut paths: Vec<PathBuf> = Vec::new();

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-f" | "--archivos" | "--files" | "-v" | "--verbose" => show_files = true,
            "-s" | "--resumen" | "--summary" => show_files = false,
            "--solo-zen" | "--zen" => zen_only = true,
            "-e" | "--exclude" | "--excluir" if i + 1 < args.len() => {
                for part in args[i + 1].split(',') {
                    let clean = part.trim();
                    if !clean.is_empty() {
                        excludes.push(clean.to_string());
                    }
                }
                i += 1;
            }
            _ => paths.push(PathBuf::from(a)),
        }
        i += 1;
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }

    let summary = zen_lang::hz::run_czl(&paths)?;
    println!(
        "HZ · CZL: {} archivo(s) | total: {} líneas | código: {} | comentarios: {} | blancas: {} | funciones: {}",
        summary.files.len(),
        summary.total_lines,
        summary.total_code,
        summary.total_comments,
        summary.total_blank,
        summary.total_functions
    );
    Ok(())
}

pub(crate) fn cmd_mz(args: &[String]) -> Result<(), String> {
    cmd_mz_with_opts(args, None)
}

pub(crate) fn cmd_mz_with_opts(args: &[String], run_override: Option<bool>) -> Result<(), String> {
    let color = stdout_color();
    let err_color = stderr_color();
    let mut mz_args: Vec<PathBuf> = Vec::new();
    let mut release = false;
    let mut rebuild = false;
    let mut verbose = false;
    let mut extra_targets: Vec<String> = Vec::new();
    let mut extra_jobs: Option<usize> = None;
    let mut passthrough_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            passthrough_args.extend(args[i + 1..].iter().cloned());
            break;
        } else if a == "--release" || a == "--lanzamiento" {
            release = true;
        } else if a == "--rebuild" || a == "--recompilar" {
            rebuild = true;
        } else if a == "--verbose" || a == "--detallado" || a == "-v" {
            verbose = true;
        } else if (a == "--target" || a == "--plataforma") && i + 1 < args.len() {
            extra_targets.push(args[i + 1].clone());
            i += 1;
        } else if (a == "-j" || a == "--jobs" || a == "--nucleos") && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                extra_jobs = Some(n.max(1));
            }
            i += 1;
        } else if !a.starts_with('-') {
            mz_args.push(PathBuf::from(a));
        }
        i += 1;
    }

    if mz_args.is_empty() {
        mz_args.push(find_manifest(Path::new(".")).unwrap_or_else(|| PathBuf::from("Make.mz")));
    }

    let profile_label = if release { " [release]" } else { "" };
    let profile_short = if release { "release (optimizado -O3)" } else { "dev (sin optimizar)" };
    let ws_timer = Instant::now();
    let mut compiled_packages = 0usize;

    for mz_path in &mz_args {
        let cfg = parse_make_zen(mz_path)?;
        if verbose {
            println!(
                "{}",
                cyan_bold(
                    &format!(
                        "=== HZ · MZ (Make Zen): {} v{} ({}){} ===",
                        cfg.name,
                        cfg.version,
                        zen_lang::core::color::relative_path(&mz_path.display().to_string()),
                        profile_label
                    ),
                    color
                )
            );
        }

        if cfg.run_czl && verbose {
            let dir = mz_path.parent().unwrap_or_else(|| Path::new("."));
            let _ = cmd_czl(&[dir.display().to_string()]);
        }

        let mut built_entries: Vec<PathBuf> = Vec::new();
        if !cfg.workspace_members.is_empty() {
            let ws_dir = mz_path.parent().unwrap_or_else(|| Path::new("."));
            let members = expand_workspace_members(ws_dir, &cfg.workspace_members);
            println!(
                "{} {} miembro(s) encontrado(s)",
                cyan_bold("[HZ · Workspace]", color),
                members.len()
            );
            let ws_prog = WorkspaceProgress::new(members.len());
            for mdir in &members {
                let member_cfg = find_manifest(mdir).and_then(|p| parse_make_zen(&p).ok());
                let entry = member_cfg
                    .as_ref()
                    .map(|c| c.entry.clone())
                    .unwrap_or_else(|| mdir.join("Main.zen"));
                let fallback_member = mdir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("libreria");
                let member_label = member_cfg
                    .as_ref()
                    .map(|c| c.name.as_str())
                    .unwrap_or(fallback_member);
                ws_prog.set_current(member_label);
                if !entry.is_file() {
                    ws_prog.skip_current();
                    eprintln!(
                        "{}",
                        cargo_warn(
                            &format!(
                                "miembro de workspace '{}' omitido: no existe '{}'",
                                zen_lang::core::color::relative_path(&mdir.display().to_string()),
                                zen_lang::core::color::relative_path(&entry.display().to_string())
                            ),
                            err_color
                        )
                    );
                    continue;
                }
                if let Ok(canon) = fs::canonicalize(&entry) {
                    built_entries.push(canon);
                }

                let mut build_args = vec![entry.display().to_string()];
                if release {
                    build_args.push("--release".to_string());
                }
                if rebuild {
                    build_args.push("--rebuild".to_string());
                }
                if verbose {
                    build_args.push("--verbose".to_string());
                }
                if !extra_targets.is_empty() {
                    build_args.push("--target".to_string());
                    build_args.push(extra_targets.join(","));
                }
                if let Some(j) = extra_jobs
                    .or_else(|| member_cfg.as_ref().and_then(|c| c.jobs))
                    .or(cfg.jobs)
                {
                    build_args.push("-j".to_string());
                    build_args.push(j.to_string());
                }
                if !passthrough_args.is_empty() {
                    build_args.push("--".to_string());
                    build_args.extend(passthrough_args.clone());
                }
                let run_vm = run_override.unwrap_or_else(|| {
                    member_cfg.as_ref().map(|c| c.run_vm).unwrap_or(cfg.run_vm)
                });
                if let Err(e) = cmd_build_from_mz(&build_args, run_vm) {
                    ws_prog.abort();
                    return Err(e);
                }
                compiled_packages += 1;
            }
            ws_prog.finish();
            if !cfg.entry.is_file() {
                continue;
            }
        }

        let root_already_built = fs::canonicalize(&cfg.entry)
            .map(|c| built_entries.contains(&c))
            .unwrap_or(false);
        if !root_already_built && (cfg.entry.is_file() || cfg.workspace_members.is_empty()) {
            let mut build_args = vec![cfg.entry.display().to_string()];
            if release {
                build_args.push("--release".to_string());
            }
            if rebuild {
                build_args.push("--rebuild".to_string());
            }
            if verbose {
                build_args.push("--verbose".to_string());
            }
            if !extra_targets.is_empty() {
                build_args.push("--target".to_string());
                build_args.push(extra_targets.join(","));
            }
            if let Some(j) = extra_jobs.or(cfg.jobs) {
                build_args.push("-j".to_string());
                build_args.push(j.to_string());
            }
            if !passthrough_args.is_empty() {
                build_args.push("--".to_string());
                build_args.extend(passthrough_args.clone());
            }
            let should_run = run_override.unwrap_or(cfg.run_vm);
            cmd_build_from_mz(&build_args, should_run)?;
            compiled_packages += 1;
        }

        if cfg.emit_shaders {
            let sh = ZenShader::default_pbr("zen_default");
            let sz_root = resolve_zentarget_root(&cfg.entry);
            let sz_dir = if release {
                sz_root.join("release").join("shaders")
            } else {
                sz_root.join("shaders")
            };
            fs::create_dir_all(&sz_dir).map_err(|e| e.to_string())?;
            fs::write(sz_dir.join("default.wgsl"), sh.to_wgsl()).map_err(|e| e.to_string())?;
            fs::write(sz_dir.join("default.glsl"), sh.to_glsl()).map_err(|e| e.to_string())?;
            println!(
                "{}",
                cargo_status(
                    "Shaders",
                    &format!(
                        "generados en {}",
                        amber_bold(&zen_lang::core::color::relative_path(&sz_dir.display().to_string()), color)
                    ),
                    color
                )
            );
        }
    }

    println!(
        "{}",
        cargo_status(
            "Terminado",
            &format!(
                "`{}` · {} paquete(s) en {}",
                profile_short,
                compiled_packages.max(1),
                format_elapsed(ws_timer.elapsed().as_millis())
            ),
            color
        )
    );
    Ok(())
}

pub(crate) fn cmd_shader(args: &[String]) -> Result<(), String> {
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

pub(crate) fn cmd_clean(args: &[String]) -> Result<(), String> {
    let target = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("zentarget"));
    if target.exists() {
        fs::remove_dir_all(&target)
            .map_err(|e| format!("Error eliminando {}: {}", zen_lang::core::color::relative_path(&target.display().to_string()), e))?;
        println!("Carpeta {} eliminada.", zen_lang::core::color::relative_path(&target.display().to_string()));
    } else {
        println!("No existe {}.", zen_lang::core::color::relative_path(&target.display().to_string()));
    }
    Ok(())
}
