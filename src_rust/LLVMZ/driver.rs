use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

use crate::core::{BuildProgress, CheckedInfo, FnSig, Program, ZenType};

use super::emit_module::emit_module_ir_with_externs;
use super::ir_types::ExternCAbi;
use super::linker::{apply_llvm_lib_env, find_tool, link_target, write_embedded_sysroot};
use super::list_hints::infer_project_list_types;
use super::llvm_so;
use super::platform::{ModuleBuildStatus, TargetBuildResult, TargetPlatform};
use super::rt_linux::emit_linux_x64_nostd_rt_ir;
use super::rt_portable::emit_portable_nostd_rt_ir;
use super::rt_windows::emit_windows_x64_nostd_rt_ir;

pub fn assemble_link_linux_x64(ir_path: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    assemble_link_linux_x64_with_opt(ir_path, output_dir, false)
}

pub fn assemble_link_linux_x64_with_opt(
    ir_path: &Path,
    output_dir: &Path,
    release: bool,
) -> Result<PathBuf, String> {
    let linker = find_tool(&["ld.lld-23", "ld.lld", "ld"])
        .ok_or_else(|| "No se encontró ld.lld-23/ld.lld/ld para enlazar".to_string())?;

    fs::create_dir_all(output_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", output_dir.display(), e))?;
    let ir_dir = output_dir.join("ir");
    let obj_dir = output_dir.join("obj");
    fs::create_dir_all(&ir_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", ir_dir.display(), e))?;
    fs::create_dir_all(&obj_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", obj_dir.display(), e))?;

    let ir_code = fs::read_to_string(ir_path)
        .map_err(|e| format!("No se pudo leer {}: {}", ir_path.display(), e))?;
    let ir_obj = obj_dir.join("zen_backend_generated.o");
    let ir_hash_path = obj_dir.join("zen_backend_generated.hash");
    let opt_tag = if release { "O3" } else { "O2" };
    let ir_key = format!("{}:{}", opt_tag, fnv1a_hex(&ir_code));
    let ir_cached = ir_obj.is_file()
        && fs::read_to_string(&ir_hash_path)
            .map(|h| h.trim() == ir_key)
            .unwrap_or(false);
    if !ir_cached {
        compile_ir_to_obj_with_opt(ir_path, &ir_obj, &ir_code, TargetPlatform::LinuxX64, release)?;
        let _ = fs::write(&ir_hash_path, &ir_key);
    }

    let runtime_ll = ir_dir.join("0_zen_nostd_rt.ll");
    let runtime_obj = obj_dir.join("0_zen_nostd_rt.o");
    let runtime_hash_path = obj_dir.join("0_zen_nostd_rt.hash");
    let runtime_ir = emit_linux_x64_nostd_rt_ir();
    let rt_key = format!("{}:{}", opt_tag, fnv1a_hex(&runtime_ir));
    let rt_cached = runtime_obj.is_file()
        && fs::read_to_string(&runtime_hash_path)
            .map(|h| h.trim() == rt_key)
            .unwrap_or(false);
    if !rt_cached {
        compile_ir_to_obj_with_opt(
            &runtime_ll,
            &runtime_obj,
            &runtime_ir,
            TargetPlatform::LinuxX64,
            release,
        )?;
        let _ = fs::write(&runtime_hash_path, &rt_key);
    }

    let ir_stem = ir_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "zen_out".to_string());
    let output = output_dir.join(ir_stem);
    let uses_llvm_bridge = ir_code.contains("call i64 @zen_rt_llvm_") || ir_code.contains("call ptr @zen_rt_llvm_");
    if uses_llvm_bridge {
        let ffi_ll = ir_dir.join("0b_zen_ffi_entry.ll");
        let ffi_obj = obj_dir.join("0b_zen_ffi_entry.o");
        let ffi_hash_path = obj_dir.join("0b_zen_ffi_entry.hash");
        let ffi_ir = emit_linux_x64_ffi_entry_ir();
        let ffi_key = format!("ffi-entry-v1:{}:{}", opt_tag, fnv1a_hex(ffi_ir));
        let ffi_cached = ffi_obj.is_file()
            && fs::read_to_string(&ffi_hash_path)
                .map(|h| h.trim() == ffi_key)
                .unwrap_or(false);
        if !ffi_cached {
            compile_ir_to_obj_with_opt(
                &ffi_ll,
                &ffi_obj,
                ffi_ir,
                TargetPlatform::LinuxX64,
                release,
            )?;
            let _ = fs::write(&ffi_hash_path, &ffi_key);
        }

        let llvm_so_ll = ir_dir.join("0c_zen_llvm_so.ll");
        let llvm_so_obj = obj_dir.join("0c_zen_llvm_so.o");
        let llvm_so_hash_path = obj_dir.join("0c_zen_llvm_so.hash");
        let llvm_so_ir = llvm_so::emit_llvm_so_bridge_linux_x64_ir();
        let llvm_so_key = format!("llvm-so-v1:{}:{}", opt_tag, fnv1a_hex(llvm_so_ir));
        let llvm_so_cached = llvm_so_obj.is_file()
            && fs::read_to_string(&llvm_so_hash_path)
                .map(|h| h.trim() == llvm_so_key)
                .unwrap_or(false);
        if !llvm_so_cached {
            compile_ir_to_obj_with_opt(
                &llvm_so_ll,
                &llvm_so_obj,
                llvm_so_ir,
                TargetPlatform::LinuxX64,
                release,
            )?;
            let _ = fs::write(&llvm_so_hash_path, &llvm_so_key);
        }

        if ir_cached && rt_cached && ffi_cached && llvm_so_cached && output.is_file() {
            return Ok(output);
        }
        let mut link_cmd = Command::new(&linker);
        apply_llvm_lib_env(&mut link_cmd, &linker);
        let link_out = link_cmd
            .arg("-dynamic-linker")
            .arg("/lib64/ld-linux-x86-64.so.2")
            .arg("-L/usr/lib/x86_64-linux-gnu")
            .arg("-L/lib/x86_64-linux-gnu")
            .arg("-e")
            .arg("_zen_ffi_start")
            .arg("--gc-sections")
            .arg(&runtime_obj)
            .arg(&ffi_obj)
            .arg(&llvm_so_obj)
            .arg(&ir_obj)
            .arg("-lc")
            .arg("-o")
            .arg(&output)
            .output()
            .map_err(|e| format!("Error enlazando con {}: {}", linker, e))?;
        if !link_out.status.success() {
            return Err(format!(
                "Linker {} error:\n{}",
                linker,
                String::from_utf8_lossy(&link_out.stderr)
            ));
        }
        return Ok(output);
    }

    if ir_cached && rt_cached && output.is_file() {
        return Ok(output);
    }
    let mut link_cmd = Command::new(&linker);
    apply_llvm_lib_env(&mut link_cmd, &linker);
    let link_out = link_cmd
        .arg("-static")
        .arg("-e")
        .arg("_start")
        .arg("--gc-sections")
        .arg(&runtime_obj)
        .arg(&ir_obj)
        .arg("-o")
        .arg(&output)
        .output()
        .map_err(|e| format!("Error enlazando con {}: {}", linker, e))?;
    if !link_out.status.success() {
        return Err(format!(
            "Linker {} error:\n{}",
            linker,
            String::from_utf8_lossy(&link_out.stderr)
        ));
    }
    Ok(output)
}

fn emit_linux_x64_ffi_entry_ir() -> &'static str {
    r#"; Zen Lang C FFI entry shim (flushes libc stdio buffers on exit)
target triple = "x86_64-unknown-linux-gnu"

declare void @zen_rt_init_args(i64, ptr)
declare i32 @main()
declare i32 @fflush(ptr)

define i32 @zen_ffi_run_main() {
entry:
  %rc = call i32 @main()
  %ignored = call i32 @fflush(ptr null)
  ret i32 %rc
}

define void @_zen_ffi_start() #0 {
  call void asm sideeffect "movq (%rsp), %rdi\0Aleaq 8(%rsp), %rsi\0Aandq $$-16, %rsp\0Acall zen_rt_init_args\0Acall zen_ffi_run_main\0Amovq %rax, %rdi\0Amovq $$60, %rax\0Asyscall", ""()
  unreachable
}

attributes #0 = { naked }
"#
}

