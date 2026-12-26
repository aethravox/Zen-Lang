use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::hz::{resolve_project_dependencies, sanitize_pkg_name};

use super::client::{extract_json_string, http_get, json_escape};
use super::{
    get_registry_url, global_bin_dir, global_modules_dir, global_targets_dir, host_target_group,
    is_target_group_installed, normalize_target_group, resolve_registry_package, ALL_TARGET_GROUPS,
    GlobalPackageInstall, InstalledSummary,
};

pub fn install_target_module(
    raw_group: &str,
    local_only: bool,
    explicit_url: Option<&str>,
) -> Result<PathBuf, String> {
    let group = normalize_target_group(raw_group).ok_or_else(|| {
        format!(
            "Plataforma '{}' desconocida. Opciones válidas: linux, android, windows, macos, wasm, all",
            raw_group
        )
    })?;

    let targets_dir = global_targets_dir()?;
    let dest = targets_dir.join(group);
    fs::create_dir_all(&dest).map_err(|e| format!("Error creando {}: {}", dest.display(), e))?;

    let mut mode = if group == host_target_group() {
        "host-builtin".to_string()
    } else if local_only {
        "local-llvm".to_string()
    } else {
        let base_url = get_registry_url(explicit_url);
        let endpoint = format!(
            "{}/api/zen/toolchains/{}?host={}-{}",
            base_url,
            group,
            env::consts::OS,
            env::consts::ARCH
        );
        match http_get(&endpoint, None) {
            Ok(body) => {
                if let Some(git_url) = extract_json_string(&body, "git_url")
                    .or_else(|| extract_json_string(&body, "repo_url"))
                {
                    let git_ref = extract_json_string(&body, "git_ref")
                        .or_else(|| extract_json_string(&body, "branch"))
                        .unwrap_or_else(|| "main".to_string());
                    let repo_dir = dest.join("bundle");
                    if repo_dir.exists() {
                        let _ = fs::remove_dir_all(&repo_dir);
                    }
                    clone_git_repo(&git_url, Some(&git_ref), &repo_dir)?;
                    format!("registry-git ({}#{})", git_url, git_ref)
                } else if let Some(dl_url) = extract_json_string(&body, "download_url")
                    .or_else(|| extract_json_string(&body, "archive_url"))
                    .or_else(|| extract_json_string(&body, "url"))
                {
                    download_and_extract_toolchain(&dl_url, &dest)?;
                    format!("registry-archive ({})", dl_url)
                } else {
                    return Err(format!(
                        "El servidor ({}) no devolvió 'git_url' ni 'download_url' para el módulo '{}'.\nRespuesta: {}",
                        endpoint, group, body
                    ));
                }
            }
            Err(err) => {
                let _ = fs::remove_dir_all(&dest);
                return Err(format!(
                    "No se pudo descargar el módulo de plataforma '{}' desde el registro:\n  {}\n  -> Si ya cuentas con LLVM multi-target local, puedes activarlo con: zen install target-{} --local",
                    group, err, group
                ));
            }
        }
    };

    if group == host_target_group() && !local_only {
        mode = "host-builtin".to_string();
    }

    let marker = format!(
        "{{\"group\":\"{}\",\"mode\":\"{}\",\"host\":\"{}-{}\"}}\n",
        group,
        json_escape(&mode),
        env::consts::OS,
        env::consts::ARCH
    );
    fs::write(dest.join("installed.json"), marker)
        .map_err(|e| format!("Error guardando estado de target '{}': {}", group, e))?;

    Ok(dest)
}

