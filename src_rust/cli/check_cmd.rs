use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use zen_lang::core::color::{
    bold, cargo_status, cargo_warn, cyan_bold, dim, green_bold, stderr_color, stdout_color,
};
use zen_lang::hz::{expand_workspace_members, find_manifest, parse_make_zen};
use zen_lang::{load_project_with_deps, LoadedProject};

use super::flags::{find_std_root, resolve_entry_deps, resolve_zentarget_root};

pub(super) fn format_elapsed(ms: u128) -> String {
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
