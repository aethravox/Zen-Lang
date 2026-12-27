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

mod project_loader;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{
    builtin_fn_sigs, CheckedInfo, FnSig, Program, SourceMap, ZenType,
};

use project_loader::{index_registered_modules, load_file_recursive};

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
        for ef in &prog.extern_fns {
            let params = ef
                .params
                .iter()
                .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                .collect();
            global_sigs.insert(
                ef.name.clone(),
                FnSig {
                    params,
                    ret: ef.return_type.clone(),
                },
            );
        }
    }

    let mut checked_map = HashMap::new();
    let mut platforms = Vec::new();
    for prog in &raw_programs {
        let local_structs: HashSet<&str> = prog.structs.iter().map(|s| s.name.as_str()).collect();
        let local_fns: HashSet<&str> = prog.functions.iter().map(|f| f.name.as_str()).collect();
        let mut ext_vis = crate::core::VisibilityRules::default();
        for other in &raw_programs {
            if other.path == prog.path {
                continue;
            }
            for s in &other.structs {
                if local_structs.contains(s.name.as_str()) {
                    continue;
                }
                if !s.is_pub {
                    ext_vis.private_structs.insert(s.name.clone());
                }
                if !s.private_fields.is_empty() {
                    let entry = ext_vis.private_fields.entry(s.name.clone()).or_default();
                    for pf in &s.private_fields {
                        entry.insert(pf.clone());
                    }
                }
            }
            for f in &other.functions {
                if local_fns.contains(f.name.as_str()) {
                    continue;
                }
                if !f.is_pub {
                    ext_vis.private_fns.insert(f.name.clone());
                }
            }
            for ef in &other.extern_fns {
                if local_fns.contains(ef.name.as_str()) {
                    continue;
                }
                if !ef.is_pub {
                    ext_vis.private_fns.insert(ef.name.clone());
                }
            }
        }
        let info = crate::core::check_program_with_visibility(
            prog,
            &global_sigs,
            &global_structs,
            &ext_vis,
        )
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

