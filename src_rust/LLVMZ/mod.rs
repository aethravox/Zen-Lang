// LLVMZ — Backend nativo no_std de Zen Lang sobre LLVM 23
// - Runtime puro no_std en Linux x86_64 usando syscalls directos al kernel + ld.lld-23 (cero libc, cero clang)
// - Runtime puro no_std en Windows x86_64 usando Kernel32 directo + lld-link-23 + llvm-dlltool-23 -> app_zen.exe
// - Runtime portable no_std para Android (.so), macOS (.dylib), Linux ARM64 (.so) y WebAssembly (.wasm)
// - Framebuffer unificado VGZ no_std compartido en código máquina
// - Compilación incremental en zentarget/ (caché por archivo y target)
// - Emisión de IR LLVM 23 por módulo separado (sin unir archivos en un monolito)
// - Compilación paralela multi-núcleo (-j <N>, por defecto todos los núcleos)

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

use crate::core::{BinOp, CheckedInfo, Expr, FnSig, FunctionDecl, Program, Stmt, UnaryOp, ZenType};
use crate::vgz::FONT_5X7_GLYPHS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetPlatform {
    LinuxX64,
    LinuxArm64,
    AndroidArm64,
    AndroidArm32,
    AndroidX64,
    WindowsX64,
    MacosArm64,
    MacosX64,
    Wasm32,
}

impl TargetPlatform {
    pub fn name(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 => "linux-x86_64",
            TargetPlatform::LinuxArm64 => "linux-arm64",
            TargetPlatform::AndroidArm64 => "android-arm64",
            TargetPlatform::AndroidArm32 => "android-arm32",
            TargetPlatform::AndroidX64 => "android-x86_64",
            TargetPlatform::WindowsX64 => "windows-x86_64",
            TargetPlatform::MacosArm64 => "macos-arm64",
            TargetPlatform::MacosX64 => "macos-x86_64",
            TargetPlatform::Wasm32 => "wasm32",
        }
    }

    pub fn triple(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 => "x86_64-unknown-linux-gnu",
            TargetPlatform::LinuxArm64 => "aarch64-unknown-linux-gnu",
            TargetPlatform::AndroidArm64 => "aarch64-linux-android",
            TargetPlatform::AndroidArm32 => "armv7a-linux-androideabi",
            TargetPlatform::AndroidX64 => "x86_64-linux-android",
            TargetPlatform::WindowsX64 => "x86_64-pc-windows-msvc",
            TargetPlatform::MacosArm64 => "aarch64-apple-darwin",
            TargetPlatform::MacosX64 => "x86_64-apple-darwin",
            TargetPlatform::Wasm32 => "wasm32-unknown-unknown",
        }
    }

    pub fn is_wasm(&self) -> bool {
        matches!(self, TargetPlatform::Wasm32)
    }

    pub fn android_abi(&self) -> Option<&'static str> {
        match self {
            TargetPlatform::AndroidArm64 => Some("arm64-v8a"),
            TargetPlatform::AndroidArm32 => Some("armeabi-v7a"),
            TargetPlatform::AndroidX64 => Some("x86_64"),
            _ => None,
        }
    }

    pub fn is_host_linux_x64(&self) -> bool {
        matches!(self, TargetPlatform::LinuxX64)
            && cfg!(all(target_os = "linux", target_arch = "x86_64"))
    }

    pub fn is_host_native(&self) -> bool {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::LinuxX64)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::LinuxArm64)
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::WindowsX64)
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::MacosArm64)
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::MacosX64)
        } else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::AndroidArm64)
        } else {
            false
        }
    }

    pub fn host_default() -> Self {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            TargetPlatform::WindowsX64
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            TargetPlatform::MacosArm64
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            TargetPlatform::MacosX64
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            TargetPlatform::LinuxArm64
        } else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
            TargetPlatform::AndroidArm64
        } else {
            TargetPlatform::LinuxX64
        }
    }

    pub fn group_name(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 | TargetPlatform::LinuxArm64 => "linux",
            TargetPlatform::AndroidArm64
            | TargetPlatform::AndroidArm32
            | TargetPlatform::AndroidX64 => "android",
            TargetPlatform::WindowsX64 => "windows",
            TargetPlatform::MacosArm64 | TargetPlatform::MacosX64 => "macos",
            TargetPlatform::Wasm32 => "wasm",
        }
    }

    pub fn needs_pic(&self) -> bool {
        matches!(
            self,
            TargetPlatform::LinuxArm64
                | TargetPlatform::AndroidArm64
                | TargetPlatform::AndroidArm32
                | TargetPlatform::AndroidX64
                | TargetPlatform::MacosArm64
                | TargetPlatform::MacosX64
        )
    }

    pub fn parse_list(items: &[String]) -> Vec<Self> {
        let mut out = Vec::new();
        for raw in items {
            let norm = raw.trim().to_lowercase().replace([' ', '-', '_'], "");
            match norm.as_str() {
                "linux" | "linuxx8664" | "linuxx64" | "linux64" => {
                    out.push(TargetPlatform::LinuxX64)
                }
                "linuxarm64" => out.push(TargetPlatform::LinuxArm64),
                "android" => {
                    out.push(TargetPlatform::AndroidArm64);
                    out.push(TargetPlatform::AndroidArm32);
                    out.push(TargetPlatform::AndroidX64);
                }
                "android64" | "androidarm64" | "arm64android" => {
                    out.push(TargetPlatform::AndroidArm64)
                }
                "android32" | "androidarm32" | "armv7" => out.push(TargetPlatform::AndroidArm32),
                "android8664" | "androidx8664" | "androidx64" => {
                    out.push(TargetPlatform::AndroidX64)
                }
                "windows" | "win" | "windowsx64" | "windowsx8664" | "windows64" | "win64" => {
                    out.push(TargetPlatform::WindowsX64)
                }
                "macos" | "mac" | "darwin" => {
                    out.push(TargetPlatform::MacosArm64);
                    out.push(TargetPlatform::MacosX64);
                }
                "macosarm64" | "applearm64" => out.push(TargetPlatform::MacosArm64),
                "macosx64" | "macosx8664" | "macos64" => out.push(TargetPlatform::MacosX64),
                "wasm" | "wasm32" | "webassembly" => out.push(TargetPlatform::Wasm32),
                "all" | "todas" | "todos" => {
                    return vec![
                        TargetPlatform::LinuxX64,
                        TargetPlatform::AndroidArm64,
                        TargetPlatform::AndroidArm32,
                        TargetPlatform::AndroidX64,
                        TargetPlatform::WindowsX64,
                        TargetPlatform::MacosArm64,
                        TargetPlatform::MacosX64,
                        TargetPlatform::Wasm32,
                    ];
                }
                _ => {}
            }
        }
        if out.is_empty() {
            out.push(TargetPlatform::host_default());
        }
        let mut dedup = Vec::new();
        for t in out {
            if !dedup.contains(&t) {
                dedup.push(t);
            }
        }
        dedup
    }
}

