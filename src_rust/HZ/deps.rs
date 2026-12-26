// HZ · Deps — Resolución recursiva de dependencias, Zen.lock y actualización de Make.mz

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::czl::collect_zen_files;
use super::mz_parse::{
    find_manifest, is_git_url, is_version_spec, parse_make_zen, DependencySource, DependencySpec,
    ResolvedPackage,
};
use super::registry;

pub fn resolve_project_dependencies(
    project_dir: &Path,
    zentarget_root: &Path,
    force_refresh: bool,
) -> Result<Vec<ResolvedPackage>, String> {
    let Some(manifest_path) = find_manifest(project_dir) else {
        return Ok(Vec::new());
    };
    let cfg = parse_make_zen(&manifest_path)?;
    if cfg.dependencies.is_empty() {
        return Ok(Vec::new());
    }

    let deps_dir = zentarget_root.join("deps");
    fs::create_dir_all(&deps_dir)
        .map_err(|e| format!("HZ: Error creando {}: {}", deps_dir.display(), e))?;

    let sandbox_root = std::env::var("ZEN_WORKSPACE_SANDBOX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| fs::canonicalize(s).ok());

    let mut resolved_map: HashMap<String, ResolvedPackage> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();

    resolve_recursive_deps(
        project_dir,
        &cfg.dependencies,
        &deps_dir,
        sandbox_root.as_deref(),
        force_refresh,
        &mut visited,
        &mut resolved_map,
    )?;

    let mut packages: Vec<ResolvedPackage> = resolved_map.into_values().collect();
    packages.sort_by(|a, b| a.name.cmp(&b.name));

    write_zen_lock(project_dir, &cfg.name, &cfg.version, &packages)?;
    Ok(packages)
}

fn resolve_recursive_deps(
    base_dir: &Path,
    deps: &[DependencySpec],
    deps_dir: &Path,
    sandbox_root: Option<&Path>,
    force_refresh: bool,
    visited: &mut HashSet<String>,
    resolved_map: &mut HashMap<String, ResolvedPackage>,
) -> Result<(), String> {
    for dep in deps {
        if !visited.insert(dep.name.clone()) {
            continue;
        }
        let safe_name = sanitize_pkg_name(&dep.name)?;

        let pkg = match &dep.source {
            DependencySource::Path(rel_path) => {
                let candidate = if Path::new(rel_path).is_absolute() {
                    PathBuf::from(rel_path)
                } else {
                    base_dir.join(rel_path)
                };
                let canon = fs::canonicalize(&candidate).map_err(|_| {
                    format!(
                        "HZ: No se encontró la dependencia local '{}' en '{}'",
                        dep.name,
                        candidate.display()
                    )
                })?;
                if !canon.is_dir() {
                    return Err(format!(
                        "HZ: La ruta de dependencia '{}' ({}) no es una carpeta",
                        dep.name,
                        canon.display()
                    ));
                }
                if let Some(sb) = sandbox_root {
                    if !canon.starts_with(sb) {
                        return Err(format!(
                            "HZ: Ruta fuera del espacio de trabajo permitido para '{}'",
                            dep.name
                        ));
                    }
                }
                let hash = hash_zen_dir(&canon);
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: canon,
                    source_kind: "ruta".to_string(),
                    source_spec: rel_path.clone(),
                    lock_hash: hash,
                    cached: true,
                }
            }
            DependencySource::Git { url, git_ref } => {
                validate_git_url(url, sandbox_root.is_some())?;
                let dest = deps_dir.join(&safe_name);
                let mut cached = false;

                if dest.exists() && !force_refresh && dest.join(".git").exists() {
                    cached = true;
                } else {
                    if dest.exists() {
                        fs::remove_dir_all(&dest).map_err(|e| {
                            format!("HZ: Error limpiando {}: {}", dest.display(), e)
                        })?;
                    }
                    let mut cmd = Command::new("git");
                    cmd.arg("-c")
                        .arg("protocol.ext.allow=never")
                        .arg("clone")
                        .arg("--depth")
                        .arg("1");
                    if let Some(r) = git_ref {
                        if r.starts_with('-') {
                            return Err(format!("HZ: Referencia git inválida '{}'", r));
                        }
                        cmd.arg("--branch").arg(r);
                    }
                    cmd.arg("--").arg(url).arg(&dest);
                    let out = cmd
                        .output()
                        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
                    if !out.status.success() {
                        return Err(format!(
                            "HZ: Error descargando '{}' desde {}:\n{}",
                            dep.name,
                            url,
                            String::from_utf8_lossy(&out.stderr)
                        ));
                    }
                }

                let rev = read_git_head(&dest).unwrap_or_else(|| hash_zen_dir(&dest));
                let spec_desc = match git_ref {
                    Some(r) => format!("{}#{}", url, r),
                    None => url.clone(),
                };
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: dest,
                    source_kind: "git".to_string(),
                    source_spec: spec_desc,
                    lock_hash: rev,
                    cached,
                }
            }
            DependencySource::Registry { version } => {
                let dest = deps_dir.join(&safe_name);
                let marker_path = dest.join(".zen_registry_version");
                let cached_matches = dest.exists()
                    && !force_refresh
                    && dest.join(".git").exists()
                    && fs::read_to_string(&marker_path)
                        .map(|s| s.trim() == version.as_str())
                        .unwrap_or(false);

                let mut cached = false;
                let source_spec: String;

                if cached_matches {
                    cached = true;
                    source_spec = format!("{}@{}", dep.name, version);
                } else {
                    let info = registry::resolve_registry_package(&dep.name, version, None)?;
                    validate_git_url(&info.git_url, sandbox_root.is_some())?;

                    if dest.exists() {
                        fs::remove_dir_all(&dest).map_err(|e| {
                            format!("HZ: Error limpiando {}: {}", dest.display(), e)
                        })?;
                    }
                    let mut cmd = Command::new("git");
                    cmd.arg("-c")
                        .arg("protocol.ext.allow=never")
                        .arg("clone")
                        .arg("--depth")
                        .arg("1");
                    if !info.git_ref.is_empty() && !info.git_ref.starts_with('-') {
                        cmd.arg("--branch").arg(&info.git_ref);
                    }
                    cmd.arg("--").arg(&info.git_url).arg(&dest);
                    let out = cmd
                        .output()
                        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
                    if !out.status.success() {
                        return Err(format!(
                            "HZ: Error clonando '{}' v{} desde {} (rama {}):\n{}",
                            dep.name,
                            version,
                            info.git_url,
                            info.git_ref,
                            String::from_utf8_lossy(&out.stderr)
                        ));
                    }
                    let _ = fs::write(&marker_path, format!("{}\n", version));
                    source_spec = format!(
                        "{}@{} ({}#{})",
                        dep.name, version, info.git_url, info.git_ref
                    );
                }

                let rev = read_git_head(&dest).unwrap_or_else(|| hash_zen_dir(&dest));
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: dest,
                    source_kind: "registro".to_string(),
                    source_spec,
                    lock_hash: rev,
                    cached,
                }
            }
        };

        let child_root = pkg.root_dir.clone();
        resolved_map.insert(dep.name.clone(), pkg);

        if let Some(child_manifest) = find_manifest(&child_root) {
            let child_cfg = parse_make_zen(&child_manifest)?;
            if !child_cfg.dependencies.is_empty() {
                resolve_recursive_deps(
                    &child_root,
                    &child_cfg.dependencies,
                    deps_dir,
                    sandbox_root,
                    force_refresh,
                    visited,
                    resolved_map,
                )?;
            }
        }
    }
    Ok(())
}

