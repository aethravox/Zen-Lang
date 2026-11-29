// Zen Lang — Arquitectura modular del compilador Stage 0 en Rust
pub mod core;

#[path = "FZ/mod.rs"]
pub mod fz;
#[path = "HZ/mod.rs"]
pub mod hz;
#[path = "LLVMZ/mod.rs"]
pub mod llvmz;
#[path = "RZ/mod.rs"]
pub mod rz;
#[path = "SZ/mod.rs"]
pub mod sz;
#[path = "VGZ/mod.rs"]
pub mod vgz;
#[path = "VMZ/mod.rs"]
pub mod vmz;
#[path = "3DZ/mod.rs"]
pub mod z3d;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{
    builtin_fn_sigs, check_program, lex, parse, CheckedInfo, FnSig, Program, SourceMap, ZenType,
};

#[derive(Debug)]
pub struct LoadedProject {
    pub source_map: SourceMap,
    pub programs: Vec<Program>,
    pub checked_map: HashMap<String, CheckedInfo>,
    pub platforms: Vec<String>,
}

pub fn load_project(entry_file: &Path, std_root: Option<&Path>) -> Result<LoadedProject, String> {
    load_project_with_deps(entry_file, std_root, &HashMap::new())
}

pub fn load_project_with_deps(
    entry_file: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
) -> Result<LoadedProject, String> {
    let mut sm = SourceMap::new();
    let mut visited = HashSet::new();
    let mut raw_programs = Vec::new();

    let entry_canon = fs::canonicalize(entry_file)
        .map_err(|e| format!("No se pudo abrir '{}': {}", entry_file.display(), e))?;
    let entry_dir = entry_canon.parent().unwrap_or_else(|| Path::new("."));

    let (ws_root, ws_members) = crate::hz::discover_workspace_roots(entry_dir);
    let mut effective_deps = dep_roots.clone();
    for mdir in &ws_members {
        let mname = crate::hz::find_manifest(mdir)
            .and_then(|p| crate::hz::parse_make_zen(&p).ok())
            .map(|c| c.name)
            .or_else(|| {
                mdir.file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            });
        if let Some(name) = mname {
            effective_deps.entry(name).or_insert_with(|| mdir.clone());
        }
    }

    let mut scan_roots = Vec::new();
    scan_roots.push(ws_root);
    for m in &ws_members {
        scan_roots.push(m.clone());
    }
    scan_roots.push(entry_dir.to_path_buf());
    for d in effective_deps.values() {
        scan_roots.push(d.clone());
    }
    let registered_modules = index_registered_modules(&scan_roots)?;

    load_file_recursive(
        entry_file,
        std_root,
        &effective_deps,
        &registered_modules,
        &mut sm,
        &mut visited,
        &mut raw_programs,
    )?;

    let mut global_sigs: HashMap<String, FnSig> = builtin_fn_sigs();
    let mut global_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
    for prog in &raw_programs {
        for s in &prog.structs {
            let fields: Vec<(String, ZenType)> = s
                .fields
                .iter()
                .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
                .collect();
            let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
            global_sigs.insert(
                s.name.clone(),
                FnSig {
                    params,
                    ret: ZenType::Struct(s.name.clone()),
                },
            );
            global_structs.insert(s.name.clone(), fields);
        }
        for f in &prog.functions {
            let params = f
                .params
                .iter()
                .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                .collect();
            let ret = f.return_type.clone().unwrap_or(ZenType::Int);
            global_sigs.insert(f.name.clone(), FnSig { params, ret });
        }
    }

    let mut checked_map = HashMap::new();
    let mut platforms = Vec::new();
    for prog in &raw_programs {
        let info = check_program(prog, &global_sigs, &global_structs)
            .map_err(|d| sm.format_diagnostic(&d))?;
        checked_map.insert(prog.path.clone(), info);
        for p in &prog.platforms {
            if !platforms.contains(p) {
                platforms.push(p.clone());
            }
        }
    }

    Ok(LoadedProject {
        source_map: sm,
        programs: raw_programs,
        checked_map,
        platforms,
    })
}

fn index_registered_modules(roots: &[PathBuf]) -> Result<HashMap<String, PathBuf>, String> {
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

fn load_file_recursive(
    file_path: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
    sm: &mut SourceMap,
    visited: &mut HashSet<String>,
    out_programs: &mut Vec<Program>,
) -> Result<(), String> {
    let canonical = fs::canonicalize(file_path)
        .map_err(|e| format!("No se pudo abrir '{}': {}", file_path.display(), e))?;
    let visit_key = format!("file::{}", canonical.display());
    if !visited.insert(visit_key) {
        return Ok(());
    }

    let content = fs::read_to_string(&canonical)
        .map_err(|e| format!("Error leyendo '{}': {}", canonical.display(), e))?;
    let display_path = file_path.display().to_string();
    let parent_dir = canonical.parent().unwrap_or_else(|| Path::new("."));

    load_source_recursive(
        display_path,
        content,
        parent_dir,
        std_root,
        dep_roots,
        registered_modules,
        sm,
        visited,
        out_programs,
    )
}

fn load_source_recursive(
    display_path: String,
    content: String,
    parent_dir: &Path,
    std_root: Option<&Path>,
    dep_roots: &HashMap<String, PathBuf>,
    registered_modules: &HashMap<String, PathBuf>,
    sm: &mut SourceMap,
    visited: &mut HashSet<String>,
    out_programs: &mut Vec<Program>,
) -> Result<(), String> {
    let fid = sm.add_file(display_path.clone(), content.clone());
    let (tokens, _) = lex(fid, &content).map_err(|d| sm.format_diagnostic(&d))?;
    let prog = parse(fid, display_path, tokens).map_err(|d| sm.format_diagnostic(&d))?;

    for imp in &prog.imports {
        match resolve_import(
            &imp.module_or_path,
            parent_dir,
            std_root,
            dep_roots,
            registered_modules,
        ) {
            Some(ResolvedImport::File(target_file)) => {
                load_file_recursive(
                    &target_file,
                    std_root,
                    dep_roots,
                    registered_modules,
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
                    load_source_recursive(
                        emb_path,
                        source.to_string(),
                        parent_dir,
                        std_root,
                        dep_roots,
                        registered_modules,
                        sm,
                        visited,
                        out_programs,
                    )?;
                }
            }
            None => {
                return Err(format!(
                    "No se encontró el módulo o archivo importado '{}' (desde {}:{})",
                    imp.module_or_path, prog.path, imp.span.line
                ));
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