#[derive(Debug, Clone)]
pub struct ModuleBuildStatus {
    pub module_name: String,
    pub source_path: String,
    pub ir_path: String,
    pub obj_path: String,
    pub cached: bool,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct TargetBuildResult {
    pub target: TargetPlatform,
    pub output_artifact: String,
    pub artifact_kind: String,
    pub is_executable: bool,
    pub modules: Vec<ModuleBuildStatus>,
    pub jobs_used: usize,
    pub total_ms: u128,
    pub llvm_version: String,
}

pub fn assemble_link_linux_x64(ir_path: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    let llc = find_tool(&["llc-23", "llc"])
        .ok_or_else(|| "No se encontró llc-23 para el backend LLVM escrito en Zen".to_string())?;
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

    let ir_obj = obj_dir.join("zen_backend_generated.o");
    let llc_out = Command::new(&llc)
        .arg("-mtriple=x86_64-pc-linux-gnu")
        .arg("-filetype=obj")
        .arg("-O2")
        .arg(ir_path)
        .arg("-o")
        .arg(&ir_obj)
        .output()
        .map_err(|e| format!("Fallo ejecutando {}: {}", llc, e))?;
    if !llc_out.status.success() {
        return Err(format!(
            "LLVM error compilando {}:\n{}",
            ir_path.display(),
            String::from_utf8_lossy(&llc_out.stderr)
        ));
    }

    let runtime_ll = ir_dir.join("0_zen_nostd_rt.ll");
    let runtime_obj = obj_dir.join("0_zen_nostd_rt.o");
    fs::write(&runtime_ll, emit_linux_x64_nostd_rt_ir())
        .map_err(|e| format!("Error escribiendo runtime LLVM: {}", e))?;
    let rt_out = Command::new(&llc)
        .arg("-mtriple=x86_64-pc-linux-gnu")
        .arg("-filetype=obj")
        .arg("-O2")
        .arg(&runtime_ll)
        .arg("-o")
        .arg(&runtime_obj)
        .output()
        .map_err(|e| format!("Fallo compilando el runtime con {}: {}", llc, e))?;
    if !rt_out.status.success() {
        return Err(format!(
            "LLVM error compilando el runtime:\n{}",
            String::from_utf8_lossy(&rt_out.stderr)
        ));
    }

    let output = output_dir.join("app_zen_backend");
    let link_out = Command::new(&linker)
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

pub fn detect_jobs(requested: Option<usize>) -> usize {
    match requested {
        Some(n) => n.max(1),
        None => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4),
    }
}

pub fn detect_llvm_version() -> String {
    if let Some(llc) = find_tool(&["llc-23", "llc"]) {
        if let Ok(out) = Command::new(&llc).arg("--version").output() {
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
    let start = Instant::now();
    let jobs_used = detect_jobs(jobs);
    let llvm_version = detect_llvm_version();

    let target_dir = zentarget_root.join(target.name());
    let ir_dir = target_dir.join("ir");
    let obj_dir = target_dir.join("obj");
    let sysroot_dir = zentarget_root.join("sysroots").join(target.name());
    fs::create_dir_all(&ir_dir)
        .map_err(|e| format!("Error creando {}: {}", ir_dir.display(), e))?;
    fs::create_dir_all(&obj_dir)
        .map_err(|e| format!("Error creando {}: {}", obj_dir.display(), e))?;
    fs::create_dir_all(&sysroot_dir)
        .map_err(|e| format!("Error creando {}: {}", sysroot_dir.display(), e))?;

    write_embedded_sysroot(&sysroot_dir, target)?;

    let cache_file = target_dir.join("cache.manifest");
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
    let rt_hash = fnv1a_hex(&format!("nostd-v4|{}|{}", target.triple(), rt_ir));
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

    let offset = work_items.len();
    for (idx, prog) in programs.iter().enumerate() {
        let p = Path::new(&prog.path);
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module")
            .replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_");
        let mod_name = format!("{}_{}", idx + offset, stem);
        let ir_path = ir_dir.join(format!("{}.ll", mod_name));
        let obj_path = obj_dir.join(format!("{}.o", mod_name));

        let prog_canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let is_entry = prog_canon == entry_canonical || idx == programs.len() - 1;
        let info = checked_map.get(&prog.path);

        let ir_code = emit_module_ir(
            prog,
            info,
            &all_sigs,
            &all_structs,
            &fn_ret_list_elems,
            &fn_param_list_elems,
            target,
            is_entry,
        );
        let hash = fnv1a_hex(&format!(
            "nostd-v4|{}|{}|{}",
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
            source_path: prog.path.clone(),
            ir_path,
            obj_path,
            ir_code,
            hash,
            is_cached: cached,
        });
    }

    // Parallel compilation across `jobs_used` worker threads
    let results_mutex: Mutex<Vec<Result<(usize, ModuleBuildStatus, String), String>>> =
        Mutex::new(Vec::new());
    let queue_mutex: Mutex<Vec<&WorkItem>> = Mutex::new(work_items.iter().collect());

    std::thread::scope(|s| {
        let worker_count = jobs_used.min(work_items.len().max(1));
        for _ in 0..worker_count {
            s.spawn(|| loop {
                let item = {
                    let mut q = queue_mutex.lock().unwrap();
                    q.pop()
                };
                let Some(item) = item else { break };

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
                    compile_ir_to_obj(
                        item.ir_path.as_path(),
                        item.obj_path.as_path(),
                        &item.ir_code,
                        target,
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
                results_mutex.lock().unwrap().push(res);
            });
        }
    });

    let mut statuses_with_idx = Vec::new();
    for res in results_mutex.into_inner().unwrap() {
        let (idx, status, hash) = res?;
        cache_map.insert(status.module_name.clone(), hash);
        statuses_with_idx.push((idx, status));
    }
    statuses_with_idx.sort_by_key(|(idx, _)| *idx);
    let module_statuses: Vec<ModuleBuildStatus> =
        statuses_with_idx.into_iter().map(|(_, s)| s).collect();

    save_cache_manifest(&cache_file, &cache_map)?;

    let obj_paths: Vec<PathBuf> = work_items.iter().map(|w| w.obj_path.clone()).collect();
    let (output_artifact, artifact_kind, is_executable) =
        link_target(&target_dir, &sysroot_dir, &obj_paths, target)?;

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

fn compile_ir_to_obj(
    ir_path: &Path,
    obj_path: &Path,
    ir_code: &str,
    target: TargetPlatform,
) -> Result<(), String> {
    fs::write(ir_path, ir_code)
        .map_err(|e| format!("Error escribiendo IR {}: {}", ir_path.display(), e))?;

    let llc = find_tool(&["llc-23", "llc"]);
    if let Some(llc_bin) = llc {
        let mut cmd = Command::new(&llc_bin);
        cmd.arg(format!("-mtriple={}", target.triple()))
            .arg("-filetype=obj")
            .arg("-O2");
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

    Err("No se encontró llc-23 en el sistema".to_string())
}

fn link_target(
    target_dir: &Path,
    sysroot_dir: &Path,
    obj_paths: &[PathBuf],
    target: TargetPlatform,
) -> Result<(String, String, bool), String> {
    // 1. Linux x86_64: Pure no_std static ELF linked directly (ZERO libc, ZERO clang)
    if target.is_host_linux_x64() {
        let out_bin = target_dir.join("app_zen");
        if let Some(linker) = find_tool(&["ld.lld-23", "ld.lld", "ld"]) {
            let mut cmd = Command::new(&linker);
            cmd.arg("--gc-sections");
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg("-o").arg(&out_bin);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando no_std con {}: {}", linker, e))?;
            if !out.status.success() {
                return Err(format!(
                    "Error del linker {}:\n{}",
                    linker,
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_bin.display().to_string(),
                "Ejecutable estático no_std Linux ELF x86_64 (sin libc)".to_string(),
                true,
            ));
        }
    }

    // 2. Windows x86_64: Pure no_std PE32+ .exe via llvm-dlltool-23 + lld-link-23
    if target == TargetPlatform::WindowsX64 {
        let out_exe = target_dir.join("app_zen.exe");
        let def_path = sysroot_dir.join("kernel32.def");
        let lib_path = sysroot_dir.join("kernel32.lib");
        if let (Some(dlltool), Some(lld_link)) = (
            find_tool(&["llvm-dlltool-23", "llvm-dlltool"]),
            find_tool(&["lld-link-23", "lld-link"]),
        ) {
            if !lib_path.exists() {
                let dt_out = Command::new(&dlltool)
                    .arg("-m")
                    .arg("i386:x86-64")
                    .arg("-d")
                    .arg(&def_path)
                    .arg("-l")
                    .arg(&lib_path)
                    .output()
                    .map_err(|e| format!("Error ejecutando {}: {}", dlltool, e))?;
                if !dt_out.status.success() {
                    return Err(format!(
                        "llvm-dlltool error:\n{}",
                        String::from_utf8_lossy(&dt_out.stderr)
                    ));
                }
            }

            let mut cmd = Command::new(&lld_link);
            cmd.arg("/subsystem:console").arg("/entry:mainCRTStartup");
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg(&lib_path)
                .arg(format!("/out:{}", out_exe.display()));
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando Windows PE32+ con {}: {}", lld_link, e))?;
            if !out.status.success() {
                return Err(format!(
                    "lld-link error:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_exe.display().to_string(),
                "Ejecutable nativo Windows PE32+ x86_64 (.exe, no_std)".to_string(),
                true,
            ));
        }
    }

    // 3. Android (ARM64 / ARM32 / x86_64) & Linux ARM64: Shared native .so via ld.lld-23
    if matches!(
        target,
        TargetPlatform::AndroidArm64
            | TargetPlatform::AndroidArm32
            | TargetPlatform::AndroidX64
            | TargetPlatform::LinuxArm64
    ) {
        let so_name = match target {
            TargetPlatform::AndroidArm64 => "libzen_android_arm64.so",
            TargetPlatform::AndroidArm32 => "libzen_android_arm32.so",
            TargetPlatform::AndroidX64 => "libzen_android_x86_64.so",
            TargetPlatform::LinuxArm64 => "libzen_linux_arm64.so",
            _ => unreachable!(),
        };
        let out_so = target_dir.join(so_name);
        if let Some(lld) = find_tool(&["ld.lld-23", "ld.lld"]) {
            let mut android_stub_so: Option<PathBuf> = None;
            if target.android_abi().is_some() {
                let stub_ll = sysroot_dir.join("libandroid_stub.ll");
                let stub_obj = sysroot_dir.join("libandroid_stub.o");
                let stub_so = sysroot_dir.join("libandroid.so");
                let stub_ir = format!(
                    "target triple = \"{}\"\n\
                     define i32 @ANativeWindow_setBuffersGeometry(ptr %w, i32 %width, i32 %height, i32 %fmt) {{ ret i32 0 }}\n\
                     define i32 @ANativeWindow_lock(ptr %w, ptr %outBuf, ptr %bounds) {{ ret i32 0 }}\n\
                     define i32 @ANativeWindow_unlockAndPost(ptr %w) {{ ret i32 0 }}\n",
                    target.triple()
                );
                compile_ir_to_obj(&stub_ll, &stub_obj, &stub_ir, target)?;
                let mut stub_cmd = Command::new(&lld);
                stub_cmd
                    .arg("-shared")
                    .arg("-z")
                    .arg("max-page-size=16384")
                    .arg("-soname")
                    .arg("libandroid.so")
                    .arg(&stub_obj)
                    .arg("-o")
                    .arg(&stub_so);
                let stub_out = stub_cmd
                    .output()
                    .map_err(|e| format!("Error creando stub libandroid.so: {}", e))?;
                if !stub_out.status.success() {
                    return Err(format!(
                        "ld.lld stub libandroid.so error:\n{}",
                        String::from_utf8_lossy(&stub_out.stderr)
                    ));
                }
                android_stub_so = Some(stub_so);
            }

            let mut cmd = Command::new(&lld);
            cmd.arg("-shared").arg("--gc-sections");
            if target.android_abi().is_some() {
                cmd.arg("-z")
                    .arg("max-page-size=16384")
                    .arg("-soname")
                    .arg("libzen_app.so");
            }
            for obj in obj_paths {
                cmd.arg(obj);
            }
            if let Some(ref stub) = android_stub_so {
                cmd.arg(stub);
            }
            cmd.arg("-o").arg(&out_so);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando .so con {}: {}", lld, e))?;
            if !out.status.success() {
                return Err(format!(
                    "ld.lld (-shared) error:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_so.display().to_string(),
                format!("Biblioteca nativa compartida no_std ({})", target.triple()),
                false,
            ));
        }
    }

    // 4. macOS (ARM64 / x86_64): Native Mach-O .dylib via ld64.lld-23
    if matches!(
        target,
        TargetPlatform::MacosArm64 | TargetPlatform::MacosX64
    ) {
        let (arch, dylib_name) = match target {
            TargetPlatform::MacosArm64 => ("arm64", "libzen_macos_arm64.dylib"),
            TargetPlatform::MacosX64 => ("x86_64", "libzen_macos_x86_64.dylib"),
            _ => unreachable!(),
        };
        let out_dylib = target_dir.join(dylib_name);
        if let Some(ld64) = find_tool(&["ld64.lld-23", "ld64.lld"]) {
            let mut cmd = Command::new(&ld64);
            cmd.arg("-arch")
                .arg(arch)
                .arg("-platform_version")
                .arg("macos")
                .arg("13.0")
                .arg("13.0")
                .arg("-dylib");
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg("-o").arg(&out_dylib);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando Mach-O con {}: {}", ld64, e))?;
            if !out.status.success() {
                return Err(format!(
                    "ld64.lld error:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_dylib.display().to_string(),
                format!("Biblioteca dinámica macOS Mach-O no_std ({})", arch),
                false,
            ));
        }
    }

    // 5. WebAssembly: Pure no_std .wasm via wasm-ld-23
    if target == TargetPlatform::Wasm32 {
        let out_wasm = target_dir.join("app_zen.wasm");
        if let Some(wasm_ld) = find_tool(&["wasm-ld-23", "wasm-ld"]) {
            let mut cmd = Command::new(&wasm_ld);
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg("--no-entry")
                .arg("--export-all")
                .arg("--allow-undefined")
                .arg("-o")
                .arg(&out_wasm);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando WASM con {}: {}", wasm_ld, e))?;
            if !out.status.success() {
                return Err(format!(
                    "wasm-ld error:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_wasm.display().to_string(),
                "Módulo WebAssembly no_std (.wasm)".to_string(),
                false,
            ));
        }
    }

    // Fallback static archive
    let archive_name = format!("libzen_{}.a", target.name().replace('-', "_"));
    let out_archive = target_dir.join(archive_name);
    if out_archive.exists() {
        let _ = fs::remove_file(&out_archive);
    }
    if let Some(ar) = find_tool(&["llvm-ar-23", "llvm-ar", "ar"]) {
        let mut cmd = Command::new(&ar);
        cmd.arg("rcs").arg(&out_archive);
        for obj in obj_paths {
            cmd.arg(obj);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Error empaquetando {}: {}", ar, e))?;
        if !out.status.success() {
            return Err(format!(
                "llvm-ar error:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        return Ok((
            out_archive.display().to_string(),
            format!(
                "Objetos nativos no_std LLVM 23 ({}) + archivo estático",
                target.triple()
            ),
            false,
        ));
    }

    Ok((
        obj_paths
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        format!("Objetos nativos no_std LLVM 23 ({})", target.triple()),
        false,
    ))
}

fn find_tool(candidates: &[&str]) -> Option<String> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();

    // 1. LLVM empaquetado junto al ejecutable `zen`
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            search_dirs.push(exe_dir.join("llvm").join("bin"));
            search_dirs.push(exe_dir.to_path_buf());
            if let Some(parent) = exe_dir.parent() {
                search_dirs.push(parent.join("llvm").join("bin"));
                search_dirs.push(parent.join("share").join("zen").join("llvm").join("bin"));
            }
        }
    }

    // 2. Runtime LLVM global en ~/.zen/llvm/bin/
    if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
        search_dirs.push(llvm_dir.join("bin"));
    }

    // 3. Módulos de plataforma instalados en ~/.zen/targets/<grupo>/
    if let Ok(targets_dir) = crate::hz::registry::global_targets_dir() {
        if let Ok(entries) = fs::read_dir(&targets_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    search_dirs.push(p.join("bin"));
                    search_dirs.push(p.join("llvm").join("bin"));
                    search_dirs.push(p.join("bundle").join("bin"));
                }
            }
        }
    }

    // 4. PATH del sistema (portable en Linux, macOS, Termux y Windows)
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            search_dirs.push(dir);
        }
    }

    for cand in candidates {
        for dir in &search_dirs {
            let direct = dir.join(cand);
            if direct.is_file() {
                return Some(direct.to_string_lossy().into_owned());
            }
            if cfg!(windows) && !cand.ends_with(".exe") {
                let with_exe = dir.join(format!("{}.exe", cand));
                if with_exe.is_file() {
                    return Some(with_exe.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

fn write_embedded_sysroot(sysroot_dir: &Path, target: TargetPlatform) -> Result<(), String> {
    let manifest = format!(
        "target={}\ntriple={}\nllvm=23\nruntime=no_std\n",
        target.name(),
        target.triple()
    );
    fs::write(sysroot_dir.join("sysroot.zenmeta"), manifest)
        .map_err(|e| format!("Error escribiendo sysroot stub: {}", e))?;

    if target == TargetPlatform::WindowsX64 {
        let k32_def = "LIBRARY KERNEL32.dll\nEXPORTS\nExitProcess\nGetStdHandle\nWriteFile\nReadFile\nVirtualAlloc\nVirtualFree\nCreateFileA\nCloseHandle\nGetFileAttributesA\nGetCommandLineA\nCreateProcessA\nWaitForSingleObject\nGetExitCodeProcess\n";
        fs::write(sysroot_dir.join("kernel32.def"), k32_def)
            .map_err(|e| format!("Error escribiendo kernel32.def: {}", e))?;
    }
    Ok(())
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

// ============================================================================
// Common VGZ + String Helpers in LLVM 23 IR (shared across all no_std runtimes)
// ============================================================================

fn emit_common_vgz_helpers_ir() -> String {
    let mut font_escaped = String::with_capacity(FONT_5X7_GLYPHS.len() * 7 * 4);
    for glyph in &FONT_5X7_GLYPHS {
        for &b in glyph {
            font_escaped.push_str(&format!("\\{:02X}", b));
        }
    }
    let prefix = format!(
        "@vgz_font_5x7 = private unnamed_addr constant [770 x i8] c\"{}\", align 1\n\n",
        font_escaped
    );
    let helpers = r#"define i64 @zen_rt_strlen(ptr %s) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %ret0, label %loop_init
ret0:
  ret i64 0
loop_init:
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %p = getelementptr inbounds i8, ptr %s, i64 %i
  %ch = load i8, ptr %p, align 1
  %done = icmp eq i8 %ch, 0
  br i1 %done, label %finish, label %next
next:
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
finish:
  %len = load i64, ptr %idx, align 8
  ret i64 %len
}

@zen_rt_empty_str = private unnamed_addr constant [1 x i8] c"\00", align 1

define internal i64 @zen_clamp(i64 %v, i64 %lo, i64 %hi) {
  %lt = icmp slt i64 %v, %lo
  %t1 = select i1 %lt, i64 %lo, i64 %v
  %gt = icmp sgt i64 %t1, %hi
  %t2 = select i1 %gt, i64 %hi, i64 %t1
  ret i64 %t2
}

define internal i64 @zen_append_uint(ptr %dst, i64 %start, i64 %val) {
entry:
  %tmp = alloca [24 x i8], align 1
  %cnt = alloca i64, align 8
  %cur = alloca i64, align 8
  store i64 0, ptr %cnt, align 8
  store i64 %val, ptr %cur, align 8
  %is_z = icmp eq i64 %val, 0
  br i1 %is_z, label %zero, label %loop
zero:
  %z_dst = getelementptr inbounds i8, ptr %dst, i64 %start
  store i8 48, ptr %z_dst, align 1
  %res_z = add i64 %start, 1
  ret i64 %res_z
loop:
  %v = load i64, ptr %cur, align 8
  %v0 = icmp eq i64 %v, 0
  br i1 %v0, label %copy_init, label %step
step:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %asc = add i64 %rem, 48
  %ch = trunc i64 %asc to i8
  %c = load i64, ptr %cnt, align 8
  %tp = getelementptr inbounds i8, ptr %tmp, i64 %c
  store i8 %ch, ptr %tp, align 1
  %nc = add i64 %c, 1
  store i64 %nc, ptr %cnt, align 8
  br label %loop
copy_init:
  %total = load i64, ptr %cnt, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %total
  br i1 %ok, label %copy_byte, label %copy_done
copy_byte:
  %rev_idx = sub i64 %total, 1
  %src_idx = sub i64 %rev_idx, %ci
  %sp = getelementptr inbounds i8, ptr %tmp, i64 %src_idx
  %b = load i8, ptr %sp, align 1
  %d_idx = add i64 %start, %ci
  %dp = getelementptr inbounds i8, ptr %dst, i64 %d_idx
  store i8 %b, ptr %dp, align 1
  %nci = add i64 %ci, 1
  store i64 %nci, ptr %i, align 8
  br label %copy_loop
copy_done:
  %end_pos = add i64 %start, %total
  ret i64 %end_pos
}

define i64 @zen_rt_streq(ptr %a, ptr %b) {
entry:
  %same = icmp eq ptr %a, %b
  br i1 %same, label %ret1, label %norm
norm:
  %a_null = icmp eq ptr %a, null
  %b_null = icmp eq ptr %b, null
  %sa = select i1 %a_null, ptr @zen_rt_empty_str, ptr %a
  %sb = select i1 %b_null, ptr @zen_rt_empty_str, ptr %b
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %pa = getelementptr inbounds i8, ptr %sa, i64 %i
  %pb = getelementptr inbounds i8, ptr %sb, i64 %i
  %ca = load i8, ptr %pa, align 1
  %cb = load i8, ptr %pb, align 1
  %eq = icmp eq i8 %ca, %cb
  br i1 %eq, label %check_end, label %ret0
check_end:
  %z = icmp eq i8 %ca, 0
  br i1 %z, label %ret1, label %next
next:
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
ret0:
  ret i64 0
ret1:
  ret i64 1
}

define ptr @zen_rt_strcat(ptr %a, ptr %b) {
entry:
  %a_null = icmp eq ptr %a, null
  %b_null = icmp eq ptr %b, null
  %sa = select i1 %a_null, ptr @zen_rt_empty_str, ptr %a
  %sb = select i1 %b_null, ptr @zen_rt_empty_str, ptr %b
  %la = call i64 @zen_rt_strlen(ptr %sa)
  %lb = call i64 @zen_rt_strlen(ptr %sb)
  %tot = add i64 %la, %lb
  %tot1 = add i64 %tot, 1
  %buf = call ptr @zen_rt_alloc(i64 %tot1)
  %is_null = icmp eq ptr %buf, null
  br i1 %is_null, label %fail, label %copy_a_init
fail:
  ret ptr @zen_rt_empty_str
copy_a_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_a_loop
copy_a_loop:
  %ia = load i64, ptr %i, align 8
  %oka = icmp slt i64 %ia, %la
  br i1 %oka, label %copy_a_step, label %copy_b_init
copy_a_step:
  %spa = getelementptr inbounds i8, ptr %sa, i64 %ia
  %cha = load i8, ptr %spa, align 1
  %dpa = getelementptr inbounds i8, ptr %buf, i64 %ia
  store i8 %cha, ptr %dpa, align 1
  %nia = add i64 %ia, 1
  store i64 %nia, ptr %i, align 8
  br label %copy_a_loop
copy_b_init:
  store i64 0, ptr %i, align 8
  br label %copy_b_loop
copy_b_loop:
  %ib = load i64, ptr %i, align 8
  %okb = icmp slt i64 %ib, %lb
  br i1 %okb, label %copy_b_step, label %finish
copy_b_step:
  %spb = getelementptr inbounds i8, ptr %sb, i64 %ib
  %chb = load i8, ptr %spb, align 1
  %doff = add i64 %la, %ib
  %dpb = getelementptr inbounds i8, ptr %buf, i64 %doff
  store i8 %chb, ptr %dpb, align 1
  %nib = add i64 %ib, 1
  store i64 %nib, ptr %i, align 8
  br label %copy_b_loop
finish:
  %zp = getelementptr inbounds i8, ptr %buf, i64 %tot
  store i8 0, ptr %zp, align 1
  ret ptr %buf
}

define i64 @zen_rt_char_at(ptr %s, i64 %idx) {
entry:
  %is_null = icmp eq ptr %s, null
  %neg = icmp slt i64 %idx, 0
  %bad0 = or i1 %is_null, %neg
  br i1 %bad0, label %ret0, label %check_len
check_len:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p = getelementptr inbounds i8, ptr %s, i64 %idx
  %ch = load i8, ptr %p, align 1
  %res = zext i8 %ch to i64
  ret i64 %res
ret0:
  ret i64 0
}

define ptr @zen_rt_substr(ptr %s, i64 %start, i64 %end) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %empty, label %calc
empty:
  ret ptr @zen_rt_empty_str
calc:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %s0 = call i64 @zen_clamp(i64 %start, i64 0, i64 %len)
  %e0 = call i64 @zen_clamp(i64 %end, i64 %s0, i64 %len)
  %slen = sub i64 %e0, %s0
  %alloc_sz = add i64 %slen, 1
  %buf = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %copy_init
copy_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %slen
  br i1 %ok, label %copy_step, label %done
copy_step:
  %src_off = add i64 %s0, %ci
  %sp = getelementptr inbounds i8, ptr %s, i64 %src_off
  %b = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %buf, i64 %ci
  store i8 %b, ptr %dp, align 1
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %copy_loop
done:
  %zp = getelementptr inbounds i8, ptr %buf, i64 %slen
  store i8 0, ptr %zp, align 1
  ret ptr %buf
}

define ptr @zen_rt_from_char_code(i64 %code) {
entry:
  %buf = call ptr @zen_rt_alloc(i64 2)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %ok
empty:
  ret ptr @zen_rt_empty_str
ok:
  %b = trunc i64 %code to i8
  store i8 %b, ptr %buf, align 1
  %p1 = getelementptr inbounds i8, ptr %buf, i64 1
  store i8 0, ptr %p1, align 1
  ret ptr %buf
}

define ptr @zen_rt_int_to_str(i64 %n) {
entry:
  %buf = call ptr @zen_rt_alloc(i64 32)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %check_neg
empty:
  ret ptr @zen_rt_empty_str
check_neg:
  %is_neg = icmp slt i64 %n, 0
  br i1 %is_neg, label %neg_branch, label %pos_branch
neg_branch:
  store i8 45, ptr %buf, align 1
  %abs_n = sub i64 0, %n
  %end_neg = call i64 @zen_append_uint(ptr %buf, i64 1, i64 %abs_n)
  %zp1 = getelementptr inbounds i8, ptr %buf, i64 %end_neg
  store i8 0, ptr %zp1, align 1
  ret ptr %buf
pos_branch:
  %end_pos = call i64 @zen_append_uint(ptr %buf, i64 0, i64 %n)
  %zp2 = getelementptr inbounds i8, ptr %buf, i64 %end_pos
  store i8 0, ptr %zp2, align 1
  ret ptr %buf
}

define i64 @zen_rt_parse_int(ptr %s) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %ret0, label %init
ret0:
  ret i64 0
init:
  %idx = alloca i64, align 8
  %neg = alloca i64, align 8
  %acc = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  store i64 0, ptr %neg, align 8
  store i64 0, ptr %acc, align 8
  br label %skip_ws
skip_ws:
  %i0 = load i64, ptr %idx, align 8
  %p0 = getelementptr inbounds i8, ptr %s, i64 %i0
  %c0 = load i8, ptr %p0, align 1
  %is_sp = icmp eq i8 %c0, 32
  %is_tab = icmp eq i8 %c0, 9
  %is_nl = icmp eq i8 %c0, 10
  %is_cr = icmp eq i8 %c0, 13
  %w1 = or i1 %is_sp, %is_tab
  %w2 = or i1 %is_nl, %is_cr
  %is_ws = or i1 %w1, %w2
  br i1 %is_ws, label %ws_next, label %check_sign
ws_next:
  %ni0 = add i64 %i0, 1
  store i64 %ni0, ptr %idx, align 8
  br label %skip_ws
check_sign:
  %i1 = load i64, ptr %idx, align 8
  %p1 = getelementptr inbounds i8, ptr %s, i64 %i1
  %c1 = load i8, ptr %p1, align 1
  %is_minus = icmp eq i8 %c1, 45
  br i1 %is_minus, label %set_neg, label %check_plus
set_neg:
  store i64 1, ptr %neg, align 8
  %ni1 = add i64 %i1, 1
  store i64 %ni1, ptr %idx, align 8
  br label %digits
check_plus:
  %is_plus = icmp eq i8 %c1, 43
  br i1 %is_plus, label %skip_plus, label %digits
skip_plus:
  %ni2 = add i64 %i1, 1
  store i64 %ni2, ptr %idx, align 8
  br label %digits
digits:
  %i2 = load i64, ptr %idx, align 8
  %p2 = getelementptr inbounds i8, ptr %s, i64 %i2
  %c2 = load i8, ptr %p2, align 1
  %ge0 = icmp sge i8 %c2, 48
  %le9 = icmp sle i8 %c2, 57
  %is_dig = and i1 %ge0, %le9
  br i1 %is_dig, label %digit_step, label %done
digit_step:
  %d8 = sub i8 %c2, 48
  %d = zext i8 %d8 to i64
  %cur = load i64, ptr %acc, align 8
  %mul10 = mul i64 %cur, 10
  %next_acc = add i64 %mul10, %d
  store i64 %next_acc, ptr %acc, align 8
  %ni3 = add i64 %i2, 1
  store i64 %ni3, ptr %idx, align 8
  br label %digits
done:
  %res = load i64, ptr %acc, align 8
  %was_neg = load i64, ptr %neg, align 8
  %is_n = icmp ne i64 %was_neg, 0
  %neg_res = sub i64 0, %res
  %final = select i1 %is_n, i64 %neg_res, i64 %res
  ret i64 %final
}

define i64 @zen_rt_str_find(ptr %hay, ptr %needle, i64 %start) {
entry:
  %hnull = icmp eq ptr %hay, null
  %nnull = icmp eq ptr %needle, null
  %bad = or i1 %hnull, %nnull
  br i1 %bad, label %not_found, label %lens
lens:
  %hlen = call i64 @zen_rt_strlen(ptr %hay)
  %nlen = call i64 @zen_rt_strlen(ptr %needle)
  %s_neg = icmp slt i64 %start, 0
  %s0 = select i1 %s_neg, i64 0, i64 %start
  %n_empty = icmp eq i64 %nlen, 0
  br i1 %n_empty, label %empty_needle, label %check_bounds
empty_needle:
  %in_range = icmp sle i64 %s0, %hlen
  br i1 %in_range, label %ret_s0, label %not_found
ret_s0:
  ret i64 %s0
check_bounds:
  %s_gt = icmp sgt i64 %s0, %hlen
  br i1 %s_gt, label %not_found, label %check_rem
check_rem:
  %rem = sub i64 %hlen, %s0
  %too_long = icmp sgt i64 %nlen, %rem
  br i1 %too_long, label %not_found, label %search_init
search_init:
  %limit = sub i64 %hlen, %nlen
  %i = alloca i64, align 8
  %j = alloca i64, align 8
  store i64 %s0, ptr %i, align 8
  br label %outer_loop
outer_loop:
  %ci = load i64, ptr %i, align 8
  %i_ok = icmp sle i64 %ci, %limit
  br i1 %i_ok, label %inner_init, label %not_found
inner_init:
  store i64 0, ptr %j, align 8
  br label %inner_loop
inner_loop:
  %cj = load i64, ptr %j, align 8
  %j_done = icmp sge i64 %cj, %nlen
  br i1 %j_done, label %found, label %cmp_byte
cmp_byte:
  %hoff = add i64 %ci, %cj
  %hp = getelementptr inbounds i8, ptr %hay, i64 %hoff
  %np = getelementptr inbounds i8, ptr %needle, i64 %cj
  %hb = load i8, ptr %hp, align 1
  %nb = load i8, ptr %np, align 1
  %same = icmp eq i8 %hb, %nb
  br i1 %same, label %inner_next, label %outer_next
inner_next:
  %nj = add i64 %cj, 1
  store i64 %nj, ptr %j, align 8
  br label %inner_loop
outer_next:
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %outer_loop
found:
  ret i64 %ci
not_found:
  ret i64 -1
}

define ptr @zen_rt_list_new(i64 %init_cap) {
entry:
  %hdr = call ptr @zen_rt_alloc(i64 24)
  %hnull = icmp eq ptr %hdr, null
  br i1 %hnull, label %fail, label %init
fail:
  ret ptr null
init:
  %small = icmp slt i64 %init_cap, 8
  %cap = select i1 %small, i64 8, i64 %init_cap
  %bytes = mul i64 %cap, 8
  %data = call ptr @zen_rt_alloc(i64 %bytes)
  store i64 0, ptr %hdr, align 8
  %p1 = getelementptr inbounds i64, ptr %hdr, i64 1
  store i64 %cap, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %hdr, i64 2
  store ptr %data, ptr %p2, align 8
  ret ptr %hdr
}

define i64 @zen_rt_list_len(ptr %list) {
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %ok
ret0:
  ret i64 0
ok:
  %len = load i64, ptr %list, align 8
  ret i64 %len
}

define i64 @zen_rt_list_get(ptr %list, i64 %idx) {
entry:
  %is_null = icmp eq ptr %list, null
  %neg = icmp slt i64 %idx, 0
  %bad = or i1 %is_null, %neg
  br i1 %bad, label %ret0, label %check_len
check_len:
  %len = load i64, ptr %list, align 8
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %load_elem
load_elem:
  %ep = getelementptr inbounds i64, ptr %data, i64 %idx
  %val = load i64, ptr %ep, align 8
  ret i64 %val
ret0:
  ret i64 0
}

define i64 @zen_rt_list_set(ptr %list, i64 %idx, i64 %val) {
entry:
  %is_null = icmp eq ptr %list, null
  %neg = icmp slt i64 %idx, 0
  %bad = or i1 %is_null, %neg
  br i1 %bad, label %ret0, label %check_len
check_len:
  %len = load i64, ptr %list, align 8
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %store_elem
store_elem:
  %ep = getelementptr inbounds i64, ptr %data, i64 %idx
  store i64 %val, ptr %ep, align 8
  ret i64 1
ret0:
  ret i64 0
}

define i64 @zen_rt_list_push(ptr %list, i64 %val) {
entry:
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %load_hdr
ret0:
  ret i64 0
load_hdr:
  %len = load i64, ptr %list, align 8
  %p1 = getelementptr inbounds i64, ptr %list, i64 1
  %cap = load i64, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %need_grow = icmp sge i64 %len, %cap
  br i1 %need_grow, label %grow, label %append
grow:
  %c2 = mul i64 %cap, 2
  %small = icmp slt i64 %c2, 8
  %ncap = select i1 %small, i64 8, i64 %c2
  %nbytes = mul i64 %ncap, 8
  %ndata = call ptr @zen_rt_alloc(i64 %nbytes)
  %nnull = icmp eq ptr %ndata, null
  br i1 %nnull, label %ret0, label %copy_init
copy_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i64, ptr %data, i64 %ci
  %elem = load i64, ptr %sp, align 8
  %dp = getelementptr inbounds i64, ptr %ndata, i64 %ci
  store i64 %elem, ptr %dp, align 8
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %data)
  store i64 %ncap, ptr %p1, align 8
  store ptr %ndata, ptr %p2, align 8
  br label %append
append:
  %cur_data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %cur_data, null
  br i1 %dnull, label %ret0, label %do_store
do_store:
  %slot = getelementptr inbounds i64, ptr %cur_data, i64 %len
  store i64 %val, ptr %slot, align 8
  %nlen = add i64 %len, 1
  store i64 %nlen, ptr %list, align 8
  ret i64 %nlen
}

define i64 @zen_rt_list_pop(ptr %list) {
entry:
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %check_len
ret0:
  ret i64 0
check_len:
  %len = load i64, ptr %list, align 8
  %empty = icmp sle i64 %len, 0
  br i1 %empty, label %ret0, label %pop_elem
pop_elem:
  %nlen = sub i64 %len, 1
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %load_last
load_last:
  %ep = getelementptr inbounds i64, ptr %data, i64 %nlen
  %val = load i64, ptr %ep, align 8
  store i64 %nlen, ptr %list, align 8
  ret i64 %val
}

define i64 @vgz_abrir_ventana(i64 %w, i64 %h, ptr %title) {
entry:
  %old = load ptr, ptr @vgz_fb_ptr
  call void @zen_rt_free(ptr %old)
  %cw = call i64 @zen_clamp(i64 %w, i64 1, i64 1024)
  %ch = call i64 @zen_clamp(i64 %h, i64 1, i64 1024)
  %px_count = mul i64 %cw, %ch
  %byte_count = mul i64 %px_count, 3
  %fb = call ptr @zen_rt_alloc(i64 %byte_count)
  store ptr %fb, ptr @vgz_fb_ptr
  store i64 %cw, ptr @vgz_fb_w, align 8
  store i64 %ch, ptr @vgz_fb_h, align 8
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %clear_init
clear_init:
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %clear_loop
clear_loop:
  %i = load i64, ptr %idx, align 8
  %cond = icmp slt i64 %i, %px_count
  br i1 %cond, label %clear_px, label %done
clear_px:
  %off = mul i64 %i, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %off
  %off1 = add i64 %off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %off1
  %off2 = add i64 %off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %off2
  store i8 11, ptr %p0, align 1
  store i8 15, ptr %p1, align 1
  store i8 23, ptr %p2, align 1
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %clear_loop
done:
  ret i64 %px_count
}

define i64 @vgz_dibujar_rect(i64 %x, i64 %y, i64 %rw, i64 %rh, i64 %r, i64 %g, i64 %b) {
entry:
  %fb = load ptr, ptr @vgz_fb_ptr
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %bounds
bounds:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %x0 = call i64 @zen_clamp(i64 %x, i64 0, i64 %fw)
  %y0 = call i64 @zen_clamp(i64 %y, i64 0, i64 %fh)
  %x_end_raw = add i64 %x, %rw
  %y_end_raw = add i64 %y, %rh
  %x1 = call i64 @zen_clamp(i64 %x_end_raw, i64 0, i64 %fw)
  %y1 = call i64 @zen_clamp(i64 %y_end_raw, i64 0, i64 %fh)
  %cr = call i64 @zen_clamp(i64 %r, i64 0, i64 255)
  %cg = call i64 @zen_clamp(i64 %g, i64 0, i64 255)
  %cb = call i64 @zen_clamp(i64 %b, i64 0, i64 255)
  %br8 = trunc i64 %cr to i8
  %bg8 = trunc i64 %cg to i8
  %bb8 = trunc i64 %cb to i8

  %py = alloca i64, align 8
  %px = alloca i64, align 8
  store i64 %y0, ptr %py, align 8
  br label %y_loop
y_loop:
  %cy = load i64, ptr %py, align 8
  %y_ok = icmp slt i64 %cy, %y1
  br i1 %y_ok, label %x_init, label %done
x_init:
  store i64 %x0, ptr %px, align 8
  br label %x_loop
x_loop:
  %cx = load i64, ptr %px, align 8
  %x_ok = icmp slt i64 %cx, %x1
  br i1 %x_ok, label %draw_px, label %y_next
draw_px:
  %row_off = mul i64 %cy, %fw
  %px_idx = add i64 %row_off, %cx
  %byte_off = mul i64 %px_idx, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %byte_off
  %o1 = add i64 %byte_off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %o1
  %o2 = add i64 %byte_off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %o2
  store i8 %br8, ptr %p0, align 1
  store i8 %bg8, ptr %p1, align 1
  store i8 %bb8, ptr %p2, align 1
  %nx = add i64 %cx, 1
  store i64 %nx, ptr %px, align 8
  br label %x_loop
y_next:
  %ny = add i64 %cy, 1
  store i64 %ny, ptr %py, align 8
  br label %y_loop
done:
  ret i64 1
}

define i64 @vgz_limpiar_ventana(i64 %r, i64 %g, i64 %b) {
entry:
  %fb = load ptr, ptr @vgz_fb_ptr
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %init
init:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %total = mul i64 %fw, %fh
  %cr = call i64 @zen_clamp(i64 %r, i64 0, i64 255)
  %cg = call i64 @zen_clamp(i64 %g, i64 0, i64 255)
  %cb = call i64 @zen_clamp(i64 %b, i64 0, i64 255)
  %r8 = trunc i64 %cr to i8
  %g8 = trunc i64 %cg to i8
  %b8 = trunc i64 %cb to i8
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %ok = icmp slt i64 %i, %total
  br i1 %ok, label %step, label %done
step:
  %off = mul i64 %i, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %off
  %o1 = add i64 %off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %o1
  %o2 = add i64 %off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %o2
  store i8 %r8, ptr %p0, align 1
  store i8 %g8, ptr %p1, align 1
  store i8 %b8, ptr %p2, align 1
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
done:
  ret i64 1
}

define i64 @vgz_dibujar_texto(i64 %x, i64 %y, ptr %text, i64 %scale, i64 %r, i64 %g, i64 %b) {
entry:
  %is_null = icmp eq ptr %text, null
  br i1 %is_null, label %done, label %init
init:
  %sc = call i64 @zen_clamp(i64 %scale, i64 1, i64 16)
  %cx = alloca i64, align 8
  %cy = alloca i64, align 8
  %idx = alloca i64, align 8
  %row = alloca i64, align 8
  %col = alloca i64, align 8
  store i64 %x, ptr %cx, align 8
  store i64 %y, ptr %cy, align 8
  store i64 0, ptr %idx, align 8
  br label %char_loop
char_loop:
  %ci = load i64, ptr %idx, align 8
  %cp = getelementptr inbounds i8, ptr %text, i64 %ci
  %ch_raw = load i8, ptr %cp, align 1
  %ch = zext i8 %ch_raw to i64
  %is_end = icmp eq i64 %ch, 0
  br i1 %is_end, label %done, label %check_nl
check_nl:
  %is_nl = icmp eq i64 %ch, 10
  br i1 %is_nl, label %do_nl, label %check_cr
do_nl:
  store i64 %x, ptr %cx, align 8
  %cur_y0 = load i64, ptr %cy, align 8
  %line_h = mul i64 9, %sc
  %ny = add i64 %cur_y0, %line_h
  store i64 %ny, ptr %cy, align 8
  %ci_nl = add i64 %ci, 1
  store i64 %ci_nl, ptr %idx, align 8
  br label %char_loop
check_cr:
  %is_cr = icmp eq i64 %ch, 13
  br i1 %is_cr, label %do_cr, label %check_c3
do_cr:
  %ci_cr = add i64 %ci, 1
  store i64 %ci_cr, ptr %idx, align 8
  br label %char_loop
check_c3:
  %is_c3 = icmp eq i64 %ch, 195
  br i1 %is_c3, label %handle_c3, label %check_c2
handle_c3:
  %ci_c3_next = add i64 %ci, 1
  %cp2 = getelementptr inbounds i8, ptr %text, i64 %ci_c3_next
  %b2_raw = load i8, ptr %cp2, align 1
  %b2 = zext i8 %b2_raw to i64
  %b2_0 = icmp eq i64 %b2, 0
  br i1 %b2_0, label %done, label %map_c3
map_c3:
  %ci_c3_end = add i64 %ci, 2
  store i64 %ci_c3_end, ptr %idx, align 8
  %m95 = icmp eq i64 %b2, 161
  %m96 = icmp eq i64 %b2, 169
  %m97 = icmp eq i64 %b2, 173
  %m98 = icmp eq i64 %b2, 179
  %m99 = icmp eq i64 %b2, 186
  %m100 = icmp eq i64 %b2, 177
  %m101 = icmp eq i64 %b2, 188
  %m102 = icmp eq i64 %b2, 129
  %m103 = icmp eq i64 %b2, 137
  %m104 = icmp eq i64 %b2, 141
  %m105 = icmp eq i64 %b2, 147
  %m106 = icmp eq i64 %b2, 154
  %m107 = icmp eq i64 %b2, 145
  %g0 = select i1 %m95, i64 95, i64 31
  %g1 = select i1 %m96, i64 96, i64 %g0
  %g2 = select i1 %m97, i64 97, i64 %g1
  %g3 = select i1 %m98, i64 98, i64 %g2
  %g4 = select i1 %m99, i64 99, i64 %g3
  %g5 = select i1 %m100, i64 100, i64 %g4
  %g6 = select i1 %m101, i64 101, i64 %g5
  %g7 = select i1 %m102, i64 102, i64 %g6
  %g8 = select i1 %m103, i64 103, i64 %g7
  %g9 = select i1 %m104, i64 104, i64 %g8
  %g10 = select i1 %m105, i64 105, i64 %g9
  %g11 = select i1 %m106, i64 106, i64 %g10
  %gc3 = select i1 %m107, i64 107, i64 %g11
  br label %draw_glyph
check_c2:
  %is_c2 = icmp eq i64 %ch, 194
  br i1 %is_c2, label %handle_c2, label %check_ascii
handle_c2:
  %ci_c2_next = add i64 %ci, 1
  %cp2b = getelementptr inbounds i8, ptr %text, i64 %ci_c2_next
  %b2b_raw = load i8, ptr %cp2b, align 1
  %b2b = zext i8 %b2b_raw to i64
  %b2b_0 = icmp eq i64 %b2b, 0
  br i1 %b2b_0, label %done, label %map_c2
map_c2:
  %ci_c2_end = add i64 %ci, 2
  store i64 %ci_c2_end, ptr %idx, align 8
  %m108 = icmp eq i64 %b2b, 161
  %m109 = icmp eq i64 %b2b, 191
  %gc2a = select i1 %m108, i64 108, i64 0
  %gc2 = select i1 %m109, i64 109, i64 %gc2a
  br label %draw_glyph
check_ascii:
  %ci_1 = add i64 %ci, 1
  store i64 %ci_1, ptr %idx, align 8
  %ge32 = icmp sge i64 %ch, 32
  %le126 = icmp sle i64 %ch, 126
  %is_asc = and i1 %ge32, %le126
  br i1 %is_asc, label %map_asc, label %char_loop
map_asc:
  %gasc = sub i64 %ch, 32
  br label %draw_glyph
draw_glyph:
  %gidx = phi i64 [ %gc3, %map_c3 ], [ %gc2, %map_c2 ], [ %gasc, %map_asc ]
  %base_x = load i64, ptr %cx, align 8
  %base_y = load i64, ptr %cy, align 8
  store i64 0, ptr %row, align 8
  br label %row_loop
row_loop:
  %ry = load i64, ptr %row, align 8
  %ry_ok = icmp slt i64 %ry, 7
  br i1 %ry_ok, label %row_body, label %advance_x
row_body:
  %g_base = mul i64 %gidx, 7
  %g_off = add i64 %g_base, %ry
  %gp = getelementptr inbounds [770 x i8], ptr @vgz_font_5x7, i64 0, i64 %g_off
  %bits_raw = load i8, ptr %gp, align 1
  %bits = zext i8 %bits_raw to i64
  store i64 0, ptr %col, align 8
  br label %col_loop
col_loop:
  %rx = load i64, ptr %col, align 8
  %rx_ok = icmp slt i64 %rx, 5
  br i1 %rx_ok, label %col_body, label %row_next
col_body:
  %shift = sub i64 4, %rx
  %shifted = lshr i64 %bits, %shift
  %bit = and i64 %shifted, 1
  %lit = icmp ne i64 %bit, 0
  br i1 %lit, label %plot_px, label %col_next
plot_px:
  %dx = mul i64 %rx, %sc
  %dy = mul i64 %ry, %sc
  %px_x = add i64 %base_x, %dx
  %px_y = add i64 %base_y, %dy
  %ign = call i64 @vgz_dibujar_rect(i64 %px_x, i64 %px_y, i64 %sc, i64 %sc, i64 %r, i64 %g, i64 %b)
  br label %col_next
col_next:
  %nrx = add i64 %rx, 1
  store i64 %nrx, ptr %col, align 8
  br label %col_loop
row_next:
  %nry = add i64 %ry, 1
  store i64 %nry, ptr %row, align 8
  br label %row_loop
advance_x:
  %adv = mul i64 6, %sc
  %next_cx = add i64 %base_x, %adv
  store i64 %next_cx, ptr %cx, align 8
  br label %char_loop
done:
  ret i64 1
}
"#;
    format!("{}{}", prefix, helpers)
}

// ============================================================================
// Pure no_std Linux x86_64 Runtime (direct kernel syscalls + _start)
// ============================================================================

fn emit_linux_x64_nostd_rt_ir() -> String {
    format!(
        r#"; Zen Lang Pure no_std Runtime (Linux x86_64 syscalls + Self-Hosting + VGZ Framebuffer)
target triple = "x86_64-unknown-linux-gnu"

declare i32 @main()

@.nl = private unnamed_addr constant [2 x i8] c"\0A\00", align 1
@.vgz_ppm_path = private unnamed_addr constant [14 x i8] c"vgz_frame.ppm\00", align 1
@.zen_sh_path = private unnamed_addr constant [8 x i8] c"/bin/sh\00", align 1
@.zen_sh_c = private unnamed_addr constant [3 x i8] c"-c\00", align 1

@vgz_fb_ptr = internal global ptr null, align 8
@vgz_fb_w = internal global i64 0, align 8
@vgz_fb_h = internal global i64 0, align 8
@zen_saved_argc = internal global i64 0, align 8
@zen_saved_argv = internal global ptr null, align 8
@zen_saved_envp = internal global ptr null, align 8

define i64 @zen_rt_sys_read(i64 %fd, ptr %buf, i64 %len) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 0, i64 %fd, ptr %buf, i64 %len)
  ret i64 %r
}}

define i64 @zen_rt_sys_write(i64 %fd, ptr %buf, i64 %len) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 1, i64 %fd, ptr %buf, i64 %len)
  ret i64 %r
}}

define i64 @zen_rt_sys_open(ptr %path, i64 %flags, i64 %mode) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 2, ptr %path, i64 %flags, i64 %mode)
  ret i64 %r
}}

define i64 @zen_rt_sys_close(i64 %fd) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 3, i64 %fd)
  ret i64 %r
}}

