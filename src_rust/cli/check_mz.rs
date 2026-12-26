use std::fs;
use std::path::{Path, PathBuf};

use zen_lang::hz::{expand_workspace_members, find_manifest, parse_make_zen, run_czl};
use zen_lang::load_project_with_deps;
use zen_lang::sz::ZenShader;

use super::build::cmd_build;
use super::flags::{find_std_root, resolve_entry_deps, resolve_zentarget_root};

pub(crate) fn cmd_czl(args: &[String]) -> Result<(), String> {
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

pub(crate) fn cmd_check(args: &[String]) -> Result<(), String> {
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

pub(crate) fn cmd_mz(args: &[String]) -> Result<(), String> {
    cmd_mz_with_opts(args, None)
}

pub(crate) fn cmd_mz_with_opts(args: &[String], run_override: Option<bool>) -> Result<(), String> {
    let mut mz_arg: Option<PathBuf> = None;
    let mut release = false;
    let mut rebuild = false;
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
        } else if (a == "--target" || a == "--plataforma") && i + 1 < args.len() {
            extra_targets.push(args[i + 1].clone());
            i += 1;
        } else if (a == "-j" || a == "--jobs" || a == "--nucleos") && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                extra_jobs = Some(n.max(1));
            }
            i += 1;
        } else if !a.starts_with('-') && mz_arg.is_none() {
            mz_arg = Some(PathBuf::from(a));
        }
        i += 1;
    }

    let mz_path = mz_arg
        .or_else(|| find_manifest(Path::new(".")))
        .unwrap_or_else(|| PathBuf::from("Make.mz"));
    let cfg = parse_make_zen(&mz_path)?;
    let profile_label = if release { " [release]" } else { "" };
    println!(
        "=== HZ · MZ (Make Zen): {} v{} ({}){} ===",
        cfg.name,
        cfg.version,
        mz_path.display(),
        profile_label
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
            if release {
                build_args.push("--release".to_string());
            }
            if rebuild {
                build_args.push("--rebuild".to_string());
            }
            if !extra_targets.is_empty() {
                build_args.push("--target".to_string());
                build_args.push(extra_targets.join(","));
            } else {
                let plats = member_cfg
                    .as_ref()
                    .filter(|c| !c.platforms.is_empty())
                    .map(|c| c.platforms.clone())
                    .unwrap_or_else(|| cfg.platforms.clone());
                if !plats.is_empty() {
                    build_args.push("--target".to_string());
                    build_args.push(plats.join(","));
                }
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
            let run_vm = run_override
                .unwrap_or_else(|| member_cfg.as_ref().map(|c| c.run_vm).unwrap_or(cfg.run_vm));
            cmd_build(&build_args, run_vm)?;
        }
        if !cfg.entry.is_file() {
            return Ok(());
        }
    }

    let mut build_args = vec![cfg.entry.display().to_string()];
    if release {
        build_args.push("--release".to_string());
    }
    if rebuild {
        build_args.push("--rebuild".to_string());
    }
    if !extra_targets.is_empty() {
        build_args.push("--target".to_string());
        build_args.push(extra_targets.join(","));
    } else if !cfg.platforms.is_empty() {
        build_args.push("--target".to_string());
        build_args.push(cfg.platforms.join(","));
    }
    if let Some(j) = extra_jobs.or(cfg.jobs) {
        build_args.push("-j".to_string());
        build_args.push(j.to_string());
    }
    if !passthrough_args.is_empty() {
        build_args.push("--".to_string());
        build_args.extend(passthrough_args);
    }
    let should_run = run_override.unwrap_or(cfg.run_vm);
    cmd_build(&build_args, should_run)?;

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
        println!("[SZ] Shaders generados en {}", sz_dir.display());
    }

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
            .map_err(|e| format!("Error eliminando {}: {}", target.display(), e))?;
        println!("Carpeta {} eliminada.", target.display());
    } else {
        println!("No existe {}.", target.display());
    }
    Ok(())
}
