// HZ · Workspace & Project Scaffolding

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::deps::sanitize_pkg_name;
use super::manifest;
use super::mz_parse::{find_manifest, parse_make_zen};

pub fn scaffold_new_project(dir: &Path, pkg_name: &str) -> Result<(), String> {
    let safe_name = sanitize_pkg_name(pkg_name)?;
    fs::create_dir_all(dir)
        .map_err(|e| format!("HZ: Error creando carpeta {}: {}", dir.display(), e))?;

    let main_path = dir.join("Main.zen");
    if !main_path.exists() {
        let main_zen = format!(
            "Lenguaje \"español\"\nPlataforma \"Linux\"\n\nfuncion principal():\n    mostrar \"¡Hola desde {} en Zen Lang!\"\n    retornar 0\n",
            safe_name
        );
        fs::write(&main_path, main_zen)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", main_path.display(), e))?;
    }

    let make_path = dir.join("Make.mz");
    if !make_path.exists() {
        let make_mz = format!(
            "# Make Zen (MZ) — Proyecto {}\nnombre \"{}\"\nversion \"0.1.0\"\nentrada \"Main.zen\"\nplataforma \"Linux\"\nejecutar si\nczl no\n\n# Dependencias estilo Cargo (descomenta o usa `zen agregar`):\n# dep mi_lib ruta \"../mi_lib\"\n# dep red_extra git \"https://github.com/usuario/repo.git\"\n",
            safe_name, safe_name
        );
        fs::write(&make_path, make_mz)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", make_path.display(), e))?;
    }

    let zm_path = dir.join("Manifest.zm");
    if !zm_path.exists() {
        let pkg_id = manifest::sanitize_android_pkg(&safe_name);
        let zm = manifest::render_default_manifest_zm(&safe_name, &pkg_id);
        fs::write(&zm_path, zm)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", zm_path.display(), e))?;
    }

    Ok(())
}

pub fn expand_workspace_members(ws_root: &Path, specs: &[String]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    for spec in specs {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(prefix) = trimmed
            .strip_suffix("/*")
            .or_else(|| trimmed.strip_suffix("\\*"))
        {
            let parent = ws_root.join(prefix);
            if let Ok(entries) = fs::read_dir(&parent) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                children.sort();
                for child in children {
                    if let Ok(canon) = fs::canonicalize(&child) {
                        if seen.insert(canon.clone()) {
                            dirs.push(canon);
                        }
                    }
                }
            }
        } else {
            let p = ws_root.join(trimmed);
            if p.is_dir() {
                if let Ok(canon) = fs::canonicalize(&p) {
                    if seen.insert(canon.clone()) {
                        dirs.push(canon);
                    }
                }
            }
        }
    }
    dirs
}

/// Busca hacia arriba un `Make.mz` con `[workspace]` (si existe) o el `Make.mz` más cercano,
/// devolviendo `(raíz, carpetas_miembro)`.
pub fn discover_workspace_roots(start_dir: &Path) -> (PathBuf, Vec<PathBuf>) {
    let base = fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
    let mut nearest_manifest_dir: Option<PathBuf> = None;
    let mut cursor = Some(base.as_path());

    while let Some(dir) = cursor {
        if let Some(mpath) = find_manifest(dir) {
            if nearest_manifest_dir.is_none() {
                nearest_manifest_dir = Some(dir.to_path_buf());
            }
            if let Ok(cfg) = parse_make_zen(&mpath) {
                if !cfg.workspace_members.is_empty() {
                    let members = expand_workspace_members(dir, &cfg.workspace_members);
                    return (dir.to_path_buf(), members);
                }
            }
        }
        cursor = dir.parent();
    }

    let root = nearest_manifest_dir.unwrap_or(base);
    (root, Vec::new())
}