define i64 @zen_rt_sys_access(ptr %path, i64 %mode) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 21, ptr %path, i64 %mode)
  ret i64 %r
}}

define i64 @zen_rt_sys_fork() {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},~{{rcx}},~{{r11}},~{{memory}}"(i64 57)
  ret i64 %r
}}

define i64 @zen_rt_sys_execve(ptr %path, ptr %argv, ptr %envp) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 59, ptr %path, ptr %argv, ptr %envp)
  ret i64 %r
}}

define i64 @zen_rt_sys_wait4(i64 %pid, ptr %status, i64 %opts, ptr %rusage) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},{{r10}},~{{rcx}},~{{r11}},~{{memory}}"(i64 61, i64 %pid, ptr %status, i64 %opts, ptr %rusage)
  ret i64 %r
}}

define i64 @zen_rt_exit(i64 %code) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 60, i64 %code)
  ret i64 0
}}

define void @zen_rt_init_args(i64 %argc, ptr %argv) {{
entry:
  store i64 %argc, ptr @zen_saved_argc, align 8
  store ptr %argv, ptr @zen_saved_argv, align 8
  %env_off = add i64 %argc, 1
  %envp = getelementptr inbounds ptr, ptr %argv, i64 %env_off
  store ptr %envp, ptr @zen_saved_envp, align 8
  ret void
}}

define i64 @zen_rt_argc() {{
  %c = load i64, ptr @zen_saved_argc, align 8
  ret i64 %c
}}

define ptr @zen_rt_argv(i64 %idx) {{
entry:
  %c = load i64, ptr @zen_saved_argc, align 8
  %neg = icmp slt i64 %idx, 0
  %oob = icmp sge i64 %idx, %c
  %bad = or i1 %neg, %oob
  br i1 %bad, label %empty, label %load_arr
load_arr:
  %arr = load ptr, ptr @zen_saved_argv, align 8
  %null_arr = icmp eq ptr %arr, null
  br i1 %null_arr, label %empty, label %load_p
load_p:
  %pp = getelementptr inbounds ptr, ptr %arr, i64 %idx
  %s = load ptr, ptr %pp, align 8
  %null_s = icmp eq ptr %s, null
  br i1 %null_s, label %empty, label %ok
ok:
  ret ptr %s
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_alloc(i64 %size) {{
  %raw_sz = add i64 %size, 16
  %addr = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},{{r10}},{{r8}},{{r9}},~{{rcx}},~{{r11}},~{{memory}}"(i64 9, i64 0, i64 %raw_sz, i64 3, i64 34, i64 -1, i64 0)
  %is_err = icmp slt i64 %addr, 0
  br i1 %is_err, label %fail, label %ok
fail:
  ret ptr null
ok:
  %base = inttoptr i64 %addr to ptr
  store i64 %raw_sz, ptr %base, align 8
  %user = getelementptr inbounds i8, ptr %base, i64 16
  ret ptr %user
}}

define void @zen_rt_free(ptr %user_ptr) {{
  %is_null = icmp eq ptr %user_ptr, null
  br i1 %is_null, label %done, label %do_unmap
do_unmap:
  %base = getelementptr inbounds i8, ptr %user_ptr, i64 -16
  %raw_sz = load i64, ptr %base, align 8
  %addr = ptrtoint ptr %base to i64
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 11, i64 %addr, i64 %raw_sz)
  br label %done
done:
  ret void
}}

define void @zen_rt_print_str(ptr %s) {{
entry:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %w1 = call i64 @zen_rt_sys_write(i64 1, ptr %s, i64 %len)
  %w2 = call i64 @zen_rt_sys_write(i64 1, ptr @.nl, i64 1)
  ret void
}}

define void @zen_rt_print_i64(i64 %n) {{
entry:
  %buf = alloca [32 x i8], align 1
  %pos = alloca i64, align 8
  %cur = alloca i64, align 8
  %neg = alloca i1, align 1
  %nl_p = getelementptr inbounds i8, ptr %buf, i64 31
  store i8 10, ptr %nl_p, align 1
  store i64 31, ptr %pos, align 8

  %is_zero = icmp eq i64 %n, 0
  br i1 %is_zero, label %emit_zero, label %check_neg

emit_zero:
  %z_p = getelementptr inbounds i8, ptr %buf, i64 30
  store i8 48, ptr %z_p, align 1
  store i64 30, ptr %pos, align 8
  br label %flush

check_neg:
  %is_neg = icmp slt i64 %n, 0
  store i1 %is_neg, ptr %neg, align 1
  %abs_n = sub i64 0, %n
  %start_val = select i1 %is_neg, i64 %abs_n, i64 %n
  store i64 %start_val, ptr %cur, align 8
  br label %digits_loop

digits_loop:
  %v = load i64, ptr %cur, align 8
  %v_zero = icmp eq i64 %v, 0
  br i1 %v_zero, label %maybe_sign, label %emit_digit

emit_digit:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %ascii = add i64 %rem, 48
  %ch = trunc i64 %ascii to i8
  %p_cur = load i64, ptr %pos, align 8
  %p_next = sub i64 %p_cur, 1
  store i64 %p_next, ptr %pos, align 8
  %slot = getelementptr inbounds i8, ptr %buf, i64 %p_next
  store i8 %ch, ptr %slot, align 1
  br label %digits_loop

maybe_sign:
  %was_neg = load i1, ptr %neg, align 1
  br i1 %was_neg, label %emit_minus, label %flush

emit_minus:
  %p_m = load i64, ptr %pos, align 8
  %p_mnext = sub i64 %p_m, 1
  store i64 %p_mnext, ptr %pos, align 8
  %m_slot = getelementptr inbounds i8, ptr %buf, i64 %p_mnext
  store i8 45, ptr %m_slot, align 1
  br label %flush

flush:
  %start_idx = load i64, ptr %pos, align 8
  %out_ptr = getelementptr inbounds i8, ptr %buf, i64 %start_idx
  %out_len = sub i64 32, %start_idx
  %w = call i64 @zen_rt_sys_write(i64 1, ptr %out_ptr, i64 %out_len)
  ret void
}}

{common}

define ptr @zen_rt_read_file(ptr %path) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %empty, label %open_f
open_f:
  %fd = call i64 @zen_rt_sys_open(ptr %path, i64 0, i64 0)
  %bad_fd = icmp slt i64 %fd, 0
  br i1 %bad_fd, label %empty, label %init_buf
init_buf:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bufp = alloca ptr, align 8
  %b0 = call ptr @zen_rt_alloc(i64 4096)
  %b0null = icmp eq ptr %b0, null
  br i1 %b0null, label %close_empty, label %setup
setup:
  store i64 4096, ptr %cap, align 8
  store i64 0, ptr %len, align 8
  store ptr %b0, ptr %bufp, align 8
  br label %read_check
read_check:
  %ccap = load i64, ptr %cap, align 8
  %clen = load i64, ptr %len, align 8
  %used1 = add i64 %clen, 1025
  %need_grow = icmp sgt i64 %used1, %ccap
  br i1 %need_grow, label %grow, label %do_read
