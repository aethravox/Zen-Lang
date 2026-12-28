use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{lex, parse, Program, SourceMap};

pub(crate) fn index_registered_modules(roots: &[PathBuf]) -> Result<HashMap<String, PathBuf>, String> {
    let mut modules: HashMap<String, PathBuf> = HashMap::new();
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();

    for root in roots {
        let Ok(canon_root) = fs::canonicalize(root) else {
            continue;
        };
        if !canon_root.is_dir() {
            continue;
        }
        scan_zen_dir_for_registers(&canon_root, &mut visited_dirs, &mut modules)?;
    }
    Ok(modules)
}

fn scan_zen_dir_for_registers(
    dir: &Path,
    visited_dirs: &mut HashSet<PathBuf>,
    modules: &mut HashMap<String, PathBuf>,
) -> Result<(), String> {
    let Ok(canon_dir) = fs::canonicalize(dir) else {
        return Ok(());
    };
    if !visited_dirs.insert(canon_dir.clone()) {
        return Ok(());
    }

    let Ok(entries) = fs::read_dir(&canon_dir) else {
        return Ok(());
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(
                name,
                ".git" | "target" | "zentarget" | "node_modules" | ".zen"
            ) {
                continue;
            }
            scan_zen_dir_for_registers(&path, visited_dirs, modules)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("zen") {
            if let Some(reg_name) = extract_registered_name(&path) {
                let canon_file = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if let Some(existing) = modules.get(&reg_name) {
                    if *existing != canon_file {
                        return Err(format!(
                            "Conflicto de módulo registrado: '{}' está declarado tanto en '{}' como en '{}'",
                            reg_name,
                            existing.display(),
                            canon_file.display()
                        ));
                    }
                } else {
                    modules.insert(reg_name, canon_file);
                }
            }
        }
    }
    Ok(())
}

fn extract_registered_name(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        for prefix in ["Registrar", "registrar", "Register", "register"] {
            if let Some(rest) = line.strip_prefix(prefix) {
                let next_ch = rest.chars().next();
                if matches!(next_ch, Some(c) if c.is_whitespace() || c == '"' || c == '\'') {
                    let trimmed = rest.trim();
                    if let Some(quoted) = extract_quoted_str(trimmed) {
                        let name = quoted.trim();
                        if !name.is_empty() {
                            return Some(name.to_string());
                        }
                    }
                    return None;
                }
            }
        }
        let is_header_dir = [
            "Lenguaje",
            "lenguaje",
            "Language",
            "language",
            "Plataforma",
            "plataforma",
            "Platform",
            "platform",
            "Memoria",
            "memoria",
            "Memory",
            "memory",
            "importar",
            "import",
            "incluye",
            "incluir",
            "include",
            "extern",
        ]
        .iter()
        .any(|p| {
            line.strip_prefix(p)
                .and_then(|r| r.chars().next())
                .map(|c| c.is_whitespace() || c == '"' || c == '\'')
                .unwrap_or(false)
        });
        if !is_header_dir {
            break;
        }
    }
    None
}

