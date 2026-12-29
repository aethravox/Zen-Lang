use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::driver::compile_ir_to_obj;
pub(super) use super::linker_sysroot::{apply_llvm_lib_env, find_tool, write_embedded_sysroot};
use super::linker_sysroot::{detect_macos_sdk_lib_dir, sanitize_output_name};
use super::platform::TargetPlatform;

pub(super) fn link_target(
    target_dir: &Path,
    sysroot_dir: &Path,
    obj_paths: &[PathBuf],
    target: TargetPlatform,
    extern_libs: &[String],
    output_name: &str,
) -> Result<(String, String, bool), String> {
    let safe_name = sanitize_output_name(output_name);

    // 1. Linux x86_64 y ARM64: ejecutables nativos ELF estáticos no_std o dinámicos FFI C
    if matches!(target, TargetPlatform::LinuxX64 | TargetPlatform::LinuxArm64) {
        let out_bin = target_dir.join(&safe_name);
        if let Some(linker) = find_tool(&["ld.lld-23", "ld.lld", "ld"]) {
            let is_arm64 = target == TargetPlatform::LinuxArm64;
            let mut cmd = Command::new(&linker);
            apply_llvm_lib_env(&mut cmd, &linker);
            if extern_libs.is_empty() {
                if is_arm64 {
                    cmd.arg("-static").arg("-e").arg("_start");
                }
                cmd.arg("--gc-sections");
            } else {
                let (dyn_linker, lib_a, lib_b) = if is_arm64 {
                    (
                        "/lib/ld-linux-aarch64.so.1",
                        "-L/usr/lib/aarch64-linux-gnu",
                        "-L/lib/aarch64-linux-gnu",
                    )
                } else {
                    (
                        "/lib64/ld-linux-x86-64.so.2",
                        "-L/usr/lib/x86_64-linux-gnu",
                        "-L/lib/x86_64-linux-gnu",
                    )
                };
                cmd.arg("-dynamic-linker")
                    .arg(dyn_linker)
                    .arg(lib_a)
                    .arg(lib_b)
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
            let arch_label = if is_arm64 { "ARM64" } else { "x86_64" };
            let desc = if extern_libs.is_empty() {
                format!("Ejecutable estático no_std Linux ELF {} (sin libc)", arch_label)
            } else {
                format!(
                    "Ejecutable dinámico Linux ELF {} (FFI C: {})",
                    arch_label,
                    extern_libs.join(", ")
                )
            };
            return Ok((out_bin.display().to_string(), desc, true));
        }
    }

    // 2. Windows x86_64: PE32+ .exe vía llvm-dlltool-23 + lld-link-23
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
            cmd.arg("/subsystem:console")
                .arg("/entry:mainCRTStartup")
                .arg("/stack:67108864");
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

    // 3. Android (ARM64 / ARM32 / x86_64): Shared native .so vía ld.lld-23
    if target.android_abi().is_some() {
        let so_name = match target {
            TargetPlatform::AndroidArm64 => "libzen_android_arm64.so",
            TargetPlatform::AndroidArm32 => "libzen_android_arm32.so",
            TargetPlatform::AndroidX64 => "libzen_android_x86_64.so",
            _ => unreachable!(),
        };
        let out_so = target_dir.join(so_name);
        if let Some(lld) = find_tool(&["ld.lld-23", "ld.lld"]) {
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

            let mut cmd = Command::new(&lld);
            apply_llvm_lib_env(&mut cmd, &lld);
            cmd.arg("-shared")
                .arg("--gc-sections")
                .arg("-z")
                .arg("max-page-size=16384")
                .arg("-soname")
                .arg("libzen_app.so")
                .arg("--allow-shlib-undefined");
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg(&stub_so);
            for lib in extern_libs {
                let clean = lib.strip_prefix("-l").unwrap_or(lib.as_str());
                if clean != "c" && clean != "android" {
                    cmd.arg(format!("-l{}", clean));
                }
            }
            cmd.arg("-o").arg(&out_so);
            let out = cmd
                .output()
                .map_err(|e| format!("Error enlazando .so Android con {}: {}", lld, e))?;
            if !out.status.success() {
                return Err(format!(
                    "ld.lld (-shared) error:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok((
                out_so.display().to_string(),
                format!("Biblioteca nativa Android 16KB ({})", target.triple()),
                false,
            ));
        }
    }

    // 4. macOS (ARM64 / x86_64): Ejecutable Mach-O con libSystem vía ld64.lld-23
    if matches!(
        target,
        TargetPlatform::MacosArm64 | TargetPlatform::MacosX64
    ) {
        let arch = match target {
            TargetPlatform::MacosArm64 => "arm64",
            TargetPlatform::MacosX64 => "x86_64",
            _ => unreachable!(),
        };
        let out_bin = target_dir.join(&safe_name);
        if let Some(ld64) = find_tool(&["ld64.lld-23", "ld64.lld"]) {
            let sdk_lib_dir = detect_macos_sdk_lib_dir(sysroot_dir);
            let mut cmd = Command::new(&ld64);
            apply_llvm_lib_env(&mut cmd, &ld64);
            cmd.arg("-arch")
                .arg(arch)
                .arg("-platform_version")
                .arg("macos")
                .arg("13.0")
                .arg("13.0");
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg(format!("-L{}", sdk_lib_dir.display()))
                .arg("-lSystem");
            for lib in extern_libs {
                let clean = lib.strip_prefix("-l").unwrap_or(lib.as_str());
                if clean != "c" && clean != "System" {
                    cmd.arg(format!("-l{}", clean));
                }
            }
            cmd.arg("-o").arg(&out_bin);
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
                out_bin.display().to_string(),
                format!("Ejecutable nativo macOS Mach-O ({}, libSystem)", arch),
                true,
            ));
        }
    }

    // 5. WebAssembly (WASI): .wasm vía wasm-ld-23
    if target == TargetPlatform::Wasm32 {
        let out_wasm = target_dir.join(format!("{}.wasm", safe_name));
        if let Some(wasm_ld) = find_tool(&["wasm-ld-23", "wasm-ld"]) {
            let mut cmd = Command::new(&wasm_ld);
            apply_llvm_lib_env(&mut cmd, &wasm_ld);
            for obj in obj_paths {
                cmd.arg(obj);
            }
            cmd.arg("--export-all")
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
                "Módulo WebAssembly WASI (.wasm)".to_string(),
                false,
            ));
        }
    }

    // Fallback: archivo estático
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