grow:
  %ncap = mul i64 %ccap, 2
  %old = load ptr, ptr %bufp, align 8
  %nbuf = call ptr @zen_rt_alloc(i64 %ncap)
  %nnull = icmp eq ptr %nbuf, null
  br i1 %nnull, label %finish_close, label %copy_init
copy_init:
  %ci = alloca i64, align 8
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %idx = load i64, ptr %ci, align 8
  %cok = icmp slt i64 %idx, %clen
  br i1 %cok, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i8, ptr %old, i64 %idx
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %nbuf, i64 %idx
  store i8 %bv, ptr %dp, align 1
  %nidx = add i64 %idx, 1
  store i64 %nidx, ptr %ci, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %old)
  store ptr %nbuf, ptr %bufp, align 8
  store i64 %ncap, ptr %cap, align 8
  br label %do_read
do_read:
  %cur_cap = load i64, ptr %cap, align 8
  %cur_len = load i64, ptr %len, align 8
  %cur_buf = load ptr, ptr %bufp, align 8
  %max_r = sub i64 %cur_cap, 1
  %avail = sub i64 %max_r, %cur_len
  %dst = getelementptr inbounds i8, ptr %cur_buf, i64 %cur_len
  %n = call i64 @zen_rt_sys_read(i64 %fd, ptr %dst, i64 %avail)
  %is_eintr = icmp eq i64 %n, -4
  br i1 %is_eintr, label %do_read, label %check_read_res
check_read_res:
  %read_ok = icmp sgt i64 %n, 0
  br i1 %read_ok, label %adv, label %finish_close
adv:
  %nlen = add i64 %cur_len, %n
  store i64 %nlen, ptr %len, align 8
  br label %read_check
finish_close:
  %c_res = call i64 @zen_rt_sys_close(i64 %fd)
  %f_len = load i64, ptr %len, align 8
  %f_buf = load ptr, ptr %bufp, align 8
  %zp = getelementptr inbounds i8, ptr %f_buf, i64 %f_len
  store i8 0, ptr %zp, align 1
  ret ptr %f_buf
close_empty:
  %c2 = call i64 @zen_rt_sys_close(i64 %fd)
  br label %empty
empty:
  ret ptr @zen_rt_empty_str
}}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %open_f
open_f:
  %fd = call i64 @zen_rt_sys_open(ptr %path, i64 577, i64 420)
  %bad_fd = icmp slt i64 %fd, 0
  br i1 %bad_fd, label %fail, label %check_content
check_content:
  %cnull = icmp eq ptr %content, null
  br i1 %cnull, label %close_ok, label %init_w
init_w:
  %tot = call i64 @zen_rt_strlen(ptr %content)
  %off = alloca i64, align 8
  store i64 0, ptr %off, align 8
  br label %w_loop
w_loop:
  %cur = load i64, ptr %off, align 8
  %rem = sub i64 %tot, %cur
  %more = icmp sgt i64 %rem, 0
  br i1 %more, label %w_step, label %close_ok
w_step:
  %src = getelementptr inbounds i8, ptr %content, i64 %cur
  %wn = call i64 @zen_rt_sys_write(i64 %fd, ptr %src, i64 %rem)
  %is_eintr = icmp eq i64 %wn, -4
  br i1 %is_eintr, label %w_step, label %check_w
check_w:
  %wok = icmp sgt i64 %wn, 0
  br i1 %wok, label %w_adv, label %close_fail
w_adv:
  %ncur = add i64 %cur, %wn
  store i64 %ncur, ptr %off, align 8
  br label %w_loop
close_ok:
  %c1 = call i64 @zen_rt_sys_close(i64 %fd)
  ret i64 1
close_fail:
  %c2 = call i64 @zen_rt_sys_close(i64 %fd)
  br label %fail
fail:
  ret i64 0
}}

define i64 @zen_rt_file_exists(ptr %path) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %chk
chk:
  %r = call i64 @zen_rt_sys_access(ptr %path, i64 0)
  %ok = icmp eq i64 %r, 0
  %z = zext i1 %ok to i64
  ret i64 %z
no:
  ret i64 0
}}

define i64 @zen_rt_run_cmd(ptr %cmd) {{
entry:
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %fail, label %do_fork
do_fork:
  %pid = call i64 @zen_rt_sys_fork()
  %fork_err = icmp slt i64 %pid, 0
  br i1 %fork_err, label %fail, label %check_child
check_child:
  %is_child = icmp eq i64 %pid, 0
  br i1 %is_child, label %child, label %parent
child:
  %argv = alloca [4 x ptr], align 8
  %a0 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 0
  %a1 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 1
  %a2 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 2
  %a3 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 3
  store ptr @.zen_sh_path, ptr %a0, align 8
  store ptr @.zen_sh_c, ptr %a1, align 8
  store ptr %cmd, ptr %a2, align 8
  store ptr null, ptr %a3, align 8
  %empty_env = alloca [1 x ptr], align 8
  store ptr null, ptr %empty_env, align 8
  %saved_env = load ptr, ptr @zen_saved_envp, align 8
  %env_null = icmp eq ptr %saved_env, null
  %envp = select i1 %env_null, ptr %empty_env, ptr %saved_env
  %ex = call i64 @zen_rt_sys_execve(ptr @.zen_sh_path, ptr %argv, ptr %envp)
  %ign = call i64 @zen_rt_exit(i64 127)
  unreachable
parent:
  %st = alloca i32, align 4
  store i32 0, ptr %st, align 4
  br label %wait_loop
wait_loop:
  %wr = call i64 @zen_rt_sys_wait4(i64 %pid, ptr %st, i64 0, ptr null)
  %is_eintr = icmp eq i64 %wr, -4
  br i1 %is_eintr, label %wait_loop, label %wait_done
wait_done:
  %w_err = icmp slt i64 %wr, 0
  br i1 %w_err, label %fail, label %decode_st
decode_st:
  %w32 = load i32, ptr %st, align 4
  %w64 = sext i32 %w32 to i64
  %sig = and i64 %w64, 127
  %normal = icmp eq i64 %sig, 0
  br i1 %normal, label %normal_exit, label %fail
normal_exit:
  %shifted = lshr i64 %w64, 8
  %code = and i64 %shifted, 255
  ret i64 %code
fail:
  ret i64 -1
}}

define i64 @vgz_renderizar_ventana() {{
entry:
  %fb = load ptr, ptr @vgz_fb_ptr, align 8
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %write_ppm
write_ppm:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %hdr = alloca [64 x i8], align 1
  %h0 = getelementptr inbounds i8, ptr %hdr, i64 0
  store i8 80, ptr %h0, align 1
  %h1 = getelementptr inbounds i8, ptr %hdr, i64 1
  store i8 54, ptr %h1, align 1
  %h2 = getelementptr inbounds i8, ptr %hdr, i64 2
  store i8 10, ptr %h2, align 1
  %pos1 = call i64 @zen_append_uint(ptr %hdr, i64 3, i64 %fw)
  %sp = getelementptr inbounds i8, ptr %hdr, i64 %pos1
  store i8 32, ptr %sp, align 1
  %pos2_in = add i64 %pos1, 1
  %pos2 = call i64 @zen_append_uint(ptr %hdr, i64 %pos2_in, i64 %fh)
  %nl1 = getelementptr inbounds i8, ptr %hdr, i64 %pos2
  store i8 10, ptr %nl1, align 1
  %p255_0 = add i64 %pos2, 1
  %s2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_0
  store i8 50, ptr %s2, align 1
  %p255_1 = add i64 %pos2, 2
  %s5a = getelementptr inbounds i8, ptr %hdr, i64 %p255_1
  store i8 53, ptr %s5a, align 1
  %p255_2 = add i64 %pos2, 3
  %s5b = getelementptr inbounds i8, ptr %hdr, i64 %p255_2
  store i8 53, ptr %s5b, align 1
  %p255_3 = add i64 %pos2, 4
  %nl2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_3
  store i8 10, ptr %nl2, align 1
  %hdr_len = add i64 %pos2, 5

  %fd = call i64 @zen_rt_sys_open(ptr @.vgz_ppm_path, i64 577, i64 420)
  %fd_bad = icmp slt i64 %fd, 0
  br i1 %fd_bad, label %done, label %do_write
do_write:
  %w1 = call i64 @zen_rt_sys_write(i64 %fd, ptr %hdr, i64 %hdr_len)
  %px = mul i64 %fw, %fh
  %fb_bytes = mul i64 %px, 3
  %w2 = call i64 @zen_rt_sys_write(i64 %fd, ptr %fb, i64 %fb_bytes)
  %c = call i64 @zen_rt_sys_close(i64 %fd)
  br label %done
done:
  ret i64 1
}}

define void @_start() #0 {{
  call void asm sideeffect "movq (%rsp), %rdi\0Aleaq 8(%rsp), %rsi\0Aandq $$-16, %rsp\0Acall zen_rt_init_args\0Acall main\0Amovq %rax, %rdi\0Amovq $$60, %rax\0Asyscall", ""()
  unreachable
}}

attributes #0 = {{ naked }}
"#,
        common = emit_common_vgz_helpers_ir()
    )
}

// ============================================================================
// Pure no_std Windows x86_64 Runtime (Kernel32 API only, zero MSVCRT/UCRT)
// ============================================================================

fn emit_windows_x64_nostd_rt_ir() -> String {
    format!(
        r#"; Zen Lang Pure no_std Runtime (Windows x86_64 Kernel32 + Self-Hosting + VGZ Framebuffer)
target triple = "x86_64-pc-windows-msvc"

declare i32 @main()
declare ptr @GetStdHandle(i32)
declare i32 @WriteFile(ptr, ptr, i32, ptr, ptr)
declare i32 @ReadFile(ptr, ptr, i32, ptr, ptr)
declare ptr @VirtualAlloc(ptr, i64, i32, i32)
declare i32 @VirtualFree(ptr, i64, i32)
declare ptr @CreateFileA(ptr, i32, i32, ptr, i32, i32, ptr)
declare i32 @CloseHandle(ptr)
declare i32 @GetFileAttributesA(ptr)
declare ptr @GetCommandLineA()
declare i32 @CreateProcessA(ptr, ptr, ptr, ptr, i32, i32, ptr, ptr, ptr, ptr)
declare i32 @WaitForSingleObject(ptr, i32)
declare i32 @GetExitCodeProcess(ptr, ptr)
declare void @ExitProcess(i32)

@.nl = private unnamed_addr constant [2 x i8] c"\0A\00", align 1
@.vgz_ppm_path = private unnamed_addr constant [14 x i8] c"vgz_frame.ppm\00", align 1
@.zen_cmd_prefix = private unnamed_addr constant [12 x i8] c"cmd.exe /c \00", align 1

@vgz_fb_ptr = internal global ptr null, align 8
@vgz_fb_w = internal global i64 0, align 8
@vgz_fb_h = internal global i64 0, align 8

define ptr @zen_rt_alloc(i64 %size) {{
  %sz = add i64 %size, 1
  %p = call ptr @VirtualAlloc(ptr null, i64 %sz, i32 12288, i32 4)
  ret ptr %p
}}

define void @zen_rt_free(ptr %p) {{
  %is_null = icmp eq ptr %p, null
  br i1 %is_null, label %done, label %do_free
do_free:
  %r = call i32 @VirtualFree(ptr %p, i64 0, i32 32768)
  br label %done
done:
  ret void
}}

define i64 @zen_rt_exit(i64 %code) {{
  %c32 = trunc i64 %code to i32
  call void @ExitProcess(i32 %c32)
  ret i64 0
}}

define internal void @zen_win_write_stdout(ptr %buf, i64 %len) {{
  %h = call ptr @GetStdHandle(i32 -11)
  %is_null = icmp eq ptr %h, null
  br i1 %is_null, label %done, label %do_write
do_write:
  %written = alloca i32, align 4
  %len32 = trunc i64 %len to i32
  %ok = call i32 @WriteFile(ptr %h, ptr %buf, i32 %len32, ptr %written, ptr null)
  br label %done
done:
  ret void
}}

define void @zen_rt_print_str(ptr %s) {{
  %len = call i64 @zen_rt_strlen(ptr %s)
  call void @zen_win_write_stdout(ptr %s, i64 %len)
  call void @zen_win_write_stdout(ptr @.nl, i64 1)
  ret void
}}

define void @zen_rt_print_i64(i64 %n) {{
entry:
  %buf = alloca [32 x i8], align 1
  %pos = alloca i64, align 8
  %cur = alloca i64, align 8
  %neg = alloca i1, align 1
  %nl_p = getelementptr inbounds i8, ptr %buf, i64 31
  store i8 10, ptr %nl_p, align 1
  store i64 31, ptr %pos, align 8

  %is_zero = icmp eq i64 %n, 0
  br i1 %is_zero, label %emit_zero, label %check_neg

emit_zero:
  %z_p = getelementptr inbounds i8, ptr %buf, i64 30
  store i8 48, ptr %z_p, align 1
  store i64 30, ptr %pos, align 8
  br label %flush

check_neg:
  %is_neg = icmp slt i64 %n, 0
  store i1 %is_neg, ptr %neg, align 1
  %abs_n = sub i64 0, %n
  %start_val = select i1 %is_neg, i64 %abs_n, i64 %n
  store i64 %start_val, ptr %cur, align 8
  br label %digits_loop

digits_loop:
  %v = load i64, ptr %cur, align 8
  %v_zero = icmp eq i64 %v, 0
  br i1 %v_zero, label %maybe_sign, label %emit_digit

emit_digit:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %ascii = add i64 %rem, 48
  %ch = trunc i64 %ascii to i8
  %p_cur = load i64, ptr %pos, align 8
  %p_next = sub i64 %p_cur, 1
  store i64 %p_next, ptr %pos, align 8
  %slot = getelementptr inbounds i8, ptr %buf, i64 %p_next
  store i8 %ch, ptr %slot, align 1
  br label %digits_loop

maybe_sign:
  %was_neg = load i1, ptr %neg, align 1
  br i1 %was_neg, label %emit_minus, label %flush

emit_minus:
  %p_m = load i64, ptr %pos, align 8
  %p_mnext = sub i64 %p_m, 1
  store i64 %p_mnext, ptr %pos, align 8
  %m_slot = getelementptr inbounds i8, ptr %buf, i64 %p_mnext
  store i8 45, ptr %m_slot, align 1
  br label %flush

flush:
  %start_idx = load i64, ptr %pos, align 8
  %out_ptr = getelementptr inbounds i8, ptr %buf, i64 %start_idx
  %out_len = sub i64 32, %start_idx
  call void @zen_win_write_stdout(ptr %out_ptr, i64 %out_len)
  ret void
}}

{common}

define internal i64 @zen_win_scan_cmdline(i64 %target_idx, ptr %out_ptr_slot) {{
entry:
  %cmd = call ptr @GetCommandLineA()
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %done_zero, label %init
done_zero:
  ret i64 0
init:
  %pos = alloca i64, align 8
  %count = alloca i64, align 8
  store i64 0, ptr %pos, align 8
  store i64 0, ptr %count, align 8
  br label %skip_ws
skip_ws:
  %p0 = load i64, ptr %pos, align 8
  %cp0 = getelementptr inbounds i8, ptr %cmd, i64 %p0
  %ch0 = load i8, ptr %cp0, align 1
  %is_end0 = icmp eq i8 %ch0, 0
  br i1 %is_end0, label %finish, label %chk_ws
chk_ws:
  %is_sp = icmp eq i8 %ch0, 32
  %is_tab = icmp eq i8 %ch0, 9
  %is_ws = or i1 %is_sp, %is_tab
  br i1 %is_ws, label %adv_ws, label %start_arg
adv_ws:
  %np0 = add i64 %p0, 1
  store i64 %np0, ptr %pos, align 8
  br label %skip_ws
start_arg:
  %cur_idx = load i64, ptr %count, align 8
  %next_cnt = add i64 %cur_idx, 1
  store i64 %next_cnt, ptr %count, align 8
  %capture = icmp eq i64 %cur_idx, %target_idx
  %start_p = load i64, ptr %pos, align 8
  %in_q = alloca i1, align 1
  store i1 false, ptr %in_q, align 1
  br label %arg_scan
arg_scan:
  %p1 = load i64, ptr %pos, align 8
  %cp1 = getelementptr inbounds i8, ptr %cmd, i64 %p1
  %ch1 = load i8, ptr %cp1, align 1
  %end1 = icmp eq i8 %ch1, 0
  br i1 %end1, label %end_arg, label %chk_q
chk_q:
  %is_q = icmp eq i8 %ch1, 34
  br i1 %is_q, label %toggle_q, label %chk_delim
toggle_q:
  %q0 = load i1, ptr %in_q, align 1
  %q1 = xor i1 %q0, true
  store i1 %q1, ptr %in_q, align 1
  %np1 = add i64 %p1, 1
  store i64 %np1, ptr %pos, align 8
  br label %arg_scan
chk_delim:
  %q_cur = load i1, ptr %in_q, align 1
  br i1 %q_cur, label %step_arg, label %chk_ws2
chk_ws2:
  %sp2 = icmp eq i8 %ch1, 32
  %tab2 = icmp eq i8 %ch1, 9
  %ws2 = or i1 %sp2, %tab2
  br i1 %ws2, label %end_arg, label %step_arg
step_arg:
  %np2 = add i64 %p1, 1
  store i64 %np2, ptr %pos, align 8
  br label %arg_scan
end_arg:
  br i1 %capture, label %copy_arg, label %skip_ws
copy_arg:
  %end_p = load i64, ptr %pos, align 8
  %raw_len = sub i64 %end_p, %start_p
  %alloc_sz = add i64 %raw_len, 1
  %buf = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %finish, label %copy_init
copy_init:
  %si = alloca i64, align 8
  %di = alloca i64, align 8
  store i64 %start_p, ptr %si, align 8
  store i64 0, ptr %di, align 8
  br label %copy_loop
copy_loop:
  %csi = load i64, ptr %si, align 8
  %more = icmp slt i64 %csi, %end_p
  br i1 %more, label %copy_step, label %copy_done
copy_step:
  %scp = getelementptr inbounds i8, ptr %cmd, i64 %csi
  %cb = load i8, ptr %scp, align 1
  %nsi = add i64 %csi, 1
  store i64 %nsi, ptr %si, align 8
  %cq = icmp eq i8 %cb, 34
  br i1 %cq, label %copy_loop, label %store_b
store_b:
  %cdi = load i64, ptr %di, align 8
  %dcp = getelementptr inbounds i8, ptr %buf, i64 %cdi
  store i8 %cb, ptr %dcp, align 1
  %ndi = add i64 %cdi, 1
  store i64 %ndi, ptr %di, align 8
  br label %copy_loop
copy_done:
  %fdi = load i64, ptr %di, align 8
  %zcp = getelementptr inbounds i8, ptr %buf, i64 %fdi
  store i8 0, ptr %zcp, align 1
  %has_slot = icmp ne ptr %out_ptr_slot, null
  br i1 %has_slot, label %write_slot, label %finish
write_slot:
  store ptr %buf, ptr %out_ptr_slot, align 8
  br label %finish
finish:
  %final_cnt = load i64, ptr %count, align 8
  ret i64 %final_cnt
}}

define i64 @zen_rt_argc() {{
  %c = call i64 @zen_win_scan_cmdline(i64 -1, ptr null)
  ret i64 %c
}}

define ptr @zen_rt_argv(i64 %idx) {{
entry:
  %neg = icmp slt i64 %idx, 0
  br i1 %neg, label %empty, label %scan
scan:
  %slot = alloca ptr, align 8
  store ptr @zen_rt_empty_str, ptr %slot, align 8
  %ign = call i64 @zen_win_scan_cmdline(i64 %idx, ptr %slot)
  %res = load ptr, ptr %slot, align 8
  ret ptr %res
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_read_file(ptr %path) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %empty, label %open_f
open_f:
  %hfile = call ptr @CreateFileA(ptr %path, i32 -2147483648, i32 1, ptr null, i32 3, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %empty, label %init_buf
init_buf:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bufp = alloca ptr, align 8
  %nread = alloca i32, align 4
  %b0 = call ptr @zen_rt_alloc(i64 4096)
  %b0null = icmp eq ptr %b0, null
  br i1 %b0null, label %close_empty, label %setup
setup:
  store i64 4096, ptr %cap, align 8
  store i64 0, ptr %len, align 8
  store ptr %b0, ptr %bufp, align 8
  br label %read_check
read_check:
  %ccap = load i64, ptr %cap, align 8
  %clen = load i64, ptr %len, align 8
  %used1 = add i64 %clen, 1025
  %need_grow = icmp sgt i64 %used1, %ccap
  br i1 %need_grow, label %grow, label %do_read
grow:
  %ncap = mul i64 %ccap, 2
  %old = load ptr, ptr %bufp, align 8
  %nbuf = call ptr @zen_rt_alloc(i64 %ncap)
  %nnull = icmp eq ptr %nbuf, null
  br i1 %nnull, label %finish_close, label %copy_init
copy_init:
  %ci = alloca i64, align 8
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %idx = load i64, ptr %ci, align 8
  %cok = icmp slt i64 %idx, %clen
  br i1 %cok, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i8, ptr %old, i64 %idx
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %nbuf, i64 %idx
  store i8 %bv, ptr %dp, align 1
  %nidx = add i64 %idx, 1
  store i64 %nidx, ptr %ci, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %old)
  store ptr %nbuf, ptr %bufp, align 8
  store i64 %ncap, ptr %cap, align 8
  br label %do_read
do_read:
  %cur_cap = load i64, ptr %cap, align 8
  %cur_len = load i64, ptr %len, align 8
  %cur_buf = load ptr, ptr %bufp, align 8
  %max_r = sub i64 %cur_cap, 1
  %avail = sub i64 %max_r, %cur_len
  %avail32 = trunc i64 %avail to i32
  %dst = getelementptr inbounds i8, ptr %cur_buf, i64 %cur_len
  store i32 0, ptr %nread, align 4
  %ok = call i32 @ReadFile(ptr %hfile, ptr %dst, i32 %avail32, ptr %nread, ptr null)
  %is_fail = icmp eq i32 %ok, 0
  br i1 %is_fail, label %finish_close, label %check_n
check_n:
  %nr32 = load i32, ptr %nread, align 4
  %nr = zext i32 %nr32 to i64
  %more = icmp sgt i64 %nr, 0
  br i1 %more, label %adv, label %finish_close
adv:
  %nlen = add i64 %cur_len, %nr
  store i64 %nlen, ptr %len, align 8
  br label %read_check
finish_close:
  %c1 = call i32 @CloseHandle(ptr %hfile)
  %flen = load i64, ptr %len, align 8
  %fbuf = load ptr, ptr %bufp, align 8
  %zp = getelementptr inbounds i8, ptr %fbuf, i64 %flen
  store i8 0, ptr %zp, align 1
  ret ptr %fbuf
close_empty:
  %c2 = call i32 @CloseHandle(ptr %hfile)
  br label %empty
empty:
  ret ptr @zen_rt_empty_str
}}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %open_f
open_f:
  %hfile = call ptr @CreateFileA(ptr %path, i32 1073741824, i32 0, ptr null, i32 2, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %fail, label %check_c
check_c:
  %cnull = icmp eq ptr %content, null
  br i1 %cnull, label %close_ok, label %do_write
do_write:
  %tot = call i64 @zen_rt_strlen(ptr %content)
  %tot32 = trunc i64 %tot to i32
  %written = alloca i32, align 4
  %ok = call i32 @WriteFile(ptr %hfile, ptr %content, i32 %tot32, ptr %written, ptr null)
  %c1 = call i32 @CloseHandle(ptr %hfile)
  %wok = icmp ne i32 %ok, 0
  %res = zext i1 %wok to i64
  ret i64 %res
close_ok:
  %c2 = call i32 @CloseHandle(ptr %hfile)
  ret i64 1
fail:
  ret i64 0
}}

define i64 @zen_rt_file_exists(ptr %path) {{
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %chk
chk:
  %attr = call i32 @GetFileAttributesA(ptr %path)
  %ok = icmp ne i32 %attr, -1
  %res = zext i1 %ok to i64
  ret i64 %res
no:
  ret i64 0
}}

define i64 @zen_rt_run_cmd(ptr %cmd) {{
entry:
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %fail, label %build_cmd
build_cmd:
  %full = call ptr @zen_rt_strcat(ptr @.zen_cmd_prefix, ptr %cmd)
  %si = alloca [104 x i8], align 8
  %pi = alloca [24 x i8], align 8
  %zi = alloca i64, align 8
  store i64 0, ptr %zi, align 8
  br label %z_loop
z_loop:
  %ci = load i64, ptr %zi, align 8
  %zok = icmp slt i64 %ci, 104
  br i1 %zok, label %z_step, label %z_done
z_step:
  %sp = getelementptr inbounds [104 x i8], ptr %si, i64 0, i64 %ci
  store i8 0, ptr %sp, align 1
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %zi, align 8
  br label %z_loop
z_done:
  store i32 104, ptr %si, align 4
  store i64 0, ptr %pi, align 8
  %pi1 = getelementptr inbounds i64, ptr %pi, i64 1
  store i64 0, ptr %pi1, align 8
  %pi2 = getelementptr inbounds i64, ptr %pi, i64 2
  store i64 0, ptr %pi2, align 8
  %created = call i32 @CreateProcessA(ptr null, ptr %full, ptr null, ptr null, i32 0, i32 0, ptr null, ptr null, ptr %si, ptr %pi)
  %ok = icmp ne i32 %created, 0
  br i1 %ok, label %wait_proc, label %fail
wait_proc:
  %hproc = load ptr, ptr %pi, align 8
  %hthr = load ptr, ptr %pi1, align 8
  %w = call i32 @WaitForSingleObject(ptr %hproc, i32 -1)
  %code32 = alloca i32, align 4
  store i32 -1, ptr %code32, align 4
  %got = call i32 @GetExitCodeProcess(ptr %hproc, ptr %code32)
  %c1 = call i32 @CloseHandle(ptr %hthr)
  %c2 = call i32 @CloseHandle(ptr %hproc)
  %res32 = load i32, ptr %code32, align 4
  %res64 = sext i32 %res32 to i64
  ret i64 %res64
fail:
  ret i64 -1
}}

define i64 @vgz_renderizar_ventana() {{
entry:
  %fb = load ptr, ptr @vgz_fb_ptr, align 8
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %write_ppm
write_ppm:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %hdr = alloca [64 x i8], align 1
  %h0 = getelementptr inbounds i8, ptr %hdr, i64 0
  store i8 80, ptr %h0, align 1
  %h1 = getelementptr inbounds i8, ptr %hdr, i64 1
  store i8 54, ptr %h1, align 1
  %h2 = getelementptr inbounds i8, ptr %hdr, i64 2
  store i8 10, ptr %h2, align 1
  %pos1 = call i64 @zen_append_uint(ptr %hdr, i64 3, i64 %fw)
  %sp = getelementptr inbounds i8, ptr %hdr, i64 %pos1
  store i8 32, ptr %sp, align 1
  %pos2_in = add i64 %pos1, 1
  %pos2 = call i64 @zen_append_uint(ptr %hdr, i64 %pos2_in, i64 %fh)
  %nl1 = getelementptr inbounds i8, ptr %hdr, i64 %pos2
  store i8 10, ptr %nl1, align 1
  %p255_0 = add i64 %pos2, 1
  %s2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_0
  store i8 50, ptr %s2, align 1
  %p255_1 = add i64 %pos2, 2
  %s5a = getelementptr inbounds i8, ptr %hdr, i64 %p255_1
  store i8 53, ptr %s5a, align 1
  %p255_2 = add i64 %pos2, 3
  %s5b = getelementptr inbounds i8, ptr %hdr, i64 %p255_2
  store i8 53, ptr %s5b, align 1
  %p255_3 = add i64 %pos2, 4
  %nl2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_3
  store i8 10, ptr %nl2, align 1
  %hdr_len = add i64 %pos2, 5

  %hfile = call ptr @CreateFileA(ptr @.vgz_ppm_path, i32 1073741824, i32 0, ptr null, i32 2, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %done, label %do_write
do_write:
  %written = alloca i32, align 4
  %hdr32 = trunc i64 %hdr_len to i32
  %w1 = call i32 @WriteFile(ptr %hfile, ptr %hdr, i32 %hdr32, ptr %written, ptr null)
  %px = mul i64 %fw, %fh
  %fb_bytes = mul i64 %px, 3
  %fb32 = trunc i64 %fb_bytes to i32
  %w2 = call i32 @WriteFile(ptr %hfile, ptr %fb, i32 %fb32, ptr %written, ptr null)
  %c = call i32 @CloseHandle(ptr %hfile)
  br label %done
done:
  ret i64 1
}}

define i32 @mainCRTStartup() {{
  %rc = call i32 @main()
  call void @ExitProcess(i32 %rc)
  ret i32 %rc
}}

define void @__chkstk() #0 {{
  call void asm sideeffect "ret", ""()
  unreachable
}}