pub fn detect_jobs(requested: Option<usize>) -> usize {
    match requested {
        Some(n) => n.max(1),
        None => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4),
    }
}

pub fn detect_llvm_version() -> String {
    if let Some(lib_ver) = llvm_so::detected_llvm_lib_version() {
        return lib_ver;
    }
    if let Some(llc) = find_tool(&["llc-23", "llc"]) {
        let mut ver_cmd = Command::new(&llc);
        apply_llvm_lib_env(&mut ver_cmd, &llc);
        if let Ok(out) = ver_cmd.arg("--version").output() {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if line.contains("LLVM version") {
                    return line.trim().to_string();
                }
            }
        }
    }
    "LLVM 23 (toolchain check)".to_string()
}

pub fn compile_target(
    programs: &[Program],
    checked_map: &HashMap<String, CheckedInfo>,
    entry_path: &Path,
    zentarget_root: &Path,
    target: TargetPlatform,
    jobs: Option<usize>,
    force_rebuild: bool,
) -> Result<TargetBuildResult, String> {
    compile_target_with_profile(
        programs,
        checked_map,
        entry_path,
        zentarget_root,
        target,
        jobs,
        force_rebuild,
        false,
    )
}

pub fn compile_target_with_profile(
    programs: &[Program],
    checked_map: &HashMap<String, CheckedInfo>,
    entry_path: &Path,
    zentarget_root: &Path,
    target: TargetPlatform,
    jobs: Option<usize>,
    force_rebuild: bool,
    release: bool,
) -> Result<TargetBuildResult, String> {
    compile_target_with_progress(
        programs,
        checked_map,
        entry_path,
        zentarget_root,
        target,
        jobs,
        force_rebuild,
        release,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compile_target_with_progress(
    programs: &[Program],
    checked_map: &HashMap<String, CheckedInfo>,
    entry_path: &Path,
    zentarget_root: &Path,
    target: TargetPlatform,
    jobs: Option<usize>,
    force_rebuild: bool,
    release: bool,
    package_name: Option<&str>,
    package_version: Option<&str>,
) -> Result<TargetBuildResult, String> {
    let start = Instant::now();
    let jobs_used = detect_jobs(jobs);
    let llvm_version = detect_llvm_version();
    let profile_tag = if release { "release-O3" } else { "dev-O2" };

    let target_dir = if release {
        zentarget_root.join("release").join(target.name())
    } else {
        zentarget_root.join(target.name())
    };
    let fallback_pkg = entry_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("proyecto_zen");
    let pkg_label = package_name.unwrap_or(fallback_pkg);
    let pkg_slug: String = pkg_label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cache_dir = target_dir.join("pkgs").join(&pkg_slug);
    let ir_dir = cache_dir.join("ir");
    let obj_dir = cache_dir.join("obj");
    let sysroot_dir = zentarget_root.join("sysroots").join(target.name());
    fs::create_dir_all(&ir_dir)
        .map_err(|e| format!("Error creando {}: {}", ir_dir.display(), e))?;
    fs::create_dir_all(&obj_dir)
        .map_err(|e| format!("Error creando {}: {}", obj_dir.display(), e))?;
    fs::create_dir_all(&sysroot_dir)
        .map_err(|e| format!("Error creando {}: {}", sysroot_dir.display(), e))?;

    write_embedded_sysroot(&sysroot_dir, target)?;

    let cache_file = cache_dir.join("cache.manifest");
    let mut cache_map = load_cache_manifest(&cache_file);

    let mut all_sigs: HashMap<String, FnSig> = crate::core::builtin_fn_sigs();
    let mut all_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
    for info in checked_map.values() {
        for (k, v) in &info.fn_sigs {
            all_sigs.insert(k.clone(), v.clone());
        }
        for (k, fields) in &info.struct_defs {
            all_structs.insert(k.clone(), fields.clone());
        }
    }
    for prog in programs {
        for s in &prog.structs {
            let fields: Vec<(String, ZenType)> = s
                .fields
                .iter()
                .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
                .collect();
            let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
            all_sigs.insert(
                s.name.clone(),
                FnSig {
                    params,
                    ret: ZenType::Struct(s.name.clone()),
                },
            );
            all_structs.insert(s.name.clone(), fields);
        }
    }

    let mut all_extern_abis: HashMap<String, ExternCAbi> = HashMap::new();
    let mut extern_libs: Vec<String> = Vec::new();
    for prog in programs {
        for ef in &prog.extern_fns {
            let params: Vec<ZenType> = ef
                .params
                .iter()
                .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                .collect();
            all_sigs.insert(
                ef.name.clone(),
                FnSig {
                    params,
                    ret: ef.return_type.clone(),
                },
            );
            all_extern_abis.insert(
                ef.name.clone(),
                ExternCAbi {
                    params: ef.c_params.clone(),
                    ret: ef.c_ret.clone(),
                    ret_unsigned: ef.c_ret_unsigned,
                },
            );
            if let Some(ref lib) = ef.lib {
                let clean = lib.trim();
                if !clean.is_empty() && !extern_libs.iter().any(|l| l == clean) {
                    extern_libs.push(clean.to_string());
                }
            }
        }
    }
    if !all_extern_abis.is_empty() && !extern_libs.iter().any(|l| l == "c" || l == "-lc") {
        extern_libs.insert(0, "c".to_string());
    }

    let (fn_ret_list_elems, fn_param_list_elems) =
        infer_project_list_types(programs, &all_sigs, &all_structs);

    let entry_canonical = fs::canonicalize(entry_path).unwrap_or_else(|_| entry_path.to_path_buf());

    struct WorkItem {
        idx: usize,
        module_name: String,
        source_path: String,
        ir_path: PathBuf,
        obj_path: PathBuf,
        ir_code: String,
        hash: String,
        is_cached: bool,
    }

    let mut work_items = Vec::new();

    // Runtime module 0: pure no_std for every target!
    let (rt_source_label, rt_ir) = match target {
        TargetPlatform::LinuxX64 => (
            "runtime/no_std_linux_x64".to_string(),
            emit_linux_x64_nostd_rt_ir(),
        ),
        TargetPlatform::WindowsX64 => (
            "runtime/no_std_windows_x64".to_string(),
            emit_windows_x64_nostd_rt_ir(),
        ),
        _ => (
            format!("runtime/no_std_portable_{}", target.name()),
            emit_portable_nostd_rt_ir(
                target.triple(),
                target.android_abi().is_some(),
                target == TargetPlatform::AndroidArm32,
            ),
        ),
    };
    let rt_name = "0_zen_nostd_rt".to_string();
    let rt_ir_path = ir_dir.join(format!("{}.ll", rt_name));
    let rt_obj_path = obj_dir.join(format!("{}.o", rt_name));
    let rt_hash = fnv1a_hex(&format!("nostd-v4|{}|{}|{}", profile_tag, target.triple(), rt_ir));
    let rt_cached = !force_rebuild
        && rt_obj_path.exists()
        && rt_ir_path.exists()
        && cache_map
            .get(&rt_name)
            .map(|h| h == &rt_hash)
            .unwrap_or(false);

    work_items.push(WorkItem {
        idx: 0,
        module_name: rt_name,
        source_path: rt_source_label,
        ir_path: rt_ir_path,
        obj_path: rt_obj_path,
        ir_code: rt_ir,
        hash: rt_hash,
        is_cached: rt_cached,
    });

    let mut user_irs: Vec<(String, String, String, bool)> = Vec::with_capacity(programs.len());
    for (idx, prog) in programs.iter().enumerate() {
        let p = Path::new(&prog.path);
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module")
            .replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_");

        let prog_canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let is_entry = prog_canon == entry_canonical || idx == programs.len() - 1;
        let info = checked_map.get(&prog.path);

        let ir_code = emit_module_ir_with_externs(
            prog,
            info,
            &all_sigs,
            &all_structs,
            &fn_ret_list_elems,
            &fn_param_list_elems,
            target,
            is_entry,
            &all_extern_abis,
        );
        user_irs.push((stem, prog.path.clone(), ir_code, is_entry));
    }

    let uses_llvm_bridge = target.is_host_linux_x64()
        && user_irs
            .iter()
            .any(|(_, _, code, _)| {
                code.contains("call i64 @zen_rt_llvm_") || code.contains("call ptr @zen_rt_llvm_")
            });
    if uses_llvm_bridge && !extern_libs.iter().any(|l| l == "c" || l == "-lc") {
        extern_libs.insert(0, "c".to_string());
    }

    if target.is_host_linux_x64()
        && extern_libs
            .iter()
            .any(|l| l == "c" || l == "-lc")
    {
        let ffi_name = "0b_zen_ffi_entry".to_string();
        let ffi_ir_path = ir_dir.join(format!("{}.ll", ffi_name));
        let ffi_obj_path = obj_dir.join(format!("{}.o", ffi_name));
        let ffi_ir = emit_linux_x64_ffi_entry_ir().to_string();
        let ffi_hash = fnv1a_hex(&format!("ffi-entry-v1|{}|{}|{}", profile_tag, target.triple(), ffi_ir));
        let ffi_cached = !force_rebuild
            && ffi_obj_path.exists()
            && ffi_ir_path.exists()
            && cache_map
                .get(&ffi_name)
                .map(|h| h == &ffi_hash)
                .unwrap_or(false);
        work_items.push(WorkItem {
            idx: work_items.len(),
            module_name: ffi_name,
            source_path: "runtime/ffi_linux_x64".to_string(),
            ir_path: ffi_ir_path,
            obj_path: ffi_obj_path,
            ir_code: ffi_ir,
            hash: ffi_hash,
            is_cached: ffi_cached,
        });
    }

    if uses_llvm_bridge {
        let llvm_so_name = "0c_zen_llvm_so".to_string();
        let llvm_so_ir_path = ir_dir.join(format!("{}.ll", llvm_so_name));
        let llvm_so_obj_path = obj_dir.join(format!("{}.o", llvm_so_name));
        let llvm_so_ir = llvm_so::emit_llvm_so_bridge_linux_x64_ir().to_string();
        let llvm_so_hash = fnv1a_hex(&format!(
            "llvm-so-v1|{}|{}|{}",
            profile_tag,
            target.triple(),
            llvm_so_ir
        ));
        let llvm_so_cached = !force_rebuild
            && llvm_so_obj_path.exists()
            && llvm_so_ir_path.exists()
            && cache_map
                .get(&llvm_so_name)
                .map(|h| h == &llvm_so_hash)
                .unwrap_or(false);
        work_items.push(WorkItem {
            idx: work_items.len(),
            module_name: llvm_so_name,
            source_path: "runtime/llvm_so_linux_x64".to_string(),
            ir_path: llvm_so_ir_path,
            obj_path: llvm_so_obj_path,
            ir_code: llvm_so_ir,
            hash: llvm_so_hash,
            is_cached: llvm_so_cached,
        });
    }

    let offset = work_items.len();
    for (idx, (stem, source_path, ir_code, is_entry)) in user_irs.into_iter().enumerate() {
        let mod_name = format!("{}_{}", idx + offset, stem);
        let ir_path = ir_dir.join(format!("{}.ll", mod_name));
        let obj_path = obj_dir.join(format!("{}.o", mod_name));
        let hash = fnv1a_hex(&format!(
            "nostd-v4|{}|{}|{}|{}",
            profile_tag,
            target.triple(),
            ir_code,
            is_entry
        ));

        let cached = !force_rebuild
            && obj_path.exists()
            && ir_path.exists()
            && cache_map
                .get(&mod_name)
                .map(|h| h == &hash)
                .unwrap_or(false);

        work_items.push(WorkItem {
            idx: idx + offset,
            module_name: mod_name,
            source_path,
            ir_path,
            obj_path,
            ir_code,
            hash,
            is_cached: cached,
        });
    }

    // Parallel compilation across `jobs_used` worker threads with live progress (H1, H2, ...)
    let pkg_ver = package_version.unwrap_or("");
    let worker_count = jobs_used.min(work_items.len().max(1));
    let progress = BuildProgress::new(pkg_label, pkg_ver, work_items.len(), worker_count);

    let results_mutex: Mutex<Vec<Result<(usize, ModuleBuildStatus, String), String>>> =
        Mutex::new(Vec::new());
    let queue_mutex: Mutex<Vec<&WorkItem>> = Mutex::new(work_items.iter().collect());

    std::thread::scope(|s| {
        for slot in 0..worker_count {
            let progress_ref = progress.clone();
            let results_ref = &results_mutex;
            let queue_ref = &queue_mutex;
            s.spawn(move || loop {
                let item = {
                    let mut q = queue_ref.lock().unwrap();
                    q.pop()
                };
                let Some(item) = item else { break };

                progress_ref.set_worker(slot, &item.source_path);
                let t0 = Instant::now();
                let res = if item.is_cached {
                    Ok((
                        item.idx,
                        ModuleBuildStatus {
                            module_name: item.module_name.clone(),
                            source_path: item.source_path.clone(),
                            ir_path: item.ir_path.display().to_string(),
                            obj_path: item.obj_path.display().to_string(),
                            cached: true,
                            elapsed_ms: t0.elapsed().as_millis(),
                        },
                        item.hash.clone(),
                    ))
                } else {
                    compile_ir_to_obj_with_opt(
                        item.ir_path.as_path(),
                        item.obj_path.as_path(),
                        &item.ir_code,
                        target,
                        release,
                    )
                    .map(|_| {
                        (
                            item.idx,
                            ModuleBuildStatus {
                                module_name: item.module_name.clone(),
                                source_path: item.source_path.clone(),
                                ir_path: item.ir_path.display().to_string(),
                                obj_path: item.obj_path.display().to_string(),
                                cached: false,
                                elapsed_ms: t0.elapsed().as_millis(),
                            },
                            item.hash.clone(),
                        )
                    })
                };
                let is_cached = res.as_ref().map(|(_, st, _)| st.cached).unwrap_or(false);
                progress_ref.finish_worker(slot, is_cached);
                results_ref.lock().unwrap().push(res);
            });
        }
    });

    let mut statuses_with_idx = Vec::new();
    for res in results_mutex.into_inner().unwrap() {
        let (idx, status, hash) = match res {
            Ok(v) => v,
            Err(e) => {
                progress.abort();
                return Err(e);
            }
        };
        cache_map.insert(status.module_name.clone(), hash);
        statuses_with_idx.push((idx, status));
    }
    statuses_with_idx.sort_by_key(|(idx, _)| *idx);
    let module_statuses: Vec<ModuleBuildStatus> =
        statuses_with_idx.into_iter().map(|(_, s)| s).collect();

    if let Err(e) = save_cache_manifest(&cache_file, &cache_map) {
        progress.abort();
        return Err(e);
    }

    progress.set_status("Enlazando ejecutable...");
    let obj_paths: Vec<PathBuf> = work_items.iter().map(|w| w.obj_path.clone()).collect();
    let output_name = pkg_label;
    let (output_artifact, artifact_kind, is_executable) = match link_target(
        &target_dir,
        &sysroot_dir,
        &obj_paths,
        target,
        &extern_libs,
        output_name,
    ) {
        Ok(v) => v,
        Err(e) => {
            progress.abort();
            return Err(e);
        }
    };
    progress.finish(&output_artifact);

    Ok(TargetBuildResult {
        target,
        output_artifact,
        artifact_kind,
        is_executable,
        modules: module_statuses,
        jobs_used,
        total_ms: start.elapsed().as_millis(),
        llvm_version,
    })
}

pub(super) fn compile_ir_to_obj(
    ir_path: &Path,
    obj_path: &Path,
    ir_code: &str,
    target: TargetPlatform,
) -> Result<(), String> {
    compile_ir_to_obj_with_opt(ir_path, obj_path, ir_code, target, false)
}

pub(super) fn compile_ir_to_obj_with_opt(
    ir_path: &Path,
    obj_path: &Path,
    ir_code: &str,
    target: TargetPlatform,
    release: bool,
) -> Result<(), String> {
    fs::write(ir_path, ir_code)
        .map_err(|e| format!("Error escribiendo IR {}: {}", ir_path.display(), e))?;

    // 1. Camino preferido: libLLVM.so en proceso (no requiere llc-23 externo)
    if let Some(res) = llvm_so::try_compile_ir_to_obj(
        ir_code,
        obj_path,
        target.triple(),
        target.needs_pic(),
        release,
    ) {
        return res;
    }

    // 2. Fallback: binario externo llc-23 / llc
    let llc = find_tool(&["llc-23", "llc"]);
    if let Some(llc_bin) = llc {
        let opt_flag = if release { "-O3" } else { "-O2" };
        let mut cmd = Command::new(&llc_bin);
        apply_llvm_lib_env(&mut cmd, &llc_bin);
        cmd.arg(format!("-mtriple={}", target.triple()))
            .arg("-filetype=obj")
            .arg(opt_flag);
        if target.needs_pic() {
            cmd.arg("-relocation-model=pic");
        }
        cmd.arg(ir_path).arg("-o").arg(obj_path);
        let out = cmd
            .output()
            .map_err(|e| format!("Fallo ejecutando {}: {}", llc_bin, e))?;
        if !out.status.success() {
            return Err(format!(
                "LLVM 23 ({}) error compilando {}:\n{}",
                llc_bin,
                ir_path.display(),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        return Ok(());
    }

    Err(
        "No se encontró libLLVM.so ni llc-23 en el sistema (coloca libLLVM.so junto al ejecutable o en ~/.zen/llvm/lib/)"
            .to_string(),
    )
}

fn load_cache_manifest(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(raw) = fs::read_to_string(path) {
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    map
}

fn save_cache_manifest(path: &Path, map: &HashMap<String, String>) -> Result<(), String> {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let mut buf = String::new();
    for k in keys {
        if let Some(v) = map.get(k) {
            buf.push_str(&format!("{}={}\n", k, v));
        }
    }
    fs::write(path, buf).map_err(|e| format!("Error guardando caché {}: {}", path.display(), e))
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}
