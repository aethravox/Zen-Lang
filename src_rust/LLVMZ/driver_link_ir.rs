use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::driver::{compile_ir_to_obj_with_opt, fnv1a_hex};
use super::linker::{apply_llvm_lib_env, find_tool, link_target, write_embedded_sysroot};
use super::llvm_so_bridge::emit_llvm_so_bridge_ir;
use super::platform::TargetPlatform;
use super::rt_linux::emit_linux_x64_nostd_rt_ir;
use super::rt_portable::emit_portable_nostd_rt_ir;
use super::rt_windows::emit_windows_x64_nostd_rt_ir;

pub(super) fn emit_runtime_for_target(target: TargetPlatform) -> (String, String) {
    match target {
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
            emit_portable_nostd_rt_ir(target),
        ),
    }
}

pub(super) fn supports_ffi_entry(target: TargetPlatform) -> bool {
    matches!(target, TargetPlatform::LinuxX64 | TargetPlatform::LinuxArm64)
}

pub(super) fn emit_ffi_entry_ir(target: TargetPlatform) -> String {
    let asm_block = if target == TargetPlatform::LinuxArm64 {
        "ldr x0, [sp]\\0Aadd x1, sp, #8\\0Amov x2, sp\\0Aand x2, x2, #-16\\0Amov sp, x2\\0Abl zen_rt_init_args\\0Abl zen_ffi_run_main\\0Amov x8, #93\\0Asvc #0"
    } else {
        "movq (%rsp), %rdi\\0Aleaq 8(%rsp), %rsi\\0Aandq $$-16, %rsp\\0Acall zen_rt_init_args\\0Acall zen_ffi_run_main\\0Amovq %rax, %rdi\\0Amovq $$60, %rax\\0Asyscall"
    };
    format!(
        "; Zen Lang C FFI entry shim ({triple})\n\
         target triple = \"{triple}\"\n\n\
         declare void @zen_rt_init_args(i64, ptr)\n\
         declare i32 @main()\n\
         declare i32 @fflush(ptr)\n\n\
         define i32 @zen_ffi_run_main() {{\n\
         entry:\n\
           %rc = call i32 @main()\n\
           %ignored = call i32 @fflush(ptr null)\n\
           ret i32 %rc\n\
         }}\n\n\
         define void @_zen_ffi_start() #0 {{\n\
           call void asm sideeffect \"{asm}\", \"\"()\n\
           unreachable\n\
         }}\n\n\
         attributes #0 = {{ naked }}\n",
        triple = target.triple(),
        asm = asm_block
    )
}

pub fn assemble_link_linux_x64(ir_path: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    assemble_link_target_with_opt(ir_path, output_dir, TargetPlatform::LinuxX64, false)
}

pub fn assemble_link_linux_x64_with_opt(
    ir_path: &Path,
    output_dir: &Path,
    release: bool,
) -> Result<PathBuf, String> {
    assemble_link_target_with_opt(ir_path, output_dir, TargetPlatform::LinuxX64, release)
}

