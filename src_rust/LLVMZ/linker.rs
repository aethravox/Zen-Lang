use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::driver::compile_ir_to_obj;
use super::platform::TargetPlatform;

fn sanitize_output_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "app_zen".to_string()
    } else {
        cleaned
    }
}

pub(super) fn link_target(
    target_dir: &Path,
    sysroot_dir: &Path,
    obj_paths: &[PathBuf],
    target: TargetPlatform,
    extern_libs: &[String],
    output_name: &str,
) -> Result<(String, String, bool), String> {
    let safe_name = sanitize_output_name(output_name);
    // 1. Linux x86_64: Pure no_std static ELF by default (ZERO libc), or dynamic ELF when C FFI is declared
    if target.is_host_linux_x64() {
        let out_bin = target_dir.join(&safe_name);
        if let Some(linker) = find_tool(&["ld.lld-23", "ld.lld", "ld"]) {
            let mut cmd = Command::new(&linker);
            apply_llvm_lib_env(&mut cmd, &linker);
            if extern_libs.is_empty() {
                cmd.arg("--gc-sections");
            } else {
                cmd.arg("-dynamic-linker")
                    .arg("/lib64/ld-linux-x86-64.so.2")
                    .arg("-L/usr/lib/x86_64-linux-gnu")
                    .arg("-L/lib/x86_64-linux-gnu")
                    .arg("--gc-sections");
                if extern_libs.iter().any(|l| l == "c" || l == "-lc") {
                    cmd.arg("-e").arg("_zen_ffi_start");
                }
            }
            for obj in obj_paths {
                cmd.arg(obj);
            }
            for lib in extern_libs {
                let clean = lib.strip_prefix("-l").unwrap_or(lib.as_str());
                if clean.contains('/') {
                    cmd.arg(clean);
                } else {
                    cmd.arg(format!("-l{}", clean));
                }
            }
            cmd.arg("-o").arg(&out_bin);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando con {}: {}", linker, e))?;
            if !out.status.success() {
                return Err(format!(
                    "Error del linker {}:\n{}",
                    linker,
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            let desc = if extern_libs.is_empty() {
                "Ejecutable estático no_std Linux ELF x86_64 (sin libc)".to_string()
            } else {
                format!(
                    "Ejecutable dinámico Linux ELF x86_64 (FFI C: {})",
                    extern_libs.join(", ")
                )
            };
            return Ok((out_bin.display().to_string(), desc, true));
        }
    }

    // 2. Windows x86_64: Pure no_std PE32+ .exe via llvm-dlltool-23 + lld-link-23
    if target == TargetPlatform::WindowsX64 {
        let out_exe = target_dir.join(format!("{}.exe", safe_name));
        let def_path = sysroot_dir.join("kernel32.def");
        let lib_path = sysroot_dir.join("kernel32.lib");
        if let (Some(dlltool), Some(lld_link)) = (
            find_tool(&["llvm-dlltool-23", "llvm-dlltool"]),
            find_tool(&["lld-link-23", "lld-link"]),
        ) {
            if !lib_path.exists() {
                let mut dt_cmd = Command::new(&dlltool);
                apply_llvm_lib_env(&mut dt_cmd, &dlltool);
                let dt_out = dt_cmd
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
            apply_llvm_lib_env(&mut cmd, &lld_link);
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
                apply_llvm_lib_env(&mut stub_cmd, &lld);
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
            apply_llvm_lib_env(&mut cmd, &lld);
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
            apply_llvm_lib_env(&mut cmd, &ld64);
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
        let out_wasm = target_dir.join(format!("{}.wasm", safe_name));
        if let Some(wasm_ld) = find_tool(&["wasm-ld-23", "wasm-ld"]) {
            let mut cmd = Command::new(&wasm_ld);
            apply_llvm_lib_env(&mut cmd, &wasm_ld);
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
        apply_llvm_lib_env(&mut cmd, &ar);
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

pub(super) fn apply_llvm_lib_env(cmd: &mut Command, tool_path: &str) {
    #[cfg(unix)]
    {
        let mut lib_dirs: Vec<PathBuf> = Vec::new();
        let tp = Path::new(tool_path);
        if let Some(bin_dir) = tp.parent() {
            if let Some(root_dir) = bin_dir.parent() {
                let cand = root_dir.join("lib");
                if cand.is_dir() {
                    lib_dirs.push(cand);
                }
            }
        }
        if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
            let cand = llvm_dir.join("lib");
            if cand.is_dir() && !lib_dirs.contains(&cand) {
                lib_dirs.push(cand);
            }
        }
        if lib_dirs.is_empty() {
            return;
        }
        if let Some(prev) = std::env::var_os("LD_LIBRARY_PATH") {
            for p in std::env::split_paths(&prev) {
                if !lib_dirs.contains(&p) {
                    lib_dirs.push(p);
                }
            }
        }
        if let Ok(joined) = std::env::join_paths(lib_dirs) {
            cmd.env("LD_LIBRARY_PATH", joined);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (cmd, tool_path);
    }
}

pub(super) fn find_tool(candidates: &[&str]) -> Option<String> {
    super::llvm_so::ensure_embedded_lld();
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

    for dir in &search_dirs {
        for cand in candidates {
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

pub(super) fn write_embedded_sysroot(
    sysroot_dir: &Path,
    target: TargetPlatform,
) -> Result<(), String> {
    let manifest = format!(
        "target={}\ntriple={}\nllvm=23\nruntime=no_std\n",
        target.name(),
        target.triple()
    );
    fs::write(sysroot_dir.join("sysroot.zenmeta"), manifest)
        .map_err(|e| format!("Error escribiendo sysroot stub: {}", e))?;

    if target == TargetPlatform::WindowsX64 {
        let k32_def = "LIBRARY KERNEL32.dll\nEXPORTS\nExitProcess\nGetStdHandle\nWriteFile\nReadFile\nVirtualAlloc\nVirtualFree\nCreateFileA\nCloseHandle\nGetFileAttributesA\nCreateDirectoryA\nDeleteFileA\nRemoveDirectoryA\nGetLastError\nFindFirstFileA\nFindNextFileA\nFindClose\nGetCommandLineA\nCreateProcessA\nWaitForSingleObject\nGetExitCodeProcess\nGetTickCount64\n";
        fs::write(sysroot_dir.join("kernel32.def"), k32_def)
            .map_err(|e| format!("Error escribiendo kernel32.def: {}", e))?;
    }
    Ok(())
}