attributes #0 = {{ naked }}
"#,
        common = emit_common_vgz_helpers_ir()
    )
}

// ============================================================================
// Portable no_std Runtime (Android ARM64/ARM32/x64, macOS ARM64/x64, ARM64 Linux, Wasm32)
// Self-contained bump allocator + VGZ framebuffer (ZERO external symbols)
// ============================================================================

fn emit_portable_nostd_rt_ir(triple: &str, is_android: bool, is_32bit: bool) -> String {
    let ptr_align = if is_32bit { 4 } else { 8 };
    let android_extras = if is_android {
        format!(
            r#"
%struct.ANativeWindow_Buffer = type {{ i32, i32, i32, i32, ptr, [6 x i32] }}

declare i32 @ANativeWindow_setBuffersGeometry(ptr, i32, i32, i32)
declare i32 @ANativeWindow_lock(ptr, ptr, ptr)
declare i32 @ANativeWindow_unlockAndPost(ptr)

@zen_android_win = internal global ptr null, align {ptr_align}
@zen_console_buf = internal global [4096 x i8] zeroinitializer, align 1
@zen_console_len = internal global i64 0, align 8

@.zen_and_title = private unnamed_addr constant [12 x i8] c"Zen Android\00", align 1
@.zen_and_hdr = private unnamed_addr constant [17 x i8] c"ZEN LANG ANDROID\00", align 1
@.zen_and_ok = private unnamed_addr constant [29 x i8] c"Programa ejecutado sin error\00", align 1

define internal void @zen_console_append_bytes(ptr %s, i64 %len) {{
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %done, label %init
init:
  %cur0 = load i64, ptr @zen_console_len, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop
loop:
  %ii = load i64, ptr %i, align 8
  %in_s = icmp slt i64 %ii, %len
  %cur = add i64 %cur0, %ii
  %in_buf = icmp slt i64 %cur, 4094
  %ok = and i1 %in_s, %in_buf
  br i1 %ok, label %copy, label %finish
copy:
  %sp = getelementptr inbounds i8, ptr %s, i64 %ii
  %b = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds [4096 x i8], ptr @zen_console_buf, i64 0, i64 %cur
  store i8 %b, ptr %dp, align 1
  %ni = add i64 %ii, 1
  store i64 %ni, ptr %i, align 8
  br label %loop
finish:
  %final_cur = load i64, ptr %i, align 8
  %new_len = add i64 %cur0, %final_cur
  store i64 %new_len, ptr @zen_console_len, align 8
  %zp = getelementptr inbounds [4096 x i8], ptr @zen_console_buf, i64 0, i64 %new_len
  store i8 0, ptr %zp, align 1
  br label %done
done:
  ret void
}}

define internal void @zen_android_present(ptr %win) {{
entry:
  %wbuf = alloca %struct.ANativeWindow_Buffer, align 8
  %sy = alloca i64, align 8
  %sx = alloca i64, align 8
  %wnull = icmp eq ptr %win, null
  br i1 %wnull, label %done, label %check_fb
check_fb:
  %fb0 = load ptr, ptr @vgz_fb_ptr, align {ptr_align}
  %fb_null = icmp eq ptr %fb0, null
  br i1 %fb_null, label %build_console_fb, label %lock_win
build_console_fb:
  %ign_o = call i64 @vgz_abrir_ventana(i64 360, i64 640, ptr @.zen_and_title)
  %ign_r = call i64 @vgz_dibujar_rect(i64 0, i64 0, i64 360, i64 46, i64 16, i64 185, i64 129)
  %ign_h = call i64 @vgz_dibujar_texto(i64 14, i64 16, ptr @.zen_and_hdr, i64 2, i64 11, i64 15, i64 23)
  %clen = load i64, ptr @zen_console_len, align 8
  %has_txt = icmp sgt i64 %clen, 0
  br i1 %has_txt, label %draw_console_txt, label %draw_default_ok
draw_console_txt:
  %ign_t1 = call i64 @vgz_dibujar_texto(i64 14, i64 62, ptr @zen_console_buf, i64 2, i64 226, i64 232, i64 240)
  br label %lock_win
draw_default_ok:
  %ign_t2 = call i64 @vgz_dibujar_texto(i64 14, i64 64, ptr @.zen_and_ok, i64 2, i64 56, i64 189, i64 248)
  br label %lock_win
lock_win:
  %fb = load ptr, ptr @vgz_fb_ptr, align {ptr_align}
  %fb_bad = icmp eq ptr %fb, null
  br i1 %fb_bad, label %done, label %do_geom
do_geom:
  %g_rc = call i32 @ANativeWindow_setBuffersGeometry(ptr %win, i32 0, i32 0, i32 1)
  %l_rc = call i32 @ANativeWindow_lock(ptr %win, ptr %wbuf, ptr null)
  %l_fail = icmp ne i32 %l_rc, 0
  br i1 %l_fail, label %done, label %read_buf
read_buf:
  %pw = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 0
  %ph = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 1
  %ps = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 2
  %pf = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 3
  %pb = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 4
  %w32 = load i32, ptr %pw, align 4
  %h32 = load i32, ptr %ph, align 4
  %s32 = load i32, ptr %ps, align 4
  %fmt = load i32, ptr %pf, align 4
  %bits = load ptr, ptr %pb, align {ptr_align}
  %w = sext i32 %w32 to i64
  %h = sext i32 %h32 to i64
  %stride = sext i32 %s32 to i64
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %ok_w = icmp sgt i64 %w, 0
  %ok_h = icmp sgt i64 %h, 0
  %ok_s = icmp sgt i64 %stride, 0
  %ok_b = icmp ne ptr %bits, null
  %ok_fw = icmp sgt i64 %fw, 0
  %ok_fh = icmp sgt i64 %fh, 0
  %ok1 = and i1 %ok_w, %ok_h
  %ok2 = and i1 %ok_s, %ok_b
  %ok3 = and i1 %ok_fw, %ok_fh
  %ok12 = and i1 %ok1, %ok2
  %ok_all = and i1 %ok12, %ok3
  br i1 %ok_all, label %calc_fit, label %unlock
calc_fit:
  %fw_h = mul i64 %fw, %h
  %fh_w = mul i64 %fh, %w
  %h_lim = icmp sle i64 %fw_h, %fh_w
  %dw_hl = sdiv i64 %fw_h, %fh
  %dh_wl = sdiv i64 %fh_w, %fw
  %dw_raw = select i1 %h_lim, i64 %dw_hl, i64 %w
  %dh_raw = select i1 %h_lim, i64 %h, i64 %dh_wl
  %dw_ok = icmp sgt i64 %dw_raw, 0
  %dh_ok = icmp sgt i64 %dh_raw, 0
  %dw = select i1 %dw_ok, i64 %dw_raw, i64 1
  %dh = select i1 %dh_ok, i64 %dh_raw, i64 1
  %w_rem = sub i64 %w, %dw
  %h_rem = sub i64 %h, %dh
  %dx0 = sdiv i64 %w_rem, 2
  %dy0 = sdiv i64 %h_rem, 2
  %dx1 = add i64 %dx0, %dw
  %dy1 = add i64 %dy0, %dh
  %is_565 = icmp eq i32 %fmt, 4
  store i64 0, ptr %sy, align 8
  br label %y_loop
y_loop:
  %cy = load i64, ptr %sy, align 8
  %y_ok = icmp slt i64 %cy, %h
  br i1 %y_ok, label %y_body, label %unlock
y_body:
  store i64 0, ptr %sx, align 8
  %y_ge = icmp sge i64 %cy, %dy0
  %y_lt = icmp slt i64 %cy, %dy1
  %y_in = and i1 %y_ge, %y_lt
  %cy_off = sub i64 %cy, %dy0
  %fy_num = mul i64 %cy_off, %fh
  %fy = sdiv i64 %fy_num, %dh
  %fy_row = mul i64 %fy, %fw
  %dst_row = mul i64 %cy, %stride
  br label %x_loop
x_loop:
  %cx = load i64, ptr %sx, align 8
  %x_ok = icmp slt i64 %cx, %w
  br i1 %x_ok, label %x_body, label %y_next
x_body:
  %x_ge = icmp sge i64 %cx, %dx0
  %x_lt = icmp slt i64 %cx, %dx1
  %x_in = and i1 %x_ge, %x_lt
  %in_box = and i1 %y_in, %x_in
  br i1 %in_box, label %sample_fb, label %bg_px
sample_fb:
  %cx_off = sub i64 %cx, %dx0
  %fx_num = mul i64 %cx_off, %fw
  %fx = sdiv i64 %fx_num, %dw
  %fidx = add i64 %fy_row, %fx
  %foff = mul i64 %fidx, 3
  %fp0 = getelementptr inbounds i8, ptr %fb, i64 %foff
  %fo1 = add i64 %foff, 1
  %fp1 = getelementptr inbounds i8, ptr %fb, i64 %fo1
  %fo2 = add i64 %foff, 2
  %fp2 = getelementptr inbounds i8, ptr %fb, i64 %fo2
  %r_b = load i8, ptr %fp0, align 1
  %g_b = load i8, ptr %fp1, align 1
  %b_b = load i8, ptr %fp2, align 1
  %r_s = zext i8 %r_b to i32
  %g_s = zext i8 %g_b to i32
  %b_s = zext i8 %b_b to i32
  br label %write_px
bg_px:
  br label %write_px
write_px:
  %pr = phi i32 [ %r_s, %sample_fb ], [ 11, %bg_px ]
  %pg = phi i32 [ %g_s, %sample_fb ], [ 15, %bg_px ]
  %pb_v = phi i32 [ %b_s, %sample_fb ], [ 23, %bg_px ]
  %pidx = add i64 %dst_row, %cx
  br i1 %is_565, label %store_565, label %store_8888
store_8888:
  %g_sh = shl i32 %pg, 8
  %b_sh = shl i32 %pb_v, 16
  %rg = or i32 %pr, %g_sh
  %rgb = or i32 %rg, %b_sh
  %rgba = or i32 %rgb, -16777216
  %dp32 = getelementptr inbounds i32, ptr %bits, i64 %pidx
  store i32 %rgba, ptr %dp32, align 4
  br label %x_next
store_565:
  %r5 = lshr i32 %pr, 3
  %g6 = lshr i32 %pg, 2
  %b5 = lshr i32 %pb_v, 3
  %r5s = shl i32 %r5, 11
  %g6s = shl i32 %g6, 5
  %rg565 = or i32 %r5s, %g6s
  %p565_32 = or i32 %rg565, %b5
  %p565 = trunc i32 %p565_32 to i16
  %dp16 = getelementptr inbounds i16, ptr %bits, i64 %pidx
  store i16 %p565, ptr %dp16, align 2
  br label %x_next
x_next:
  %ncx = add i64 %cx, 1
  store i64 %ncx, ptr %sx, align 8
  br label %x_loop
y_next:
  %ncy = add i64 %cy, 1
  store i64 %ncy, ptr %sy, align 8
  br label %y_loop
unlock:
  %u_rc = call i32 @ANativeWindow_unlockAndPost(ptr %win)
  br label %done
done:
  ret void
}}

define void @zen_android_on_window_created(ptr %activity, ptr %win) {{
  store ptr %win, ptr @zen_android_win, align {ptr_align}
  call void @zen_android_present(ptr %win)
  ret void
}}

define void @zen_android_on_window_redraw(ptr %activity, ptr %win) {{
  store ptr %win, ptr @zen_android_win, align {ptr_align}
  call void @zen_android_present(ptr %win)
  ret void
}}

define void @zen_android_on_window_destroyed(ptr %activity, ptr %win) {{
  store ptr null, ptr @zen_android_win, align {ptr_align}
  ret void
}}
"#,
            ptr_align = ptr_align
        )
    } else {
        String::new()
    };

    let print_impl = if is_android {
        r#"@.zen_nl = private unnamed_addr constant [1 x i8] c"\0A", align 1

define void @zen_rt_print_i64(i64 %n) {
entry:
  store i64 %n, ptr @zen_last_print, align 8
  %buf = alloca [32 x i8], align 1
  %pos = alloca i64, align 8
  %cur = alloca i64, align 8
  %neg = alloca i1, align 1
  %nlp = getelementptr inbounds i8, ptr %buf, i64 31
  store i8 10, ptr %nlp, align 1
  store i64 31, ptr %pos, align 8
  %is_zero = icmp eq i64 %n, 0
  br i1 %is_zero, label %emit_zero, label %check_neg
emit_zero:
  %zp = getelementptr inbounds i8, ptr %buf, i64 30
  store i8 48, ptr %zp, align 1
  store i64 30, ptr %pos, align 8
  br label %flush
check_neg:
  %is_neg = icmp slt i64 %n, 0
  store i1 %is_neg, ptr %neg, align 1
  %abs_n = sub i64 0, %n
  %start_val = select i1 %is_neg, i64 %abs_n, i64 %n
  store i64 %start_val, ptr %cur, align 8
  br label %digits_loop
digits_loop:
  %v = load i64, ptr %cur, align 8
  %v0 = icmp eq i64 %v, 0
  br i1 %v0, label %maybe_sign, label %emit_digit
emit_digit:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %asc = add i64 %rem, 48
  %ch = trunc i64 %asc to i8
  %pc = load i64, ptr %pos, align 8
  %pn = sub i64 %pc, 1
  store i64 %pn, ptr %pos, align 8
  %sl = getelementptr inbounds i8, ptr %buf, i64 %pn
  store i8 %ch, ptr %sl, align 1
  br label %digits_loop
maybe_sign:
  %wn = load i1, ptr %neg, align 1
  br i1 %wn, label %emit_minus, label %flush
emit_minus:
  %pm = load i64, ptr %pos, align 8
  %pmn = sub i64 %pm, 1
  store i64 %pmn, ptr %pos, align 8
  %ms = getelementptr inbounds i8, ptr %buf, i64 %pmn
  store i8 45, ptr %ms, align 1
  br label %flush
flush:
  %si = load i64, ptr %pos, align 8
  %op = getelementptr inbounds i8, ptr %buf, i64 %si
  %ol = sub i64 32, %si
  call void @zen_console_append_bytes(ptr %op, i64 %ol)
  ret void
}

define void @zen_rt_print_str(ptr %s) {
  %len = call i64 @zen_rt_strlen(ptr %s)
  store i64 %len, ptr @zen_last_print, align 8
  call void @zen_console_append_bytes(ptr %s, i64 %len)
  call void @zen_console_append_bytes(ptr @.zen_nl, i64 1)
  ret void
}"#
    } else {
        r#"define void @zen_rt_print_i64(i64 %n) {
  store i64 %n, ptr @zen_last_print, align 8
  ret void
}

define void @zen_rt_print_str(ptr %s) {
  %len = call i64 @zen_rt_strlen(ptr %s)
  store i64 %len, ptr @zen_last_print, align 8
  ret void
}"#
    };

    let render_fn = if is_android {
        format!(
            r#"define i64 @vgz_renderizar_ventana() {{
  %w = load ptr, ptr @zen_android_win, align {ptr_align}
  %has_w = icmp ne ptr %w, null
  br i1 %has_w, label %do_present, label %ret_px
do_present:
  call void @zen_android_present(ptr %w)
  br label %ret_px
ret_px:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %px = mul i64 %fw, %fh
  ret i64 %px
}}"#,
            ptr_align = ptr_align
        )
    } else {
        r#"define i64 @vgz_renderizar_ventana() {
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %px = mul i64 %fw, %fh
  ret i64 %px
}"#
        .to_string()
    };

    format!(
        r#"; Zen Lang Portable no_std Runtime (Bump Pool + VGZ Framebuffer)
target triple = "{triple}"

@zen_heap = internal global [2097152 x i8] zeroinitializer, align 16
@zen_heap_off = internal global i64 0, align 8
@vgz_fb_ptr = internal global ptr null, align {ptr_align}
@vgz_fb_w = internal global i64 0, align 8
@vgz_fb_h = internal global i64 0, align 8
@zen_last_print = internal global i64 0, align 8

define ptr @zen_rt_alloc(i64 %size) {{
entry:
  %cur = load i64, ptr @zen_heap_off, align 8
  %sz_adj = add i64 %size, 15
  %mask = and i64 %sz_adj, -16
  %sz_final = select i1 false, i64 16, i64 %mask
  %min_check = icmp slt i64 %sz_final, 16
  %alloc_sz = select i1 %min_check, i64 16, i64 %sz_final
  %next = add i64 %cur, %alloc_sz
  %oob = icmp sgt i64 %next, 2097152
  br i1 %oob, label %fail, label %ok
fail:
  ret ptr null
ok:
  store i64 %next, ptr @zen_heap_off, align 8
  %p = getelementptr inbounds i8, ptr @zen_heap, i64 %cur
  ret ptr %p
}}

define void @zen_rt_free(ptr %p) {{
  ret void
}}

{common}

{android_extras}

{print_impl}

{render_fn}

define ptr @vgz_obtener_buffer() {{
  %p = load ptr, ptr @vgz_fb_ptr, align {ptr_align}
  ret ptr %p
}}

define ptr @zen_rt_read_file(ptr %path) {{
  ret ptr @zen_rt_empty_str
}}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {{
  ret i64 0
}}

define i64 @zen_rt_file_exists(ptr %path) {{
  ret i64 0
}}

define i64 @zen_rt_argc() {{
  ret i64 0
}}

define ptr @zen_rt_argv(i64 %idx) {{
  ret ptr @zen_rt_empty_str
}}

define i64 @zen_rt_run_cmd(ptr %cmd) {{
  ret i64 -1
}}

define i64 @zen_rt_exit(i64 %code) {{
  ret i64 %code
}}
"#,
        triple = triple,
        ptr_align = ptr_align,
        common = emit_common_vgz_helpers_ir(),
        android_extras = android_extras,
        print_impl = print_impl,
        render_fn = render_fn
    )
}