fn download_and_extract_toolchain(url: &str, dest: &Path) -> Result<(), String> {
    let lower = url.to_lowercase();
    let ext = if lower.ends_with(".zip") {
        "zip"
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        "tar.gz"
    } else {
        "tar.gz"
    };
    let archive_path = dest.join(format!("toolchain.{}", ext));

    let dl_out = Command::new("curl")
        .arg("-sSL")
        .arg("--fail-with-body")
        .arg("--max-time")
        .arg("180")
        .arg("-o")
        .arg(&archive_path)
        .arg(url)
        .output()
        .map_err(|e| format!("No se pudo ejecutar curl para descargar toolchain: {}", e))?;

    if !dl_out.status.success() {
        let _ = fs::remove_file(&archive_path);
        return Err(format!(
            "Error descargando {}: {}",
            url,
            String::from_utf8_lossy(&dl_out.stderr)
        ));
    }

    let extract_res = if ext == "zip" {
        Command::new("unzip")
            .arg("-o")
            .arg(&archive_path)
            .arg("-d")
            .arg(dest)
            .output()
    } else {
        Command::new("tar")
            .arg("-xzf")
            .arg(&archive_path)
            .arg("-C")
            .arg(dest)
            .output()
    };

    let _ = fs::remove_file(&archive_path);

    let out = extract_res.map_err(|e| format!("Error extrayendo toolchain ({}): {}", ext, e))?;
    if !out.status.success() {
        return Err(format!(
            "Fallo extrayendo toolchain:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

pub fn install_global_package(
    spec: &str,
    explicit_ver: Option<&str>,
    explicit_url: Option<&str>,
    force_refresh: bool,
) -> Result<GlobalPackageInstall, String> {
    let (raw_name, inline_ver) = if let Some((n, v)) = spec.split_once('@') {
        (n, Some(v))
    } else {
        (spec, None)
    };
    let pkg_name = sanitize_pkg_name(raw_name)?;
    let requested_ver = explicit_ver
        .or(inline_ver)
        .map(|v| v.trim().trim_start_matches('v'))
        .filter(|v| !v.is_empty())
        .unwrap_or("latest");

    let modules_dir = global_modules_dir()?;
    fs::create_dir_all(&modules_dir)
        .map_err(|e| format!("Error creando {}: {}", modules_dir.display(), e))?;

    let dest = modules_dir.join(&pkg_name);
    let marker = dest.join(".zen_registry_version");

    if dest.exists()
        && !force_refresh
        && requested_ver != "latest"
        && dest.join(".git").exists()
        && fs::read_to_string(&marker)
            .map(|s| s.trim() == requested_ver)
            .unwrap_or(false)
    {
        return Ok(GlobalPackageInstall {
            name: pkg_name,
            version: requested_ver.to_string(),
            module_dir: dest,
            git_url: "cache".to_string(),
            git_ref: requested_ver.to_string(),
            cached: true,
        });
    }

    let info = resolve_registry_package(&pkg_name, requested_ver, explicit_url)?;
    if !info.git_url.starts_with("https://") && !info.git_url.starts_with("http://") {
        return Err(format!(
            "HZ · Registro: URL git inválida '{}'",
            info.git_url
        ));
    }

    if dest.exists() {
        fs::remove_dir_all(&dest)
            .map_err(|e| format!("Error limpiando {}: {}", dest.display(), e))?;
    }

    clone_git_repo(&info.git_url, Some(&info.git_ref), &dest)?;
    let resolved_ver = if requested_ver == "latest" {
        info.git_ref.clone()
    } else {
        info.version.clone()
    };
    let _ = fs::write(&marker, format!("{}\n", resolved_ver));

    // Resolver dependencias transitivas del paquete instalado dentro de su propio zentarget
    let pkg_zentarget = dest.join("zentarget");
    let _ = resolve_project_dependencies(&dest, &pkg_zentarget, force_refresh)?;

    Ok(GlobalPackageInstall {
        name: pkg_name,
        version: resolved_ver,
        module_dir: dest,
        git_url: info.git_url,
        git_ref: info.git_ref,
        cached: false,
    })
}

pub fn uninstall_global_item(raw_name: &str) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.starts_with("target-") || trimmed.starts_with("target_") {
        let group = normalize_target_group(trimmed)
            .ok_or_else(|| format!("Target '{}' desconocido.", trimmed))?;
        let dir = global_targets_dir()?.join(group);
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .map_err(|e| format!("Error eliminando {}: {}", dir.display(), e))?;
            return Ok(format!("Módulo de plataforma '{}' desinstalado.", group));
        }
        return Ok(format!("El módulo '{}' no estaba instalado.", group));
    }

    let safe = sanitize_pkg_name(trimmed)?;
    let mut removed_any = false;
    let mod_dir = global_modules_dir()?.join(&safe);
    if mod_dir.exists() {
        fs::remove_dir_all(&mod_dir)
            .map_err(|e| format!("Error eliminando {}: {}", mod_dir.display(), e))?;
        removed_any = true;
    }
    let bin_name = if cfg!(windows) {
        format!("{}.exe", safe)
    } else {
        safe.clone()
    };
    let bin_path = global_bin_dir()?.join(&bin_name);
    if bin_path.exists() {
        let _ = fs::remove_file(&bin_path);
        removed_any = true;
    }
    if removed_any {
        Ok(format!("Paquete global '{}' desinstalado.", safe))
    } else {
        Ok(format!("El paquete '{}' no estaba instalado.", safe))
    }
}

pub fn list_installed_summary() -> InstalledSummary {
    let host = host_target_group();
    let mut targets = Vec::new();
    let tdir = global_targets_dir().ok();
    for &g in ALL_TARGET_GROUPS {
        let installed = is_target_group_installed(g);
        let note = if g == host {
            "incluido (sistema actual)".to_string()
        } else if installed {
            if let Some(ref td) = tdir {
                let meta =
                    fs::read_to_string(td.join(g).join("installed.json")).unwrap_or_default();
                extract_json_string(&meta, "mode").unwrap_or_else(|| "instalado".to_string())
            } else {
                "instalado".to_string()
            }
        } else {
            "no instalado".to_string()
        };
        targets.push((g.to_string(), installed, note));
    }

    let mut modules = Vec::new();
    if let Ok(mdir) = global_modules_dir() {
        if let Ok(entries) = fs::read_dir(mdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let ver = fs::read_to_string(p.join(".zen_registry_version"))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| "dev".to_string());
                    modules.push((name, ver, p));
                }
            }
        }
    }
    modules.sort_by(|a, b| a.0.cmp(&b.0));

    let mut bins = Vec::new();
    if let Ok(bdir) = global_bin_dir() {
        if let Ok(entries) = fs::read_dir(bdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    bins.push((name, p));
                }
            }
        }
    }
    bins.sort_by(|a, b| a.0.cmp(&b.0));

    InstalledSummary {
        host_target: host,
        targets,
        modules,
        bins,
    }
}

fn clone_git_repo(url: &str, git_ref: Option<&str>, dest: &Path) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("-c")
        .arg("protocol.ext.allow=never")
        .arg("clone")
        .arg("--depth")
        .arg("1");
    if let Some(r) = git_ref {
        if !r.is_empty() && !r.starts_with('-') {
            cmd.arg("--branch").arg(r);
        }
    }
    cmd.arg("--").arg(url).arg(dest);
    let out = cmd
        .output()
        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "HZ: Error clonando {}:\n{}",
            url,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}
