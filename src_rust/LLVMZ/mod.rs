// LLVMZ — Backend nativo no_std de Zen Lang sobre LLVM 23
// - Runtime puro no_std en Linux x86_64 y ARM64 usando syscalls directos al kernel + ld.lld-23
// - Runtime puro no_std en Windows x86_64 usando Kernel32 directo + lld-link-23 + llvm-dlltool-23
// - Runtime portable para Android (.so), macOS (.dylib/Mach-O libSystem) y WebAssembly WASI (.wasm)
// - Framebuffer unificado VGZ compartido en código máquina
// - Compilación incremental en zentarget/ (caché por archivo y target)

mod closures_ir;
mod collections_ir;
mod driver;
mod driver_link_ir;
mod emit_call;
mod emit_call_ffi;
mod emit_expr;
mod emit_expr_ops;
mod emit_module;
mod emit_module_util;
mod emit_stmt;
mod ir_types;
mod linker;
mod linker_sysroot;
mod list_expr_hints;
mod list_expr_hints_scan;
mod list_hints;
mod llvm_so;
mod llvm_so_bridge;
mod llvm_so_embed;
mod platform;
mod rt_linux;
mod rt_linux_arm64;
mod rt_linux_arm64_fs;
mod rt_linux_fs;
mod rt_linux_sys;
mod rt_lists_ir;
mod rt_macos;
mod rt_macos_sys;
mod rt_maps_ir;
mod rt_portable;
mod rt_portable_android;
mod rt_portable_android_io;
mod rt_strings_extra_ir;
mod rt_strings_ir;
mod rt_wasm;
mod rt_windows;
mod rt_windows_io;
mod vgz_floats_ir;
mod vgz_ir;
mod vgz_math_ir;

#[cfg(test)]
mod tests;

pub use driver::{
    assemble_link_linux_x64, assemble_link_linux_x64_with_opt, assemble_link_target_with_opt,
    compile_target, compile_target_with_profile, detect_jobs, detect_llvm_version,
};
pub use platform::{ModuleBuildStatus, TargetBuildResult, TargetPlatform};

pub fn vm_native_llvm_version() -> String {
    llvm_so::detected_llvm_lib_version().unwrap_or_default()
}

pub fn vm_compile_ir_to_obj(ir_code: &str, obj_path: &str, triple: &str, flags: i64) -> i64 {
    let release = (flags & 1) != 0;
    let needs_pic = ((flags >> 1) & 1) != 0;
    match llvm_so::try_compile_ir_to_obj(
        ir_code,
        std::path::Path::new(obj_path),
        triple,
        needs_pic,
        release,
    ) {
        Some(Ok(())) => 0,
        Some(Err(err)) => {
            eprintln!("{}", err);
            -5
        }
        None => -1,
    }
}