pub(crate) fn sanitize_pkg_name(name: &str) -> Result<String, String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "HZ: Nombre de paquete inválido '{}' (usa letras, números, '_' o '-')",
            name
        ));
    }
    Ok(name.to_string())
}

fn validate_git_url(url: &str, sandboxed: bool) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains(char::is_whitespace)
        || trimmed.to_lowercase().contains("ext::")
    {
        return Err(format!("HZ: URL git no permitida: '{}'", url));
    }
    let lower = trimmed.to_lowercase();
    if sandboxed {
        if !lower.starts_with("https://") && !lower.starts_with("http://") {
            return Err(format!(
                "HZ: En modo web solo se permiten repositorios git https:// o http:// ('{}')",
                url
            ));
        }
    } else if !is_git_url(trimmed) {
        return Err(format!("HZ: URL git inválida: '{}'", url));
    }
    Ok(())
}

fn read_git_head(repo_dir: &Path) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .arg("rev-parse")
        .arg("--short=12")
        .arg("HEAD")
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

fn hash_zen_dir(dir: &Path) -> String {
    let mut files = Vec::new();
    let _ = collect_zen_files(dir, &mut files);
    files.sort();
    let mut hash: u64 = 0xcbf29ce484222325;
    for f in files {
        if let Ok(rel) = f.strip_prefix(dir) {
            for b in rel.to_string_lossy().as_bytes() {
                hash ^= *b as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        if let Ok(bytes) = fs::read(&f) {
            for b in bytes {
                hash ^= b as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    format!("{:016x}", hash)
}

fn write_zen_lock(
    project_dir: &Path,
    pkg_name: &str,
    pkg_version: &str,
    packages: &[ResolvedPackage],
) -> Result<(), String> {
    let mut buf = String::new();
    buf.push_str("# Zen.lock — Archivo generado automáticamente por HZ (no editar a mano)\n");
    buf.push_str(&format!("paquete = \"{}\"\n", pkg_name));
    buf.push_str(&format!("version = \"{}\"\n\n", pkg_version));
    for p in packages {
        buf.push_str("[[dependencia]]\n");
        buf.push_str(&format!("nombre = \"{}\"\n", p.name));
        buf.push_str(&format!("origen = \"{}\"\n", p.source_kind));
        buf.push_str(&format!("fuente = \"{}\"\n", p.source_spec));
        buf.push_str(&format!("hash = \"{}\"\n\n", p.lock_hash));
    }
    let lock_path = project_dir.join("Zen.lock");
    if let Ok(existing) = fs::read_to_string(&lock_path) {
        if existing == buf {
            return Ok(());
        }
    }
    fs::write(&lock_path, buf)
        .map_err(|e| format!("HZ: Error escribiendo {}: {}", lock_path.display(), e))
}

pub fn add_dependency_to_manifest(
    project_dir: &Path,
    dep_name: &str,
    target_spec: &str,
    git_ref: Option<&str>,
) -> Result<PathBuf, String> {
    let safe_name = sanitize_pkg_name(dep_name)?;
    let manifest_path = find_manifest(project_dir).unwrap_or_else(|| project_dir.join("Make.mz"));

    let mut content = if manifest_path.exists() {
        fs::read_to_string(&manifest_path)
            .map_err(|e| format!("HZ: Error leyendo {}: {}", manifest_path.display(), e))?
    } else {
        let pkg = project_dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("proyecto_zen");
        format!(
            "# Make Zen (MZ) — Proyecto Zen\nnombre \"{}\"\nversion \"0.1.0\"\nentrada \"Main.zen\"\nplataforma \"Linux\"\nejecutar si\nczl si\n",
            pkg
        )
    };

    let new_line = if is_git_url(target_spec) {
        match git_ref {
            Some(r) => format!("dep {} git \"{}\" rama \"{}\"", safe_name, target_spec, r),
            None => format!("dep {} git \"{}\"", safe_name, target_spec),
        }
    } else if is_version_spec(target_spec) {
        let ver = target_spec.trim().trim_start_matches('v');
        format!("dep {} \"{}\"", safe_name, ver)
    } else {
        format!("dep {} ruta \"{}\"", safe_name, target_spec)
    };

    let mut replaced = false;
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    for line in &mut lines {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.starts_with("dep ")
            || lower.starts_with("dependencia ")
            || lower.starts_with("dependency ")
        {
            let rest = trimmed
                .splitn(2, char::is_whitespace)
                .nth(1)
                .unwrap_or("")
                .trim();
            let existing_name = rest.split([' ', '\t', '=']).next().unwrap_or("");
            if existing_name == safe_name {
                *line = new_line.clone();
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        lines.push(new_line);
    }

    content = lines.join("\n");
    if !content.ends_with('\n') {
        content.push('\n');
    }
    fs::write(&manifest_path, content)
        .map_err(|e| format!("HZ: Error guardando {}: {}", manifest_path.display(), e))?;
    Ok(manifest_path)
}