// ============================================================================
// LLVM 23 IR Emitter (opaque pointers `ptr`, per-module .ll, pure no_std ABI)
// ============================================================================

struct IrCtx {
    strings: Vec<(String, usize, String)>,
    tmp_id: usize,
    lbl_id: usize,
    is_wasm: bool,
    defined_here: HashMap<String, FunctionDecl>,
    all_sigs: HashMap<String, FnSig>,
    all_structs: HashMap<String, Vec<(String, ZenType)>>,
    struct_order: Vec<String>,
    fn_ret_list_elems: HashMap<String, ZenType>,
    var_types: HashMap<String, ZenType>,
    list_elem_types: HashMap<String, ZenType>,
    loop_stack: Vec<(String, String)>,
    entry_allocas: String,
}

impl IrCtx {
    fn next_tmp(&mut self) -> String {
        let id = self.tmp_id;
        self.tmp_id += 1;
        format!("%t{}", id)
    }

    fn alloc_entry(&mut self, llty: &str) -> String {
        let slot = self.next_tmp();
        self.entry_allocas
            .push_str(&format!("  {} = alloca {}\n", slot, llty));
        slot
    }

    fn next_lbl(&mut self, prefix: &str) -> String {
        let id = self.lbl_id;
        self.lbl_id += 1;
        format!("{}_{}", prefix, id)
    }

    fn add_str(&mut self, s: &str) -> (String, usize) {
        let idx = self.strings.len();
        let name = format!("@.str.{}", idx);
        let (escaped, byte_len) = escape_llvm_cstr(s);
        self.strings.push((name.clone(), byte_len, escaped));
        (name, byte_len)
    }

    fn infer_list_elem_type(&self, expr: &Expr) -> Option<ZenType> {
        match expr {
            Expr::ListLit(items, _) => items.first().map(|it| self.infer_expr_type(it)),
            Expr::Var(name, _) => self.list_elem_types.get(name).cloned(),
            Expr::Call { callee, .. } => self.fn_ret_list_elems.get(callee).cloned(),
            _ => None,
        }
    }

    fn resolve_struct_field(
        &self,
        target_ty: &ZenType,
        field: &str,
    ) -> (usize, IrValKind, ZenType) {
        if let ZenType::Struct(sname) = target_ty {
            if let Some(fields) = self.all_structs.get(sname) {
                if let Some((idx, (_, fty))) =
                    fields.iter().enumerate().find(|(_, (n, _))| n == field)
                {
                    return (idx, zen_type_to_ir_kind(fty), fty.clone());
                }
            }
        } else if *target_ty == ZenType::Unknown {
            for sname in &self.struct_order {
                if let Some(fields) = self.all_structs.get(sname) {
                    if let Some((idx, (_, fty))) =
                        fields.iter().enumerate().find(|(_, (n, _))| n == field)
                    {
                        return (idx, zen_type_to_ir_kind(fty), fty.clone());
                    }
                }
            }
        }
        (0, IrValKind::I64, ZenType::Int)
    }

    fn infer_expr_type(&self, expr: &Expr) -> ZenType {
        match expr {
            Expr::Int(_, _) => ZenType::Int,
            Expr::Float(_, _) => ZenType::Float,
            Expr::Bool(_, _) => ZenType::Bool,
            Expr::Str(_, _) => ZenType::Str,
            Expr::ListLit(_, _) => ZenType::List,
            Expr::Alloc { .. } => ZenType::Ptr,
            Expr::Var(name, _) => self.var_types.get(name).cloned().unwrap_or(ZenType::Int),
            Expr::Index { target, .. } => self
                .infer_list_elem_type(target)
                .unwrap_or(ZenType::Unknown),
            Expr::FieldAccess { target, field, .. } => {
                let tty = self.infer_expr_type(target);
                self.resolve_struct_field(&tty, field).2
            }
            Expr::Unary { op, expr, .. } => match op {
                UnaryOp::Not => ZenType::Bool,
                UnaryOp::Neg => self.infer_expr_type(expr),
            },
            Expr::Binary {
                op, left, right, ..
            } => match op {
                BinOp::Eq
                | BinOp::Neq
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => ZenType::Bool,
                BinOp::Add => {
                    let lt = self.infer_expr_type(left);
                    let rt = self.infer_expr_type(right);
                    if lt == ZenType::Str || rt == ZenType::Str {
                        ZenType::Str
                    } else {
                        ZenType::Int
                    }
                }
                _ => ZenType::Int,
            },
            Expr::Call { callee, args, .. } => {
                if self.all_structs.contains_key(callee) {
                    return ZenType::Struct(callee.clone());
                }
                if callee == "sacar_elemento" || callee == "list_pop" {
                    if let Some(elem) = args.first().and_then(|a| self.infer_list_elem_type(a)) {
                        return elem;
                    }
                }
                self.all_sigs
                    .get(callee)
                    .map(|s| s.ret.clone())
                    .unwrap_or(ZenType::Int)
            }
        }
    }
}

fn escape_llvm_cstr(s: &str) -> (String, usize) {
    let mut out = String::new();
    let bytes = s.as_bytes();
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\5C"),
            b'"' => out.push_str("\\22"),
            b'\n' => out.push_str("\\0A"),
            b'\t' => out.push_str("\\09"),
            0x20..=0x7e => out.push(b as char),
            other => out.push_str(&format!("\\{:02X}", other)),
        }
    }
    out.push_str("\\00");
    (out, bytes.len() + 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IrValKind {
    I64,
    Ptr,
}

fn zen_type_to_ir_kind(ty: &ZenType) -> IrValKind {
    match ty {
        ZenType::Str | ZenType::Ptr | ZenType::List | ZenType::Struct(_) => IrValKind::Ptr,
        _ => IrValKind::I64,
    }
}

fn ir_ty_name(kind: IrValKind) -> &'static str {
    if kind == IrValKind::Ptr {
        "ptr"
    } else {
        "i64"
    }
}