pub fn assemble_link_target_with_opt(
    ir_path: &Path,
    output_dir: &Path,
    target: TargetPlatform,
    release: bool,
) -> Result<PathBuf, String> {
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", output_dir.display(), e))?;
    let ir_dir = output_dir.join("ir");
    let obj_dir = output_dir.join("obj");
    let sysroot_dir = output_dir.join("sysroot");
    fs::create_dir_all(&ir_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", ir_dir.display(), e))?;
    fs::create_dir_all(&obj_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", obj_dir.display(), e))?;
    fs::create_dir_all(&sysroot_dir)
        .map_err(|e| format!("No se pudo crear {}: {}", sysroot_dir.display(), e))?;
    write_embedded_sysroot(&sysroot_dir, target)?;

    let ir_code = fs::read_to_string(ir_path)
        .map_err(|e| format!("No se pudo leer {}: {}", ir_path.display(), e))?;
    let opt_tag = if release { "O3" } else { "O2" };
    let ir_obj = obj_dir.join("zen_backend_generated.o");
    let ir_hash_path = obj_dir.join("zen_backend_generated.hash");
    let ir_key = format!("{}:{}:{}", target.name(), opt_tag, fnv1a_hex(&ir_code));
    let ir_cached = ir_obj.is_file()
        && fs::read_to_string(&ir_hash_path)
            .map(|h| h.trim() == ir_key)
            .unwrap_or(false);
    if !ir_cached {
        compile_ir_to_obj_with_opt(ir_path, &ir_obj, &ir_code, target, release)?;
        let _ = fs::write(&ir_hash_path, &ir_key);
    }

    let runtime_ll = ir_dir.join("0_zen_nostd_rt.ll");
    let runtime_obj = obj_dir.join("0_zen_nostd_rt.o");
    let runtime_hash_path = obj_dir.join("0_zen_nostd_rt.hash");
    let (_, runtime_ir) = emit_runtime_for_target(target);
    let rt_key = format!("{}:{}:{}", target.name(), opt_tag, fnv1a_hex(&runtime_ir));
    let rt_cached = runtime_obj.is_file()
        && fs::read_to_string(&runtime_hash_path)
            .map(|h| h.trim() == rt_key)
            .unwrap_or(false);
    if !rt_cached {
        compile_ir_to_obj_with_opt(&runtime_ll, &runtime_obj, &runtime_ir, target, release)?;
        let _ = fs::write(&runtime_hash_path, &rt_key);
    }

    let ir_stem = ir_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "zen_out".to_string());

    let uses_llvm_bridge = supports_ffi_entry(target)
        && (ir_code.contains("call i64 @zen_rt_llvm_") || ir_code.contains("call ptr @zen_rt_llvm_"));

    let mut objs = vec![runtime_obj];
    let mut extern_libs = Vec::new();
    let mut all_cached = ir_cached && rt_cached;

    if uses_llvm_bridge {
        let ffi_ll = ir_dir.join("0b_zen_ffi_entry.ll");
        let ffi_obj = obj_dir.join("0b_zen_ffi_entry.o");
        let ffi_hash_path = obj_dir.join("0b_zen_ffi_entry.hash");
        let ffi_ir = emit_ffi_entry_ir(target);
        let ffi_key = format!("ffi-v2:{}:{}:{}", target.name(), opt_tag, fnv1a_hex(&ffi_ir));
        let ffi_cached = ffi_obj.is_file()
            && fs::read_to_string(&ffi_hash_path)
                .map(|h| h.trim() == ffi_key)
                .unwrap_or(false);
        if !ffi_cached {
            compile_ir_to_obj_with_opt(&ffi_ll, &ffi_obj, &ffi_ir, target, release)?;
            let _ = fs::write(&ffi_hash_path, &ffi_key);
        }

        let so_ll = ir_dir.join("0c_zen_llvm_so.ll");
        let so_obj = obj_dir.join("0c_zen_llvm_so.o");
        let so_hash_path = obj_dir.join("0c_zen_llvm_so.hash");
        let so_ir = emit_llvm_so_bridge_ir(target);
        let so_key = format!("llvm-so-v2:{}:{}:{}", target.name(), opt_tag, fnv1a_hex(&so_ir));
        let so_cached = so_obj.is_file()
            && fs::read_to_string(&so_hash_path)
                .map(|h| h.trim() == so_key)
                .unwrap_or(false);
        if !so_cached {
            compile_ir_to_obj_with_opt(&so_ll, &so_obj, &so_ir, target, release)?;
            let _ = fs::write(&so_hash_path, &so_key);
        }
        all_cached = all_cached && ffi_cached && so_cached;
        objs.push(ffi_obj);
        objs.push(so_obj);
        extern_libs.push("c".to_string());
    }
    objs.push(ir_obj);

    let expected = if target == TargetPlatform::WindowsX64 {
        output_dir.join(format!("{}.exe", ir_stem))
    } else if target == TargetPlatform::Wasm32 {
        output_dir.join(format!("{}.wasm", ir_stem))
    } else {
        output_dir.join(&ir_stem)
    };
    if all_cached && expected.is_file() {
        return Ok(expected);
    }

    if target == TargetPlatform::LinuxX64 && extern_libs.is_empty() {
        if let Some(linker) = find_tool(&["ld.lld-23", "ld.lld", "ld"]) {
            let mut link_cmd = Command::new(&linker);
            apply_llvm_lib_env(&mut link_cmd, &linker);
            let out = link_cmd
                .arg("-static")
                .arg("-e")
                .arg("_start")
                .arg("--gc-sections")
                .args(&objs)
                .arg("-o")
                .arg(&expected)
                .output()
                .map_err(|e| format!("Error enlazando con {}: {}", linker, e))?;
            if !out.status.success() {
                return Err(format!(
                    "Linker {} error:\n{}",
                    linker,
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            return Ok(expected);
        }
    }

    let (artifact, _, _) = link_target(output_dir, &sysroot_dir, &objs, target, &extern_libs, &ir_stem)?;
    Ok(PathBuf::from(artifact))
}
