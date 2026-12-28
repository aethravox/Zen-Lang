use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use zen_lang::core::color::{
    amber_bold, bold, cargo_status, cargo_warn, cyan_bold, dim, green_bold, stderr_color,
    stdout_color,
};
use zen_lang::core::WorkspaceProgress;
use zen_lang::hz::{
    expand_workspace_members, find_manifest, parse_make_zen, run_czl_with_filters,
};
use zen_lang::{load_project_with_deps, LoadedProject};
use zen_lang::sz::ZenShader;

use super::build::cmd_build_from_mz;
use super::flags::{find_std_root, resolve_entry_deps, resolve_zentarget_root};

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

    let summary = run_czl_with_filters(&paths, zen_only, &excludes)?;
    if show_files {
        println!(
            "{}",
            cyan_bold("=== HZ · CZL (Contador de Líneas Multilenguaje) ===", color)
        );
        for f in &summary.files {
            if f.language == "Zen" {
                println!(
                    "[{}] {} | total: {} | código: {} | comentarios: {} | blancas: {} | funciones: {} | ES:{} / EN:{} (cambios: {})",
                    dim(&f.language, color),
                    bold(&f.path, color),
                    f.total_lines,
                    f.code_lines,
                    f.comment_lines,
                    f.blank_lines,
                    f.functions,
                    f.spanish_tokens,
                    f.english_tokens,
                    f.language_switches
                );
            } else {
                println!(
                    "[{}] {} | total: {} | código: {} | comentarios: {} | blancas: {} | funciones: {}",
                    dim(&f.language, color),
                    bold(&f.path, color),
                    f.total_lines,
                    f.code_lines,
                    f.comment_lines,
                    f.blank_lines,
                    f.functions
                );
            }
        }
        println!();
    }

    let heavy = "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━";
    let thin = "─────────────────────────────────────────────────────────────────────────────";
    println!("{}", dim(heavy, color));
    println!(
        "{} {} {} {} {} {} {}",
        bold(&format!("{:<14}", "Lenguaje"), color),
        bold(&format!("{:>8}", "Archivos"), color),
        bold(&format!("{:>9}", "Líneas"), color),
        bold(&format!("{:>9}", "Código"), color),
        bold(&format!("{:>9}", "Coment."), color),
        bold(&format!("{:>9}", "Blancas"), color),
        bold(&format!("{:>9}", "Funciones"), color)
    );
    println!("{}", dim(heavy, color));
    for (idx, lang) in summary.by_language.iter().enumerate() {
        if idx > 0 {
            println!("{}", dim(thin, color));
        }
        println!(
            "{:<14} {:>8} {:>9} {:>9} {:>9} {:>9} {:>9}",
            lang.language,
            lang.files,
            lang.total_lines,
            lang.code_lines,
            lang.comment_lines,
            lang.blank_lines,
            lang.functions
        );
    }
    println!("{}", dim(heavy, color));
    println!(
        "{} {:>8} {:>9} {:>9} {:>9} {:>9} {:>9}",
        green_bold(&format!("{:<14}", "Total"), color),
        summary.files.len(),
        summary.total_lines,
        summary.total_code,
        summary.total_comments,
        summary.total_blank,
        summary.total_functions
    );
    println!("{}", dim(heavy, color));
    if summary.total_spanish_tokens > 0 || summary.total_english_tokens > 0 {
        println!(
            "Zen ES/EN: {} tokens ES / {} tokens EN",
            summary.total_spanish_tokens, summary.total_english_tokens
        );
    }
    Ok(())
}

fn format_elapsed(ms: u128) -> String {
    if ms < 1000 {
        format!("{} ms", ms)
    } else {
        format!("{:.2}s", ms as f64 / 1000.0)
    }
}

fn check_single_entry(entry: &Path) -> Result<LoadedProject, String> {
    let std_root = find_std_root(entry);
    let zentarget_root = resolve_zentarget_root(entry);
    let dep_roots = resolve_entry_deps(entry, &zentarget_root, false)?;
    load_project_with_deps(entry, std_root.as_deref(), &dep_roots)
}