fn build_unique_field_struct_map(
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> HashMap<String, String> {
    let mut counts: HashMap<String, Option<String>> = HashMap::new();
    let mut keys: Vec<&String> = all_structs.keys().collect();
    keys.sort();
    for sname in keys {
        if let Some(fields) = all_structs.get(sname) {
            for (fname, _) in fields {
                match counts.get_mut(fname) {
                    None => {
                        counts.insert(fname.clone(), Some(sname.clone()));
                    }
                    Some(slot) => {
                        *slot = None;
                    }
                }
            }
        }
    }
    counts
        .into_iter()
        .filter_map(|(fname, owner)| owner.map(|s| (fname, s)))
        .collect()
}

fn infer_expr_type_strict(
    expr: &Expr,
    var_types: &HashMap<String, ZenType>,
    list_elems: &HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
) -> ZenType {
    match expr {
        Expr::Int(_, _) => ZenType::Int,
        Expr::Float(_, _) => ZenType::Float,
        Expr::Bool(_, _) => ZenType::Bool,
        Expr::Str(_, _) => ZenType::Str,
        Expr::ListLit(_, _) => ZenType::List,
        Expr::Alloc { .. } => ZenType::Ptr,
        Expr::Var(name, _) => var_types.get(name).cloned().unwrap_or(ZenType::Unknown),
        Expr::Index { target, .. } => match target.as_ref() {
            Expr::Var(lname, _) => list_elems.get(lname).cloned().unwrap_or(ZenType::Unknown),
            Expr::Call { callee, .. } => fn_ret_list_elems
                .get(callee)
                .cloned()
                .unwrap_or(ZenType::Unknown),
            _ => ZenType::Unknown,
        },
        Expr::FieldAccess { target, field, .. } => {
            if let ZenType::Struct(sname) = infer_expr_type_strict(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            ) {
                if let Some(fields) = all_structs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        return fty.clone();
                    }
                }
            }
            ZenType::Unknown
        }
        Expr::Unary { op, expr, .. } => match op {
            UnaryOp::Not => ZenType::Bool,
            UnaryOp::Neg => infer_expr_type_strict(
                expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            ),
        },
        Expr::Binary { op, left, right, .. } => match op {
            BinOp::Eq
            | BinOp::Neq
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => ZenType::Bool,
            BinOp::Add => {
                let lt = infer_expr_type_strict(
                    left,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                let rt = infer_expr_type_strict(
                    right,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                if lt == ZenType::Str || rt == ZenType::Str {
                    ZenType::Str
                } else {
                    ZenType::Int
                }
            }
            _ => ZenType::Int,
        },
        Expr::Call { callee, args, .. } => {
            if all_structs.contains_key(callee) {
                return ZenType::Struct(callee.clone());
            }
            if callee == "sacar_elemento" || callee == "list_pop" {
                if let Some(Expr::Var(lname, _)) = args.first() {
                    if let Some(t) = list_elems.get(lname) {
                        return t.clone();
                    }
                }
                return ZenType::Unknown;
            }
            all_sigs
                .get(callee)
                .map(|s| s.ret.clone())
                .unwrap_or(ZenType::Unknown)
        }
    }
}

fn scan_expr_list_hints(
    expr: &Expr,
    var_types: &HashMap<String, ZenType>,
    list_elems: &mut HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
    param_hints: &mut HashMap<(String, usize), Option<ZenType>>,
) {
    match expr {
        Expr::ListLit(items, _) => {
            for it in items {
                scan_expr_list_hints(
                    it,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
        }
        Expr::Index { target, index, .. } => {
            scan_expr_list_hints(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                index,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::FieldAccess { target, field, .. } => {
            if let Expr::Index { target: list_expr, .. } = target.as_ref() {
                if let Expr::Var(lname, _) = list_expr.as_ref() {
                    if !list_elems.contains_key(lname) {
                        if let Some(sname) = unique_fields.get(field) {
                            list_elems.insert(lname.clone(), ZenType::Struct(sname.clone()));
                        }
                    }
                }
            }
            scan_expr_list_hints(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Unary { expr: inner, .. } => {
            scan_expr_list_hints(
                inner,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Binary { left, right, .. } => {
            scan_expr_list_hints(
                left,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                right,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Alloc { size, .. } => {
            scan_expr_list_hints(
                size,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Call { callee, args, .. } => {
            for a in args {
                scan_expr_list_hints(
                    a,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            if callee == "agregar_elemento" || callee == "list_push" {
                if let (Some(Expr::Var(lname, _)), Some(val_expr)) = (args.first(), args.get(1)) {
                    let ety = infer_expr_type_strict(
                        val_expr,
                        var_types,
                        list_elems,
                        fn_ret_list_elems,
                        all_structs,
                        all_sigs,
                    );
                    if ety != ZenType::Unknown {
                        list_elems.entry(lname.clone()).or_insert(ety);
                    }
                }
            } else if all_sigs.contains_key(callee) {
                for (idx, a) in args.iter().enumerate() {
                    if let Expr::Var(lname, _) = a {
                        if let Some(ety) = list_elems.get(lname) {
                            match param_hints.get_mut(&(callee.clone(), idx)) {
                                None => {
                                    param_hints.insert((callee.clone(), idx), Some(ety.clone()));
                                }
                                Some(Some(prev)) if *prev != *ety => {
                                    param_hints.insert((callee.clone(), idx), None);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn scan_stmts_list_hints(
    stmts: &[Stmt],
    fn_name: Option<&str>,
    var_types: &mut HashMap<String, ZenType>,
    list_elems: &mut HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
    param_hints: &mut HashMap<(String, usize), Option<ZenType>>,
    ret_hints: &mut HashMap<String, Option<ZenType>>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign {
                name, ty, value, ..
            } => {
                if let Some(ZenType::Struct(sname)) = ty {
                    if let Expr::Index { target, .. } = value {
                        if let Expr::Var(lname, _) = target.as_ref() {
                            list_elems
                                .entry(lname.clone())
                                .or_insert_with(|| ZenType::Struct(sname.clone()));
                        }
                    }
                }
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                let inferred = infer_expr_type_strict(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                let final_ty = ty.clone().unwrap_or(inferred);
                if final_ty != ZenType::Unknown {
                    var_types.insert(name.clone(), final_ty);
                }
                let list_elem_from_val = match value {
                    Expr::ListLit(items, _) => items.first().and_then(|it| {
                        let t = infer_expr_type_strict(
                            it,
                            var_types,
                            list_elems,
                            fn_ret_list_elems,
                            all_structs,
                            all_sigs,
                        );
                        if t != ZenType::Unknown {
                            Some(t)
                        } else {
                            None
                        }
                    }),
                    Expr::Var(src, _) => list_elems.get(src).cloned(),
                    Expr::Call { callee, .. } => fn_ret_list_elems.get(callee).cloned(),
                    _ => None,
                };
                if let Some(elem_ty) = list_elem_from_val {
                    list_elems.entry(name.clone()).or_insert(elem_ty);
                }
            }
            Stmt::IndexAssign {
                target,
                index,
                value,
                ..
            } => {
                scan_expr_list_hints(
                    target,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    index,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::FieldAssign {
                target, value, ..
            } => {
                scan_expr_list_hints(
                    target,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::Print { value, .. } | Stmt::ExprStmt { expr: value, .. } => {
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::Return { value: Some(val), .. } => {
                scan_expr_list_hints(
                    val,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                if let Some(fname) = fn_name {
                    let ret_elem = match val {
                        Expr::Var(lname, _) => list_elems.get(lname).cloned(),
                        Expr::Call { callee, .. } => fn_ret_list_elems.get(callee).cloned(),
                        Expr::ListLit(items, _) => items.first().and_then(|it| {
                            let t = infer_expr_type_strict(
                                it,
                                var_types,
                                list_elems,
                                fn_ret_list_elems,
                                all_structs,
                                all_sigs,
                            );
                            if t != ZenType::Unknown {
                                Some(t)
                            } else {
                                None
                            }
                        }),
                        _ => None,
                    };
                    if let Some(ety) = ret_elem {
                        match ret_hints.get_mut(fname) {
                            None => {
                                ret_hints.insert(fname.to_string(), Some(ety));
                            }
                            Some(Some(prev)) if *prev != ety => {
                                ret_hints.insert(fname.to_string(), None);
                            }
                            _ => {}
                        }
                    }
                }
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                scan_expr_list_hints(
                    cond,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_stmts_list_hints(
                    then_body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
                scan_stmts_list_hints(
                    else_body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::While { cond, body, .. } => {
                scan_expr_list_hints(
                    cond,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                ..
            } => {
                scan_expr_list_hints(
                    start,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    end,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                var_types.insert(var.clone(), ZenType::Int);
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::ManualBlock { body, .. } => {
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            _ => {}
        }
    }
}

fn infer_project_list_types(
    programs: &[Program],
    all_sigs: &HashMap<String, FnSig>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> (HashMap<String, ZenType>, HashMap<(String, usize), ZenType>) {
    let unique_fields = build_unique_field_struct_map(all_structs);
    let mut fn_ret_list_elems: HashMap<String, ZenType> = HashMap::new();
    let mut fn_param_list_elems: HashMap<(String, usize), ZenType> = HashMap::new();

    for _ in 0..6 {
        let mut param_hints: HashMap<(String, usize), Option<ZenType>> = HashMap::new();
        let mut ret_hints: HashMap<String, Option<ZenType>> = HashMap::new();
        for prog in programs {
            for f in &prog.functions {
                let mut var_types = HashMap::new();
                let mut list_elems = HashMap::new();
                for (idx, p) in f.params.iter().enumerate() {
                    if let Some(t) = &p.ty {
                        var_types.insert(p.name.clone(), t.clone());
                    }
                    if let Some(elem_ty) = fn_param_list_elems.get(&(f.name.clone(), idx)) {
                        list_elems.insert(p.name.clone(), elem_ty.clone());
                    }
                }
                scan_stmts_list_hints(
                    &f.body,
                    Some(&f.name),
                    &mut var_types,
                    &mut list_elems,
                    &fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    &unique_fields,
                    &mut param_hints,
                    &mut ret_hints,
                );
            }
            let mut top_vars = HashMap::new();
            let mut top_lists = HashMap::new();
            scan_stmts_list_hints(
                &prog.top_stmts,
                None,
                &mut top_vars,
                &mut top_lists,
                &fn_ret_list_elems,
                all_structs,
                all_sigs,
                &unique_fields,
                &mut param_hints,
                &mut ret_hints,
            );
        }
        let mut changed = false;
        for (k, v) in param_hints {
            if let Some(t) = v {
                if !fn_param_list_elems.contains_key(&k) {
                    fn_param_list_elems.insert(k, t);
                    changed = true;
                }
            }
        }
        for (k, v) in ret_hints {
            if let Some(t) = v {
                if !fn_ret_list_elems.contains_key(&k) {
                    fn_ret_list_elems.insert(k, t);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    (fn_ret_list_elems, fn_param_list_elems)
}

fn infer_fn_list_elems(
    f: &FunctionDecl,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    fn_param_list_elems: &HashMap<(String, usize), ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
) -> HashMap<String, ZenType> {
    let mut var_types = HashMap::new();
    let mut list_elems = HashMap::new();
    for (idx, p) in f.params.iter().enumerate() {
        if let Some(t) = &p.ty {
            var_types.insert(p.name.clone(), t.clone());
        }
        if let Some(elem_ty) = fn_param_list_elems.get(&(f.name.clone(), idx)) {
            list_elems.insert(p.name.clone(), elem_ty.clone());
        }
    }
    let mut dummy_param_hints = HashMap::new();
    let mut dummy_ret_hints = HashMap::new();
    scan_stmts_list_hints(
        &f.body,
        Some(&f.name),
        &mut var_types,
        &mut list_elems,
        fn_ret_list_elems,
        all_structs,
        all_sigs,
        unique_fields,
        &mut dummy_param_hints,
        &mut dummy_ret_hints,
    );
    list_elems
}

fn emit_module_ir(
    prog: &Program,
    _info: Option<&CheckedInfo>,
    all_sigs: &HashMap<String, FnSig>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    fn_param_list_elems: &HashMap<(String, usize), ZenType>,
    target: TargetPlatform,
    is_entry: bool,
) -> String {
    let mut defined_here = HashMap::new();
    for f in &prog.functions {
        defined_here.insert(f.name.clone(), f.clone());
    }

    let mut struct_order: Vec<String> = prog.structs.iter().map(|s| s.name.clone()).collect();
    let mut rest_structs: Vec<String> = all_structs
        .keys()
        .filter(|name| !struct_order.contains(*name))
        .cloned()
        .collect();
    rest_structs.sort();
    struct_order.extend(rest_structs);

    let unique_fields = build_unique_field_struct_map(all_structs);

    let mut ctx = IrCtx {
        strings: Vec::new(),
        tmp_id: 0,
        lbl_id: 0,
        is_wasm: target.is_wasm(),
        defined_here,
        all_sigs: all_sigs.clone(),
        all_structs: all_structs.clone(),
        struct_order,
        fn_ret_list_elems: fn_ret_list_elems.clone(),
        var_types: HashMap::new(),
        list_elem_types: HashMap::new(),
        loop_stack: Vec::new(),
        entry_allocas: String::new(),
    };

    let mut body_ir = String::new();

    for f in &prog.functions {
        ctx.var_types.clear();
        ctx.list_elem_types = infer_fn_list_elems(
            f,
            fn_ret_list_elems,
            fn_param_list_elems,
            all_structs,
            all_sigs,
            &unique_fields,
        );
        ctx.loop_stack.clear();
        ctx.entry_allocas.clear();
        let ir_name = if f.name == "main" {
            "zen_user_main".to_string()
        } else {
            sanitize_sym(&f.name)
        };
        let ret_ty = f.return_type.clone().unwrap_or(ZenType::Int);
        let ret_kind = zen_type_to_ir_kind(&ret_ty);
        let ret_ll = ir_ty_name(ret_kind);

        let params_sig: Vec<String> = f
            .params
            .iter()
            .map(|p| {
                let pty = p.ty.clone().unwrap_or(ZenType::Int);
                let ll = ir_ty_name(zen_type_to_ir_kind(&pty));
                format!("{} %arg_{}", ll, sanitize_sym(&p.name))
            })
            .collect();

        let mut fn_body = String::new();
        let mut vars: HashMap<String, (String, IrValKind)> = HashMap::new();
        for p in &f.params {
            let sname = sanitize_sym(&p.name);
            let slot = format!("%slot_{}", sname);
            let pty = p.ty.clone().unwrap_or(ZenType::Int);
            let kind = zen_type_to_ir_kind(&pty);
            let llty = ir_ty_name(kind);
            ctx.entry_allocas
                .push_str(&format!("  {} = alloca {}\n", slot, llty));
            fn_body.push_str(&format!("  store {} %arg_{}, ptr {}\n", llty, sname, slot));
            vars.insert(p.name.clone(), (slot, kind));
            ctx.var_types.insert(p.name.clone(), pty);
        }

        let mut returned = false;
        for stmt in &f.body {
            if emit_stmt(stmt, &mut vars, &mut fn_body, &mut ctx, Some(ret_kind)) {
                returned = true;
                break;
            }
        }
        if !returned {
            if ret_kind == IrValKind::Ptr {
                fn_body.push_str("  ret ptr null\n");
            } else {
                fn_body.push_str("  ret i64 0\n");
            }
        }

        body_ir.push_str(&format!(
            "define {} @{}({}) {{\nentry:\n",
            ret_ll,
            ir_name,
            params_sig.join(", ")
        ));
        body_ir.push_str(&ctx.entry_allocas);
        body_ir.push_str(&fn_body);
        body_ir.push_str("}\n\n");
    }

    if is_entry {
        ctx.var_types.clear();
        ctx.list_elem_types.clear();
        ctx.loop_stack.clear();
        ctx.entry_allocas.clear();
        let entry_fn_name = if ctx.is_wasm { "zen_main" } else { "main" };
        let entry_ret_ty = if ctx.is_wasm { "i64" } else { "i32" };

        let mut fn_body = String::new();
        let mut vars: HashMap<String, (String, IrValKind)> = HashMap::new();
        let mut returned = false;
        for stmt in &prog.top_stmts {
            if emit_stmt(stmt, &mut vars, &mut fn_body, &mut ctx, None) {
                returned = true;
                break;
            }
        }

        if !returned {
            if ctx.defined_here.contains_key("principal") || ctx.all_sigs.contains_key("principal")
            {
                let res = ctx.next_tmp();
                fn_body.push_str(&format!("  {} = call i64 @principal()\n", res));
            } else if ctx.defined_here.contains_key("main") {
                let res = ctx.next_tmp();
                fn_body.push_str(&format!("  {} = call i64 @zen_user_main()\n", res));
            }
            if ctx.is_wasm {
                fn_body.push_str("  ret i64 0\n");
            } else {
                fn_body.push_str("  ret i32 0\n");
            }
        }

        body_ir.push_str(&format!(
            "define {} @{}() {{\nentry:\n",
            entry_ret_ty, entry_fn_name
        ));
        body_ir.push_str(&ctx.entry_allocas);
        body_ir.push_str(&fn_body);
        body_ir.push_str("}\n\n");

        if target.android_abi().is_some() {
            let size_ty = if target == TargetPlatform::AndroidArm32 {
                "i32"
            } else {
                "i64"
            };
            body_ir.push_str(&format!(
                "define void @ANativeActivity_onCreate(ptr %activity, ptr %savedState, {size_ty} %savedStateSize) {{\n\
                 entry:\n\
                   %act_ok = icmp ne ptr %activity, null\n\
                   br i1 %act_ok, label %reg_cb, label %run_main\n\
                 reg_cb:\n\
                   %cb = load ptr, ptr %activity\n\
                   %cb_ok = icmp ne ptr %cb, null\n\
                   br i1 %cb_ok, label %set_cbs, label %run_main\n\
                 set_cbs:\n\
                   %p7 = getelementptr inbounds ptr, ptr %cb, i64 7\n\
                   store ptr @zen_android_on_window_created, ptr %p7\n\
                   %p8 = getelementptr inbounds ptr, ptr %cb, i64 8\n\
                   store ptr @zen_android_on_window_redraw, ptr %p8\n\
                   %p9 = getelementptr inbounds ptr, ptr %cb, i64 9\n\
                   store ptr @zen_android_on_window_redraw, ptr %p9\n\
                   %p10 = getelementptr inbounds ptr, ptr %cb, i64 10\n\
                   store ptr @zen_android_on_window_destroyed, ptr %p10\n\
                   br label %run_main\n\
                 run_main:\n\
                   %rc = call i32 @main()\n\
                   ret void\n\
                 }}\n\n"
            ));
        }
    }

    let mut header = String::new();
    header.push_str(&format!(
        "; Zen Lang LLVM 23 Module (no_std): {}\n; Target Triple: {}\n",
        prog.path,
        target.triple()
    ));
    header.push_str(&format!("target triple = \"{}\"\n\n", target.triple()));

    header.push_str("declare void @zen_rt_print_i64(i64)\n");
    header.push_str("declare void @zen_rt_print_str(ptr)\n");
    header.push_str("declare i64 @zen_rt_strlen(ptr)\n");
    header.push_str("declare ptr @zen_rt_alloc(i64)\n");
    header.push_str("declare void @zen_rt_free(ptr)\n");
    header.push_str("declare i64 @zen_rt_streq(ptr, ptr)\n");
    header.push_str("declare ptr @zen_rt_strcat(ptr, ptr)\n");
    header.push_str("declare i64 @zen_rt_char_at(ptr, i64)\n");
    header.push_str("declare ptr @zen_rt_substr(ptr, i64, i64)\n");
    header.push_str("declare ptr @zen_rt_from_char_code(i64)\n");
    header.push_str("declare ptr @zen_rt_int_to_str(i64)\n");
    header.push_str("declare i64 @zen_rt_parse_int(ptr)\n");
    header.push_str("declare i64 @zen_rt_str_find(ptr, ptr, i64)\n");
    header.push_str("declare ptr @zen_rt_list_new(i64)\n");
    header.push_str("declare i64 @zen_rt_list_len(ptr)\n");
    header.push_str("declare i64 @zen_rt_list_get(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_list_set(ptr, i64, i64)\n");
    header.push_str("declare i64 @zen_rt_list_push(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_list_pop(ptr)\n");
    header.push_str("declare ptr @zen_rt_read_file(ptr)\n");
    header.push_str("declare i64 @zen_rt_write_file(ptr, ptr)\n");
    header.push_str("declare i64 @zen_rt_file_exists(ptr)\n");
    header.push_str("declare i64 @zen_rt_argc()\n");
    header.push_str("declare ptr @zen_rt_argv(i64)\n");
    header.push_str("declare i64 @zen_rt_run_cmd(ptr)\n");
    header.push_str("declare i64 @zen_rt_exit(i64)\n");
    header.push_str("declare i64 @vgz_abrir_ventana(i64, i64, ptr)\n");
    header.push_str("declare i64 @vgz_dibujar_rect(i64, i64, i64, i64, i64, i64, i64)\n");
    header.push_str("declare i64 @vgz_dibujar_texto(i64, i64, ptr, i64, i64, i64, i64)\n");
    header.push_str("declare i64 @vgz_limpiar_ventana(i64, i64, i64)\n");
    header.push_str("declare i64 @vgz_renderizar_ventana()\n");
    if is_entry && target.android_abi().is_some() {
        header.push_str("declare void @zen_android_on_window_created(ptr, ptr)\n");
        header.push_str("declare void @zen_android_on_window_redraw(ptr, ptr)\n");
        header.push_str("declare void @zen_android_on_window_destroyed(ptr, ptr)\n");
    }
    header.push('\n');

    let mut external_names: Vec<String> = ctx
        .all_sigs
        .keys()
        .filter(|name| {
            !ctx.defined_here.contains_key(*name)
                && !is_builtin_intrinsic(name)
                && !ctx.all_structs.contains_key(*name)
        })
        .cloned()
        .collect();
    external_names.sort();
    for ext in external_names {
        if let Some(sig) = ctx.all_sigs.get(&ext) {
            let ptypes: Vec<&str> = sig
                .params
                .iter()
                .map(|t| ir_ty_name(zen_type_to_ir_kind(t)))
                .collect();
            let ret_ll = ir_ty_name(zen_type_to_ir_kind(&sig.ret));
            let sym = if ext == "main" {
                "zen_user_main".to_string()
            } else {
                sanitize_sym(&ext)
            };
            header.push_str(&format!(
                "declare {} @{}({})\n",
                ret_ll,
                sym,
                ptypes.join(", ")
            ));
        }
    }
    header.push('\n');

    for (name, len, escaped) in &ctx.strings {
        header.push_str(&format!(
            "{} = private unnamed_addr constant [{} x i8] c\"{}\", align 1\n",
            name, len, escaped
        ));
    }
    header.push('\n');

    format!("{}{}", header, body_ir)
}

fn is_builtin_intrinsic(name: &str) -> bool {
    matches!(
        name,
        "crear_escena"
            | "spawn_cube"
            | "paso_fisica"
            | "check_aabb"
            | "abrir_ventana"
            | "open_window"
            | "dibujar_rect"
            | "draw_rect"
            | "dibujar_texto"
            | "draw_text"
            | "limpiar_ventana"
            | "clear_window"
            | "renderizar_ventana"
            | "render_window"
            | "shader_basico"
            | "conectar_servidor"
            | "longitud"
            | "len"
            | "agregar_elemento"
            | "list_push"
            | "sacar_elemento"
            | "list_pop"
            | "leer_archivo"
            | "read_file"
            | "escribir_archivo"
            | "write_file"
            | "existe_archivo"
            | "file_exists"
            | "caracter_en"
            | "char_at"
            | "longitud_cadena"
            | "string_len"
            | "subcadena"
            | "substring"
            | "codigo_a_cadena"
            | "from_char_code"
            | "entero_a_cadena"
            | "int_to_str"
            | "convertir_entero"
            | "parse_int"
            | "buscar_cadena"
            | "str_find"
            | "cantidad_args"
            | "argc"
            | "obtener_arg"
            | "argv"
            | "ejecutar_comando"
            | "run_command"
            | "salir"
            | "exit_process"
    )
}

fn sanitize_sym(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "sym".to_string()
    } else {
        out
    }
}

fn coerce_val(
    reg: &str,
    from: IrValKind,
    to: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if from == to {
        return reg.to_string();
    }
    let tmp = ctx.next_tmp();
    match (from, to) {
        (IrValKind::Ptr, IrValKind::I64) => {
            out.push_str(&format!("  {} = ptrtoint ptr {} to i64\n", tmp, reg));
        }
        (IrValKind::I64, IrValKind::Ptr) => {
            out.push_str(&format!("  {} = inttoptr i64 {} to ptr\n", tmp, reg));
        }
        _ => return reg.to_string(),
    }
    tmp
}

fn emit_stmt(
    stmt: &Stmt,
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
    fn_ret_kind: Option<IrValKind>,
) -> bool {
    match stmt {
        Stmt::LanguageSwitch { .. }
        | Stmt::PlatformDirective { .. }
        | Stmt::RegisterDirective { .. }
        | Stmt::MemorySwitch { .. } => false,
        Stmt::ManualBlock { body, .. } => {
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    return true;
                }
            }
            false
        }
        Stmt::Assign {
            name, ty, value, ..
        } => {
            let inferred_raw = ctx.infer_expr_type(value);
            if let Some(elem_ty) = ctx.infer_list_elem_type(value) {
                if elem_ty != ZenType::Unknown {
                    ctx.list_elem_types.insert(name.clone(), elem_ty);
                }
            }
            let final_ty = if let Some(explicit) = ty {
                explicit.clone()
            } else if inferred_raw == ZenType::Unknown {
                ctx.var_types.get(name).cloned().unwrap_or(ZenType::Int)
            } else {
                inferred_raw
            };
            ctx.var_types.insert(name.clone(), final_ty.clone());
            let (raw_reg, raw_kind) = emit_expr(value, vars, out, ctx);
            let kind = zen_type_to_ir_kind(&final_ty);
            let val_reg = coerce_val(&raw_reg, raw_kind, kind, out, ctx);
            let llty = ir_ty_name(kind);
            let slot = if let Some((existing_slot, existing_kind)) = vars.get(name) {
                if *existing_kind == kind {
                    existing_slot.clone()
                } else {
                    let s = ctx.alloc_entry(llty);
                    vars.insert(name.clone(), (s.clone(), kind));
                    s
                }
            } else {
                let s = ctx.alloc_entry(llty);
                vars.insert(name.clone(), (s.clone(), kind));
                s
            };
            out.push_str(&format!("  store {} {}, ptr {}\n", llty, val_reg, slot));
            false
        }
        Stmt::IndexAssign {
            target,
            index,
            value,
            ..
        } => {
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let (i_raw, i_kind) = emit_expr(index, vars, out, ctx);
            let i_reg = coerce_val(&i_raw, i_kind, IrValKind::I64, out, ctx);
            let (v_raw, v_kind) = emit_expr(value, vars, out, ctx);
            let v_reg = coerce_val(&v_raw, v_kind, IrValKind::I64, out, ctx);
            if t_kind == IrValKind::Ptr {
                let ign = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_set(ptr {}, i64 {}, i64 {})\n",
                    ign, t_reg, i_reg, v_reg
                ));
            }
            false
        }
        Stmt::FieldAssign {
            target,
            field,
            value,
            ..
        } => {
            let target_ty = ctx.infer_expr_type(target);
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let t_ptr = coerce_val(&t_reg, t_kind, IrValKind::Ptr, out, ctx);
            let (v_raw, v_kind) = emit_expr(value, vars, out, ctx);
            let (field_idx, field_kind, _) = ctx.resolve_struct_field(&target_ty, field);
            let coerced_v = coerce_val(&v_raw, v_kind, field_kind, out, ctx);
            let f_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
                f_ptr, t_ptr, field_idx
            ));
            out.push_str(&format!(
                "  store {} {}, ptr {}\n",
                ir_ty_name(field_kind),
                coerced_v,
                f_ptr
            ));
            false
        }
        Stmt::Print { value, .. } => {
            let val_ty = ctx.infer_expr_type(value);
            let (reg, kind) = emit_expr(value, vars, out, ctx);
            if kind == IrValKind::Ptr && val_ty == ZenType::Str {
                out.push_str(&format!("  call void @zen_rt_print_str(ptr {})\n", reg));
            } else if kind == IrValKind::Ptr && val_ty == ZenType::List {
                let len_reg = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                    len_reg, reg
                ));
                out.push_str(&format!("  call void @zen_rt_print_i64(i64 {})\n", len_reg));
            } else {
                let ireg = coerce_val(&reg, kind, IrValKind::I64, out, ctx);
                out.push_str(&format!("  call void @zen_rt_print_i64(i64 {})\n", ireg));
            }
            false
        }
        Stmt::Return { value, .. } => {
            match fn_ret_kind {
                None => {
                    // Entry main() -> i32/i64
                    let ret_ty = if ctx.is_wasm { "i64" } else { "i32" };
                    if let Some(expr) = value {
                        let (r, k) = emit_expr(expr, vars, out, ctx);
                        let ir = coerce_val(&r, k, IrValKind::I64, out, ctx);
                        if ctx.is_wasm {
                            out.push_str(&format!("  ret i64 {}\n", ir));
                        } else {
                            let tr = ctx.next_tmp();
                            out.push_str(&format!("  {} = trunc i64 {} to i32\n", tr, ir));
                            out.push_str(&format!("  ret i32 {}\n", tr));
                        }
                    } else {
                        out.push_str(&format!("  ret {} 0\n", ret_ty));
                    }
                }
                Some(expected_kind) => {
                    let ll_ret = ir_ty_name(expected_kind);
                    if let Some(expr) = value {
                        let (r, k) = emit_expr(expr, vars, out, ctx);
                        let final_r = coerce_val(&r, k, expected_kind, out, ctx);
                        out.push_str(&format!("  ret {} {}\n", ll_ret, final_r));
                    } else if expected_kind == IrValKind::Ptr {
                        out.push_str("  ret ptr null\n");
                    } else {
                        out.push_str("  ret i64 0\n");
                    }
                }
            }
            true
        }
        Stmt::Break { .. } => {
            if let Some((_, break_lbl)) = ctx.loop_stack.last().cloned() {
                out.push_str(&format!("  br label %{}\n", break_lbl));
                true
            } else {
                false
            }
        }
        Stmt::Continue { .. } => {
            if let Some((cont_lbl, _)) = ctx.loop_stack.last().cloned() {
                out.push_str(&format!("  br label %{}\n", cont_lbl));
                true
            } else {
                false
            }
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            let (creg, ckind) = emit_expr(cond, vars, out, ctx);
            let ci = coerce_val(&creg, ckind, IrValKind::I64, out, ctx);
            let cmp = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", cmp, ci));

            if else_body.is_empty() {
                let l_then = ctx.next_lbl("then");
                let l_end = ctx.next_lbl("endif");
                out.push_str(&format!(
                    "  br i1 {}, label %{}, label %{}\n",
                    cmp, l_then, l_end
                ));
                out.push_str(&format!("{}:\n", l_then));
                let mut then_ret = false;
                for s in then_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        then_ret = true;
                        break;
                    }
                }
                if !then_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }
                out.push_str(&format!("{}:\n", l_end));
            } else {
                let l_then = ctx.next_lbl("then");
                let l_else = ctx.next_lbl("else");
                let l_end = ctx.next_lbl("endif");
                out.push_str(&format!(
                    "  br i1 {}, label %{}, label %{}\n",
                    cmp, l_then, l_else
                ));
                out.push_str(&format!("{}:\n", l_then));
                let mut then_ret = false;
                for s in then_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        then_ret = true;
                        break;
                    }
                }
                if !then_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }

                out.push_str(&format!("{}:\n", l_else));
                let mut else_ret = false;
                for s in else_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        else_ret = true;
                        break;
                    }
                }
                if !else_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }

                if then_ret && else_ret {
                    return true;
                }
                out.push_str(&format!("{}:\n", l_end));
            }
            false
        }
        Stmt::While { cond, body, .. } => {
            let l_cond = ctx.next_lbl("while_cond");
            let l_body = ctx.next_lbl("while_body");
            let l_end = ctx.next_lbl("while_end");

            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let (creg, ckind) = emit_expr(cond, vars, out, ctx);
            let ci = coerce_val(&creg, ckind, IrValKind::I64, out, ctx);
            let cmp = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", cmp, ci));
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                cmp, l_body, l_end
            ));

            out.push_str(&format!("{}:\n", l_body));
            ctx.loop_stack.push((l_cond.clone(), l_end.clone()));
            let mut body_ret = false;
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    body_ret = true;
                    break;
                }
            }
            ctx.loop_stack.pop();
            if !body_ret {
                out.push_str(&format!("  br label %{}\n", l_cond));
            }
            out.push_str(&format!("{}:\n", l_end));
            false
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            let (s_reg_raw, s_kind) = emit_expr(start, vars, out, ctx);
            let s_reg = coerce_val(&s_reg_raw, s_kind, IrValKind::I64, out, ctx);
            let (e_reg_raw, e_kind) = emit_expr(end, vars, out, ctx);
            let e_reg = coerce_val(&e_reg_raw, e_kind, IrValKind::I64, out, ctx);

            ctx.var_types.insert(var.clone(), ZenType::Int);
            let slot = if let Some((existing_slot, IrValKind::I64)) = vars.get(var) {
                existing_slot.clone()
            } else {
                let s = ctx.alloc_entry("i64");
                vars.insert(var.clone(), (s.clone(), IrValKind::I64));
                s
            };
            out.push_str(&format!("  store i64 {}, ptr {}\n", s_reg, slot));

            let l_cond = ctx.next_lbl("for_cond");
            let l_body = ctx.next_lbl("for_body");
            let l_step = ctx.next_lbl("for_step");
            let l_end = ctx.next_lbl("for_end");

            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let cur = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur, slot));
            let cmp = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp slt i64 {}, {}\n", cmp, cur, e_reg));
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                cmp, l_body, l_end
            ));

            out.push_str(&format!("{}:\n", l_body));
            ctx.loop_stack.push((l_step.clone(), l_end.clone()));
            let mut body_ret = false;
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    body_ret = true;
                    break;
                }
            }
            ctx.loop_stack.pop();
            if !body_ret {
                out.push_str(&format!("  br label %{}\n", l_step));
            }

            out.push_str(&format!("{}:\n", l_step));
            let cur2 = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur2, slot));
            let next_v = ctx.next_tmp();
            out.push_str(&format!("  {} = add i64 {}, 1\n", next_v, cur2));
            out.push_str(&format!("  store i64 {}, ptr {}\n", next_v, slot));
            out.push_str(&format!("  br label %{}\n", l_cond));

            out.push_str(&format!("{}:\n", l_end));
            false
        }
        Stmt::Free { target, .. } => {
            let (reg, kind) = emit_expr(target, vars, out, ctx);
            if kind == IrValKind::Ptr {
                out.push_str(&format!("  call void @zen_rt_free(ptr {})\n", reg));
            }
            false
        }
        Stmt::ExprStmt { expr, .. } => {
            emit_expr(expr, vars, out, ctx);
            false
        }
    }
}

fn emit_expr(
    expr: &Expr,
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    match expr {
        Expr::Int(v, _) => (v.to_string(), IrValKind::I64),
        Expr::Float(v, _) => ((*v as i64).to_string(), IrValKind::I64),
        Expr::Bool(b, _) => (if *b { "1" } else { "0" }.to_string(), IrValKind::I64),
        Expr::Str(s, _) => {
            let (name, _) = ctx.add_str(s);
            (name, IrValKind::Ptr)
        }
        Expr::Var(name, _) => {
            if let Some((slot, kind)) = vars.get(name).cloned() {
                let reg = ctx.next_tmp();
                let llty = ir_ty_name(kind);
                out.push_str(&format!("  {} = load {}, ptr {}\n", reg, llty, slot));
                (reg, kind)
            } else {
                ("0".to_string(), IrValKind::I64)
            }
        }
        Expr::ListLit(items, _) => {
            let init_cap = items.len().max(8) as i64;
            let list_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_list_new(i64 {})\n",
                list_ptr, init_cap
            ));
            for item in items {
                let (val_reg, kind) = emit_expr(item, vars, out, ctx);
                let val_i64 = coerce_val(&val_reg, kind, IrValKind::I64, out, ctx);
                let ign = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_push(ptr {}, i64 {})\n",
                    ign, list_ptr, val_i64
                ));
            }
            (list_ptr, IrValKind::Ptr)
        }
        Expr::Index { target, index, .. } => {
            let elem_ty = ctx.infer_expr_type(expr);
            let elem_kind = zen_type_to_ir_kind(&elem_ty);
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let (i_reg_raw, i_kind) = emit_expr(index, vars, out, ctx);
            let i_reg = coerce_val(&i_reg_raw, i_kind, IrValKind::I64, out, ctx);
            if t_kind != IrValKind::Ptr {
                return ("0".to_string(), IrValKind::I64);
            }
            let loaded = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_list_get(ptr {}, i64 {})\n",
                loaded, t_reg, i_reg
            ));
            let coerced = coerce_val(&loaded, IrValKind::I64, elem_kind, out, ctx);
            (coerced, elem_kind)
        }
        Expr::FieldAccess { target, field, .. } => {
            let target_ty = ctx.infer_expr_type(target);
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let t_ptr = coerce_val(&t_reg, t_kind, IrValKind::Ptr, out, ctx);
            let (field_idx, field_kind, _) = ctx.resolve_struct_field(&target_ty, field);
            let f_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
                f_ptr, t_ptr, field_idx
            ));
            let llty = ir_ty_name(field_kind);
            let loaded = ctx.next_tmp();
            out.push_str(&format!("  {} = load {}, ptr {}\n", loaded, llty, f_ptr));
            (loaded, field_kind)
        }
        Expr::Alloc { size, .. } => {
            let (sz_raw, sz_kind) = emit_expr(size, vars, out, ctx);
            let sz = coerce_val(&sz_raw, sz_kind, IrValKind::I64, out, ctx);
            let reg = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_alloc(i64 {})\n", reg, sz));
            (reg, IrValKind::Ptr)
        }
        Expr::Unary { op, expr, .. } => {
            let (r_raw, rk) = emit_expr(expr, vars, out, ctx);
            let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
            let tmp = ctx.next_tmp();
            match op {
                UnaryOp::Neg => out.push_str(&format!("  {} = sub i64 0, {}\n", tmp, r)),
                UnaryOp::Not => {
                    let cmp = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp eq i64 {}, 0\n", cmp, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                }
            }
            (tmp, IrValKind::I64)
        }
        Expr::Binary {
            op, left, right, ..
        } => {
            if matches!(op, BinOp::And | BinOp::Or) {
                let sc_slot = ctx.alloc_entry("i64");
                let (l_raw, lk) = emit_expr(left, vars, out, ctx);
                let l = coerce_val(&l_raw, lk, IrValKind::I64, out, ctx);
                let lb = ctx.next_tmp();
                out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", lb, l));

                if *op == BinOp::And {
                    let l_rhs = ctx.next_lbl("and_rhs");
                    let l_false = ctx.next_lbl("and_false");
                    let l_end = ctx.next_lbl("and_end");
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        lb, l_rhs, l_false
                    ));
                    out.push_str(&format!("{}:\n", l_false));
                    out.push_str(&format!("  store i64 0, ptr {}\n", sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_rhs));
                    let (r_raw, rk) = emit_expr(right, vars, out, ctx);
                    let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
                    let rb = ctx.next_tmp();
                    let rz = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", rb, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", rz, rb));
                    out.push_str(&format!("  store i64 {}, ptr {}\n", rz, sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_end));
                } else {
                    let l_true = ctx.next_lbl("or_true");
                    let l_rhs = ctx.next_lbl("or_rhs");
                    let l_end = ctx.next_lbl("or_end");
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        lb, l_true, l_rhs
                    ));
                    out.push_str(&format!("{}:\n", l_true));
                    out.push_str(&format!("  store i64 1, ptr {}\n", sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_rhs));
                    let (r_raw, rk) = emit_expr(right, vars, out, ctx);
                    let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
                    let rb = ctx.next_tmp();
                    let rz = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", rb, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", rz, rb));
                    out.push_str(&format!("  store i64 {}, ptr {}\n", rz, sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_end));
                }

                let res = ctx.next_tmp();
                out.push_str(&format!("  {} = load i64, ptr {}\n", res, sc_slot));
                return (res, IrValKind::I64);
            }

            let lt = ctx.infer_expr_type(left);
            let rt = ctx.infer_expr_type(right);
            let (l_raw, lk) = emit_expr(left, vars, out, ctx);
            let (r_raw, rk) = emit_expr(right, vars, out, ctx);

            if *op == BinOp::Add
                && (lt == ZenType::Str
                    || rt == ZenType::Str
                    || lk == IrValKind::Ptr
                    || rk == IrValKind::Ptr)
            {
                let ls = if lk == IrValKind::Ptr {
                    if lt == ZenType::List {
                        let lreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                            lreg, l_raw
                        ));
                        let sreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                            sreg, lreg
                        ));
                        sreg
                    } else {
                        l_raw
                    }
                } else if lt == ZenType::Str {
                    coerce_val(&l_raw, lk, IrValKind::Ptr, out, ctx)
                } else {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                        sreg, l_raw
                    ));
                    sreg
                };

                let rs = if rk == IrValKind::Ptr {
                    if rt == ZenType::List {
                        let lreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                            lreg, r_raw
                        ));
                        let sreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                            sreg, lreg
                        ));
                        sreg
                    } else {
                        r_raw
                    }
                } else if rt == ZenType::Str {
                    coerce_val(&r_raw, rk, IrValKind::Ptr, out, ctx)
                } else {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                        sreg, r_raw
                    ));
                    sreg
                };

                let cat = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call ptr @zen_rt_strcat(ptr {}, ptr {})\n",
                    cat, ls, rs
                ));
                return (cat, IrValKind::Ptr);
            }

            if matches!(op, BinOp::Eq | BinOp::Neq) && (lt == ZenType::Str || rt == ZenType::Str) {
                let ls = coerce_val(&l_raw, lk, IrValKind::Ptr, out, ctx);
                let rs = coerce_val(&r_raw, rk, IrValKind::Ptr, out, ctx);
                let eq = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_streq(ptr {}, ptr {})\n",
                    eq, ls, rs
                ));
                if *op == BinOp::Eq {
                    return (eq, IrValKind::I64);
                } else {
                    let cmp = ctx.next_tmp();
                    let neq = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp eq i64 {}, 0\n", cmp, eq));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", neq, cmp));
                    return (neq, IrValKind::I64);
                }
            }

            let l = coerce_val(&l_raw, lk, IrValKind::I64, out, ctx);
            let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
            let tmp = ctx.next_tmp();
            match op {
                BinOp::Add => out.push_str(&format!("  {} = add i64 {}, {}\n", tmp, l, r)),
                BinOp::Sub => out.push_str(&format!("  {} = sub i64 {}, {}\n", tmp, l, r)),
                BinOp::Mul => out.push_str(&format!("  {} = mul i64 {}, {}\n", tmp, l, r)),
                BinOp::Div => out.push_str(&format!("  {} = sdiv i64 {}, {}\n", tmp, l, r)),
                BinOp::Mod => out.push_str(&format!("  {} = srem i64 {}, {}\n", tmp, l, r)),
                BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let pred = match op {
                        BinOp::Eq => "eq",
                        BinOp::Neq => "ne",
                        BinOp::Lt => "slt",
                        BinOp::Le => "sle",
                        BinOp::Gt => "sgt",
                        BinOp::Ge => "sge",
                        _ => unreachable!(),
                    };
                    let cmp = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp {} i64 {}, {}\n", cmp, pred, l, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                }
                BinOp::And | BinOp::Or => unreachable!(),
            }
            (tmp, IrValKind::I64)
        }
        Expr::Call { callee, args, .. } => {
            // 1. Struct instantiation: NombreStruct(arg0, arg1, ...)
            if let Some(fields) = ctx.all_structs.get(callee).cloned() {
                let mut eval_args = Vec::with_capacity(args.len());
                for a in args {
                    eval_args.push(emit_expr(a, vars, out, ctx));
                }
                let n_slots = fields.len().max(1);
                let byte_size = (n_slots * 8) as i64;
                let obj_ptr = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call ptr @zen_rt_alloc(i64 {})\n",
                    obj_ptr, byte_size
                ));
                for (idx, (_, fty)) in fields.iter().enumerate() {
                    let target_kind = zen_type_to_ir_kind(fty);
                    let (val_reg, val_kind) = eval_args
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| ("0".to_string(), IrValKind::I64));
                    let coerced = coerce_val(&val_reg, val_kind, target_kind, out, ctx);
                    let slot_ptr = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
                        slot_ptr, obj_ptr, idx
                    ));
                    out.push_str(&format!(
                        "  store {} {}, ptr {}\n",
                        ir_ty_name(target_kind),
                        coerced,
                        slot_ptr
                    ));
                }
                return (obj_ptr, IrValKind::Ptr);
            }

            // 2. Builtin len / longitud
            if callee == "longitud" || callee == "len" {
                if let Some(arg0) = args.first() {
                    let arg_ty = ctx.infer_expr_type(arg0);
                    let (r0, k0) = emit_expr(arg0, vars, out, ctx);
                    let p0 = coerce_val(&r0, k0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    if arg_ty == ZenType::Str {
                        out.push_str(&format!(
                            "  {} = call i64 @zen_rt_strlen(ptr {})\n",
                            res, p0
                        ));
                    } else {
                        out.push_str(&format!(
                            "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                            res, p0
                        ));
                    }
                    return (res, IrValKind::I64);
                }
                return ("0".to_string(), IrValKind::I64);
            }

            let mut arg_regs = Vec::new();
            for a in args {
                arg_regs.push(emit_expr(a, vars, out, ctx));
            }

            // 3. Self-hosting List, Text, File, CLI & Process intrinsics
            fn arg_as(
                arg_regs: &[(String, IrValKind)],
                idx: usize,
                to: IrValKind,
                out: &mut String,
                ctx: &mut IrCtx,
            ) -> String {
                if let Some((r, k)) = arg_regs.get(idx) {
                    coerce_val(r, *k, to, out, ctx)
                } else if to == IrValKind::Ptr {
                    "null".to_string()
                } else {
                    "0".to_string()
                }
            }

            match callee.as_str() {
                "agregar_elemento" | "list_push" => {
                    if let (Some(Expr::Var(lname, _)), Some(val_expr)) = (args.first(), args.get(1))
                    {
                        let ety = ctx.infer_expr_type(val_expr);
                        if ety != ZenType::Unknown {
                            ctx.list_elem_types.insert(lname.clone(), ety);
                        }
                    }
                    let lp = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let val = arg_as(&arg_regs, 1, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_list_push(ptr {}, i64 {})\n",
                        res, lp, val
                    ));
                    return (res, IrValKind::I64);
                }
                "sacar_elemento" | "list_pop" => {
                    let elem_ty = ctx.infer_expr_type(expr);
                    let elem_kind = zen_type_to_ir_kind(&elem_ty);
                    let lp = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_list_pop(ptr {})\n",
                        res, lp
                    ));
                    let coerced = coerce_val(&res, IrValKind::I64, elem_kind, out, ctx);
                    return (coerced, elem_kind);
                }
                "leer_archivo" | "read_file" => {
                    let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_read_file(ptr {})\n",
                        res, p
                    ));
                    return (res, IrValKind::Ptr);
                }
                "escribir_archivo" | "write_file" => {
                    let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let c = arg_as(&arg_regs, 1, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_write_file(ptr {}, ptr {})\n",
                        res, p, c
                    ));
                    return (res, IrValKind::I64);
                }
                "existe_archivo" | "file_exists" => {
                    let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_file_exists(ptr {})\n",
                        res, p
                    ));
                    return (res, IrValKind::I64);
                }
                "caracter_en" | "char_at" => {
                    let s = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let idx = arg_as(&arg_regs, 1, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_char_at(ptr {}, i64 {})\n",
                        res, s, idx
                    ));
                    return (res, IrValKind::I64);
                }
                "longitud_cadena" | "string_len" => {
                    let s = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!("  {} = call i64 @zen_rt_strlen(ptr {})\n", res, s));
                    return (res, IrValKind::I64);
                }
                "subcadena" | "substring" => {
                    let s = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let st = arg_as(&arg_regs, 1, IrValKind::I64, out, ctx);
                    let en = arg_as(&arg_regs, 2, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_substr(ptr {}, i64 {}, i64 {})\n",
                        res, s, st, en
                    ));
                    return (res, IrValKind::Ptr);
                }
                "codigo_a_cadena" | "from_char_code" => {
                    let code = arg_as(&arg_regs, 0, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_from_char_code(i64 {})\n",
                        res, code
                    ));
                    return (res, IrValKind::Ptr);
                }
                "entero_a_cadena" | "int_to_str" => {
                    let n = arg_as(&arg_regs, 0, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                        res, n
                    ));
                    return (res, IrValKind::Ptr);
                }
                "convertir_entero" | "parse_int" => {
                    let s = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_parse_int(ptr {})\n",
                        res, s
                    ));
                    return (res, IrValKind::I64);
                }
                "buscar_cadena" | "str_find" => {
                    let hay = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let needle = arg_as(&arg_regs, 1, IrValKind::Ptr, out, ctx);
                    let st = arg_as(&arg_regs, 2, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_str_find(ptr {}, ptr {}, i64 {})\n",
                        res, hay, needle, st
                    ));
                    return (res, IrValKind::I64);
                }
                "cantidad_args" | "argc" => {
                    let res = ctx.next_tmp();
                    out.push_str(&format!("  {} = call i64 @zen_rt_argc()\n", res));
                    return (res, IrValKind::I64);
                }
                "obtener_arg" | "argv" => {
                    let idx = arg_as(&arg_regs, 0, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!("  {} = call ptr @zen_rt_argv(i64 {})\n", res, idx));
                    return (res, IrValKind::Ptr);
                }
                "ejecutar_comando" | "run_command" => {
                    let cmd = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_run_cmd(ptr {})\n",
                        res, cmd
                    ));
                    return (res, IrValKind::I64);
                }
                "salir" | "exit_process" => {
                    let code = arg_as(&arg_regs, 0, IrValKind::I64, out, ctx);
                    let res = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_exit(i64 {})\n",
                        res, code
                    ));
                    return (res, IrValKind::I64);
                }
                _ => {}
            }

            // 4. VGZ Window intrinsics
            let mapped_vgz = match callee.as_str() {
                "abrir_ventana" | "open_window" => Some("vgz_abrir_ventana"),
                "dibujar_rect" | "draw_rect" => Some("vgz_dibujar_rect"),
                "dibujar_texto" | "draw_text" => Some("vgz_dibujar_texto"),
                "limpiar_ventana" | "clear_window" => Some("vgz_limpiar_ventana"),
                "renderizar_ventana" | "render_window" => Some("vgz_renderizar_ventana"),
                _ => None,
            };
            if let Some(rt_fn) = mapped_vgz {
                let formatted_args: Vec<String> = arg_regs
                    .iter()
                    .map(|(r, k)| format!("{} {}", ir_ty_name(*k), r))
                    .collect();
                let res = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @{}({})\n",
                    res,
                    rt_fn,
                    formatted_args.join(", ")
                ));
                return (res, IrValKind::I64);
            }

            if is_builtin_intrinsic(callee) {
                return ("1".to_string(), IrValKind::I64);
            }

            // 5. User functions
            let sym = if callee == "main" {
                "zen_user_main".to_string()
            } else {
                sanitize_sym(callee)
            };
            let sig_opt = ctx.all_sigs.get(callee).cloned();
            let ret_kind = sig_opt
                .as_ref()
                .map(|s| zen_type_to_ir_kind(&s.ret))
                .unwrap_or(IrValKind::I64);
            let mut formatted_args = Vec::with_capacity(arg_regs.len());
            for (idx, (r, k)) in arg_regs.into_iter().enumerate() {
                let expected_kind = sig_opt
                    .as_ref()
                    .and_then(|s| s.params.get(idx))
                    .map(zen_type_to_ir_kind)
                    .unwrap_or(k);
                let final_r = coerce_val(&r, k, expected_kind, out, ctx);
                formatted_args.push(format!("{} {}", ir_ty_name(expected_kind), final_r));
            }
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call {} @{}({})\n",
                res,
                ir_ty_name(ret_kind),
                sym,
                formatted_args.join(", ")
            ));
            (res, ret_kind)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{emit_module_ir, infer_project_list_types, TargetPlatform};
    use crate::core::{lex, parse, FnSig, SourceMap, ZenType};
    use std::collections::HashMap;

    #[test]
    fn resolves_overlapping_struct_fields_on_list_params_without_streq_inttoptr() {
        let source = r#"
Lenguaje "español"

estructura Simbolo:
    nombre: texto
    tipo: texto

estructura TokenPrueba:
    tipo: entero
    lexema: texto

funcion revisar_token(tokens: lista) -> entero:
    si tokens[0].tipo != 3:
        retornar 1
    retornar 0

funcion principal() -> entero:
    sea lista_tokens: lista = []
    agregar_elemento(lista_tokens, TokenPrueba(3, "hola"))
    retornar revisar_token(lista_tokens)
"#;
        let mut sm = SourceMap::new();
        let fid = sm.add_file("<test>", source);
        let (toks, _) = lex(fid, source).expect("lex");
        let prog = parse(fid, "<test>".to_string(), toks).expect("parse");

        let mut all_sigs = crate::core::builtin_fn_sigs();
        let mut all_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
        for f in &prog.functions {
            all_sigs.insert(
                f.name.clone(),
                FnSig {
                    params: f
                        .params
                        .iter()
                        .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                        .collect(),
                    ret: f.return_type.clone().unwrap_or(ZenType::Int),
                },
            );
        }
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

        let programs = vec![prog];
        let (fn_ret, fn_param) = infer_project_list_types(&programs, &all_sigs, &all_structs);
        let ir = emit_module_ir(
            &programs[0],
            None,
            &all_sigs,
            &all_structs,
            &fn_ret,
            &fn_param,
            TargetPlatform::LinuxX64,
            true,
        );
        assert!(
            !ir.contains("inttoptr i64 3 to ptr"),
            "Expected TokenPrueba.tipo (i64), got string comparison:\n{}",
            ir
        );
        assert!(
            !ir.contains("call i64 @zen_rt_streq"),
            "Unexpected streq in integer field comparison:\n{}",
            ir
        );
    }
}

