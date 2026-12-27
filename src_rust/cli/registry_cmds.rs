use std::io::{self, Write};
use std::path::{Path, PathBuf};

use zen_lang::hz::registry::{
    clear_credentials, extract_json_string, get_registry_url, prepare_publish_package,
    save_credentials, save_registry_url, search_registry, upload_publish_package,
};
use zen_lang::hz::{collect_zen_files, find_manifest, parse_make_zen};
use zen_lang::load_project_with_deps;

use super::flags::{find_std_root, parse_url_flag, resolve_entry_deps, resolve_zentarget_root};

pub(crate) fn cmd_login(args: &[String]) -> Result<(), String> {
    let mut token: Option<String> = None;
    let url = parse_url_flag(args);
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--token" || args[i] == "-t") && i + 1 < args.len() {
            token = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        if args[i] == "--url" || args[i] == "--registry" || args[i] == "--registro" {
            i += 2;
            continue;
        }
        if !args[i].starts_with('-') && token.is_none() {
            token = Some(args[i].clone());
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

pub(crate) fn cmd_logout() -> Result<(), String> {
    if clear_credentials()? {
        println!("[HZ · Registro] Sesión cerrada correctamente.");
    } else {
        println!("[HZ · Registro] No había ninguna sesión guardada.");
    }
    Ok(())
}

pub(crate) fn cmd_registry(args: &[String]) -> Result<(), String> {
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

fn find_publish_entry(project_dir: &Path, cfg_entry: &Path) -> Option<PathBuf> {
    if cfg_entry.is_file() {
        return Some(cfg_entry.to_path_buf());
    }
    let rel_entry = project_dir.join(cfg_entry);
    if rel_entry.is_file() {
        return Some(rel_entry);
    }
    for candidate in [
        "src/lib.zen",
        "lib.zen",
        "src/mod.zen",
        "mod.zen",
        "src/Main.zen",
        "Main.zen",
        "src/main.zen",
        "main.zen",
    ] {
        let p = project_dir.join(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn verify_project_for_publish(
    project_dir: &Path,
    cfg_entry: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut compiled_paths = Vec::new();
    if let Some(entry) = find_publish_entry(project_dir, cfg_entry) {
        let std_root = find_std_root(&entry);
        let zentarget_root = resolve_zentarget_root(&entry);
        let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;
        let project = load_project_with_deps(&entry, std_root.as_deref(), &dep_roots)
            .map_err(|e| format!("Verificación fallida antes de publicar:\n{}", e))?;
        for prog in &project.programs {
            compiled_paths.push(PathBuf::from(&prog.path));
        }
        return Ok(compiled_paths);
    }

    let mut zen_files = Vec::new();
    collect_zen_files(project_dir, &mut zen_files)?;
    if zen_files.is_empty() {
        return Err("No se encontraron archivos .zen para verificar antes de publicar.".to_string());
    }
    for file in zen_files {
        let std_root = find_std_root(&file);
        let zentarget_root = resolve_zentarget_root(&file);
        let dep_roots = resolve_entry_deps(&file, &zentarget_root, false)?;
        let project = load_project_with_deps(&file, std_root.as_deref(), &dep_roots)
            .map_err(|e| format!("Verificación fallida en {}:\n{}", zen_lang::core::color::relative_path(&file.display().to_string()), e))?;
        for prog in &project.programs {
            let p = PathBuf::from(&prog.path);
            if !compiled_paths.contains(&p) {
                compiled_paths.push(p);
            }
        }
    }
    Ok(compiled_paths)
}

pub(crate) fn cmd_publish(args: &[String]) -> Result<(), String> {
    let url = parse_url_flag(args);
    let dry_run = args
        .iter()
        .any(|a| matches!(a.as_str(), "--dry-run" | "--simular"));
    let no_verify = args
        .iter()
        .any(|a| matches!(a.as_str(), "--no-verify" | "--sin-verificar"));
    let all_files = args
        .iter()
        .any(|a| matches!(a.as_str(), "--all-files" | "--todos"));
    let project_dir = PathBuf::from(".");

    let manifest_path = find_manifest(&project_dir).ok_or_else(|| {
        "No se encontró Make.mz en la carpeta actual. Crea un proyecto con `zen nuevo` primero."
            .to_string()
    })?;
    let cfg = parse_make_zen(&manifest_path)?;

    let verified_paths = if no_verify {
        println!("[HZ · Registro] Omitiendo verificación (--no-verify).");
        None
    } else {
        println!(
            "[HZ · Registro] Verificando {} v{} antes de publicar ...",
            cfg.name,
            cfg.version.trim().trim_start_matches('v')
        );
        let paths = verify_project_for_publish(&project_dir, &cfg.entry)?;
        println!(
            "[HZ · Registro] Verificación OK ({} módulo(s) compilable(s)).",
            paths.len()
        );
        if all_files {
            None
        } else {
            Some(paths)
        }
    };

    let pkg = prepare_publish_package(&project_dir, verified_paths.as_deref())?;
    println!(
        "[HZ · Registro] Empaquetado {} v{} ({} archivo(s), {} bytes):",
        pkg.name,
        pkg.version,
        pkg.files.len(),
        pkg.total_bytes()
    );
    for (rel, content) in &pkg.files {
        println!("  + {} ({} B)", rel, content.len());
    }
    if !pkg.skipped_zen.is_empty() {
        println!(
            "[HZ · Registro] Omitidos {} archivo(s) .zen no importados desde el punto de entrada (usa --all-files para incluirlos):",
            pkg.skipped_zen.len()
        );
        for rel in &pkg.skipped_zen {
            println!("  - {}", rel);
        }
    }

    if dry_run {
        println!("[HZ · Registro] Simulación (--dry-run) completada. No se envió nada al servidor.");
        return Ok(());
    }

    println!(
        "[HZ · Registro] Publicando paquete en {} ...",
        get_registry_url(url.as_deref())
    );
    let resp = upload_publish_package(&pkg, url.as_deref())?;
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

pub(crate) fn cmd_search(args: &[String]) -> Result<(), String> {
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