fn extract_quoted_str(s: &str) -> Option<String> {
    let mut chars = s.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

enum ResolvedImport {
    File(PathBuf),
    Embedded {
        key: &'static str,
        display_path: String,
        source: &'static str,
    },
}

pub fn embedded_std_module(_spec: &str) -> Option<(&'static str, &'static str)> {
    None
}

pub(crate) struct LiveLoadError {
    pub(crate) file_path: String,
    pub(crate) line: usize,
    pub(crate) col: usize,
    pub(crate) len: usize,
    pub(crate) message: String,
    pub(crate) formatted: String,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn load_file_recursive_live(
    file_path: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
    overrides: &HashMap<PathBuf, String>,
    sm: &mut SourceMap,
    visited: &mut HashSet<String>,
    out_programs: &mut Vec<Program>,
) -> Result<(), LiveLoadError> {
    let canonical = fs::canonicalize(file_path).map_err(|e| {
        let msg = format!("No se pudo abrir '{}': {}", file_path.display(), e);
        LiveLoadError {
            file_path: file_path.display().to_string(),
            line: 1,
            col: 1,
            len: 1,
            message: msg.clone(),
            formatted: msg,
        }
    })?;
    let visit_key = format!("file::{}", canonical.display());
    if !visited.insert(visit_key) {
        return Ok(());
    }

    let content = if let Some(mem_src) = overrides.get(&canonical).or_else(|| overrides.get(file_path)) {
        mem_src.clone()
    } else {
        fs::read_to_string(&canonical).map_err(|e| {
            let msg = format!("Error leyendo '{}': {}", canonical.display(), e);
            LiveLoadError {
                file_path: file_path.display().to_string(),
                line: 1,
                col: 1,
                len: 1,
                message: msg.clone(),
                formatted: msg,
            }
        })?
    };
    let display_path = file_path.display().to_string();
    let parent_dir = canonical.parent().unwrap_or_else(|| Path::new("."));

    load_source_recursive_live(
        display_path,
        content,
        parent_dir,
        std_root,
        dep_roots,
        registered_modules,
        overrides,
        sm,
        visited,
        out_programs,
    )
}

pub(crate) fn load_file_recursive(
    file_path: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
    sm: &mut SourceMap,
    visited: &mut HashSet<String>,
    out_programs: &mut Vec<Program>,
) -> Result<(), String> {
    let empty_overrides = HashMap::new();
    load_file_recursive_live(
        file_path,
        std_root,
        dep_roots,
        registered_modules,
        &empty_overrides,
        sm,
        visited,
        out_programs,
    )
    .map_err(|e| e.formatted)
}

#[allow(clippy::too_many_arguments)]
fn load_source_recursive_live(
    display_path: String,
    content: String,
    parent_dir: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
    overrides: &HashMap<PathBuf, String>,
    sm: &mut SourceMap,
    visited: &mut HashSet<String>,
    out_programs: &mut Vec<Program>,
) -> Result<(), LiveLoadError> {
    let fid = sm.add_file(display_path.clone(), content.clone());
    let (tokens, _) = lex(fid, &content).map_err(|d| {
        let fpath = sm
            .get(d.span.file_id)
            .map(|f| f.path.clone())
            .unwrap_or_else(|| display_path.clone());
        LiveLoadError {
            file_path: fpath,
            line: d.span.line.max(1),
            col: d.span.col.max(1),
            len: d.span.len.max(1),
            message: d.message.clone(),
            formatted: sm.format_diagnostic(&d),
        }
    })?;
    let prog = parse(fid, display_path.clone(), tokens).map_err(|d| {
        let fpath = sm
            .get(d.span.file_id)
            .map(|f| f.path.clone())
            .unwrap_or_else(|| display_path.clone());
        LiveLoadError {
            file_path: fpath,
            line: d.span.line.max(1),
            col: d.span.col.max(1),
            len: d.span.len.max(1),
            message: d.message.clone(),
            formatted: sm.format_diagnostic(&d),
        }
    })?;

    for imp in &prog.imports {
        match resolve_import(
            &imp.module_or_path,
            parent_dir,
            std_root,
            dep_roots,
            registered_modules,
        ) {
            Some(ResolvedImport::File(target_file)) => {
                load_file_recursive_live(
                    &target_file,
                    std_root,
                    dep_roots,
                    registered_modules,
                    overrides,
                    sm,
                    visited,
                    out_programs,
                )?;
            }
            Some(ResolvedImport::Embedded {
                key,
                display_path: emb_path,
                source,
            }) => {
                let visit_key = format!("std::{}", key);
                if visited.insert(visit_key) {
                    load_source_recursive_live(
                        emb_path,
                        source.to_string(),
                        parent_dir,
                        std_root,
                        dep_roots,
                        registered_modules,
                        overrides,
                        sm,
                        visited,
                        out_programs,
                    )?;
                }
            }
            None => {
                let msg = format!(
                    "No se encontró el módulo o archivo importado '{}'",
                    imp.module_or_path
                );
                let formatted = format!(
                    "{} (desde {}:{})",
                    msg, prog.path, imp.span.line
                );
                return Err(LiveLoadError {
                    file_path: prog.path.clone(),
                    line: imp.span.line.max(1),
                    col: imp.span.col.max(1),
                    len: imp.span.len.max(1),
                    message: msg,
                    formatted,
                });
            }
        }
    }

    out_programs.push(prog);
    Ok(())
}

fn resolve_import(
    spec: &str,
    current_dir: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
) -> Option<ResolvedImport> {
    let candidates = [
        current_dir.join(spec),
        current_dir.join(format!("{}.zen", spec)),
        current_dir.join(spec).join("mod.zen"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(ResolvedImport::File(c));
        }
    }

    // Módulos registrados mediante `Registrar "..."` / `Register "..."` en cualquier carpeta del proyecto o workspace
    if let Some(reg_file) = registered_modules.get(spec) {
        if reg_file.is_file() {
            return Some(ResolvedImport::File(reg_file.clone()));
        }
    }

    // Buscar en dependencias declaradas en Make.mz / Zen.mz (estilo Cargo)
    if let Some((pkg_name, sub_path)) = spec.split_once('/') {
        if let Some(dep_dir) = dep_roots.get(pkg_name) {
            let sub_candidates = [
                dep_dir.join(sub_path),
                dep_dir.join(format!("{}.zen", sub_path)),
                dep_dir.join(sub_path).join("mod.zen"),
                dep_dir.join("src").join(sub_path),
                dep_dir.join("src").join(format!("{}.zen", sub_path)),
                dep_dir.join("src").join(sub_path).join("mod.zen"),
            ];
            for c in sub_candidates {
                if c.is_file() {
                    return Some(ResolvedImport::File(c));
                }
            }
        }
    } else if let Some(dep_dir) = dep_roots.get(spec) {
        let pkg_candidates = [
            dep_dir.join("mod.zen"),
            dep_dir.join("src").join("mod.zen"),
            dep_dir.join("Main.zen"),
            dep_dir.join(format!("{}.zen", spec)),
            dep_dir.join("src").join(format!("{}.zen", spec)),
        ];
        for c in pkg_candidates {
            if c.is_file() {
                return Some(ResolvedImport::File(c));
            }
        }
    }

    // Librería estándar integrada dentro del binario del compilador
    if let Some((key, source)) = embedded_std_module(spec) {
        return Some(ResolvedImport::Embedded {
            key,
            display_path: format!("<std:{}>", key),
            source,
        });
    }

    // Módulos instalados globalmente con `zen install <nombre>` (~/.zen/modules/)
    if let Ok(global_mods) = crate::hz::registry::global_modules_dir() {
        if let Some((pkg_name, sub_path)) = spec.split_once('/') {
            let pkg_dir = global_mods.join(pkg_name);
            if pkg_dir.is_dir() {
                let sub_candidates = [
                    pkg_dir.join(sub_path),
                    pkg_dir.join(format!("{}.zen", sub_path)),
                    pkg_dir.join(sub_path).join("mod.zen"),
                    pkg_dir.join("src").join(sub_path),
                    pkg_dir.join("src").join(format!("{}.zen", sub_path)),
                    pkg_dir.join("src").join(sub_path).join("mod.zen"),
                ];
                for c in sub_candidates {
                    if c.is_file() {
                        return Some(ResolvedImport::File(c));
                    }
                }
            }
        } else {
            let pkg_dir = global_mods.join(spec);
            if pkg_dir.is_dir() {
                let pkg_candidates = [
                    pkg_dir.join("mod.zen"),
                    pkg_dir.join("lib.zen"),
                    pkg_dir.join("src").join("mod.zen"),
                    pkg_dir.join("src").join("lib.zen"),
                    pkg_dir.join(format!("{}.zen", spec)),
                    pkg_dir.join("src").join(format!("{}.zen", spec)),
                    pkg_dir.join("Main.zen"),
                ];
                for c in pkg_candidates {
                    if c.is_file() {
                        return Some(ResolvedImport::File(c));
                    }
                }
            }
        }
    }

    if let Some(root) = std_root {
        let std_candidates = [
            root.join(spec),
            root.join(format!("{}.zen", spec)),
            root.join(spec).join("mod.zen"),
        ];
        for c in std_candidates {
            if c.is_file() {
                return Some(ResolvedImport::File(c));
            }
        }
    }
    None
}