fn print_checked_project_files(project: &LoadedProject, color: bool) -> (usize, usize, usize) {
    let mut fns = 0usize;
    let mut structs = 0usize;
    for prog in &project.programs {
        let pf = prog.functions.len();
        let ps = prog.structs.len();
        fns += pf;
        structs += ps;
        println!(
            "  {} {} {}",
            green_bold("[OK]", color),
            prog.path,
            dim(
                &format!("({} función(es), {} estructura(s))", pf, ps),
                color
            )
        );
    }
    (project.programs.len(), fns, structs)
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
    let color = stdout_color();
    let start = Instant::now();
    let target_arg = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);
    let target = target_arg.unwrap_or_else(|| PathBuf::from("."));

    if target.is_file() {
        println!(
            "{}",
            cargo_status("Verificando", &target.display().to_string(), color)
        );
        let project = check_single_entry(&target)?;
        let (files, fns, structs) = print_checked_project_files(&project, color);
        println!(
            "{}",
            cargo_status(
                "Terminado",
                &format!(
                    "`check` · {} archivo(s) ({} función(es), {} estructura(s)) en {}",
                    files,
                    fns,
                    structs,
                    format_elapsed(start.elapsed().as_millis())
                ),
                color
            )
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
            println!(
                "{}",
                cyan_bold(
                    &format!(
                        "=== HZ · Check Workspace: {} v{} ({}) ===",
                        cfg.name,
                        cfg.version,
                        mz_path.display()
                    ),
                    color
                )
            );
            let ws_dir = mz_path.parent().unwrap_or(&target);
            let members = expand_workspace_members(ws_dir, &cfg.workspace_members);
            let mut total_targets = 0usize;
            let mut total_files = 0usize;
            for mdir in &members {
                let m_entry = find_manifest(mdir)
                    .and_then(|p| parse_make_zen(&p).ok())
                    .map(|c| c.entry)
                    .unwrap_or_else(|| mdir.join("Main.zen"));
                if m_entry.is_file() {
                    println!(
                        "{}",
                        cargo_status("Verificando", &m_entry.display().to_string(), color)
                    );
                    let project = check_single_entry(&m_entry)?;
                    let (files, _, _) = print_checked_project_files(&project, color);
                    total_files += files;
                    total_targets += 1;
                } else {
                    let mut zfiles = Vec::new();
                    collect_zen_files_in_dir(mdir, &mut zfiles);
                    if zfiles.is_empty() {
                        eprintln!(
                            "{}",
                            cargo_warn(
                                &format!(
                                    "miembro de workspace '{}' sin archivos .zen",
                                    mdir.display()
                                ),
                                stderr_color()
                            )
                        );
                    }
                    for zf in zfiles {
                        println!(
                            "{}",
                            cargo_status("Verificando", &zf.display().to_string(), color)
                        );
                        let project = check_single_entry(&zf)?;
                        let (files, _, _) = print_checked_project_files(&project, color);
                        total_files += files;
                        total_targets += 1;
                    }
                }
            }
            if cfg.entry.is_file() {
                println!(
                    "{}",
                    cargo_status("Verificando", &cfg.entry.display().to_string(), color)
                );
                let project = check_single_entry(&cfg.entry)?;
                let (files, _, _) = print_checked_project_files(&project, color);
                total_files += files;
                total_targets += 1;
            }
            if total_targets == 0 {
                return Err(format!(
                    "[Zen Check] Workspace '{}' no contiene archivos .zen para verificar.",
                    mz_path.display()
                ));
            }
            println!(
                "{}",
                cargo_status(
                    "Terminado",
                    &format!(
                        "`check` · workspace '{}' ({} objetivo(s), {} archivo(s)) en {}",
                        cfg.name,
                        total_targets,
                        total_files,
                        format_elapsed(start.elapsed().as_millis())
                    ),
                    color
                )
            );
            return Ok(());
        } else if cfg.entry.is_file() {
            println!(
                "{}",
                cyan_bold(
                    &format!(
                        "=== HZ · Check: {} v{} ({}) ===",
                        cfg.name,
                        cfg.version,
                        mz_path.display()
                    ),
                    color
                )
            );
            println!(
                "{}",
                cargo_status(
                    "Verificando",
                    &format!(
                        "{} v{} {}",
                        bold(&cfg.name, color),
                        cfg.version,
                        dim(&format!("({})", zen_lang::core::color::relative_path(&cfg.entry.display().to_string())), color)
                    ),
                    color
                )
            );
            let project = check_single_entry(&cfg.entry)?;
            let (files, fns, structs) = print_checked_project_files(&project, color);
            println!(
                "{}",
                cargo_status(
                    "Terminado",
                    &format!(
                        "`check` · {} archivo(s) ({} función(es), {} estructura(s)) en {}",
                        files,
                        fns,
                        structs,
                        format_elapsed(start.elapsed().as_millis())
                    ),
                    color
                )
            );
            return Ok(());
        }
    }

    let main_candidate = target.join("Main.zen");
    if main_candidate.is_file() {
        println!(
            "{}",
            cargo_status("Verificando", &main_candidate.display().to_string(), color)
        );
        let project = check_single_entry(&main_candidate)?;
        let (files, fns, structs) = print_checked_project_files(&project, color);
        println!(
            "{}",
            cargo_status(
                "Terminado",
                &format!(
                    "`check` · {} archivo(s) ({} función(es), {} estructura(s)) en {}",
                    files,
                    fns,
                    structs,
                    format_elapsed(start.elapsed().as_millis())
                ),
                color
            )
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
    let mut total_checked = 0usize;
    for zf in &zfiles {
        println!(
            "{}",
            cargo_status("Verificando", &zf.display().to_string(), color)
        );
        let project = check_single_entry(zf)?;
        let (files, _, _) = print_checked_project_files(&project, color);
        total_checked += files;
    }
    println!(
        "{}",
        cargo_status(
            "Terminado",
            &format!(
                "`check` · {} archivo(s) en {}",
                total_checked,
                format_elapsed(start.elapsed().as_millis())
            ),
            color
        )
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
