// LLVMZ · Cargador dinámico en proceso de libLLVM.so (API C de LLVM, cero dependencias externas)
// Permite compilar LLVM IR (.ll) directamente a objeto nativo (.o) sin invocar `llc-23`.

use std::path::Path;

#[cfg(unix)]
mod imp {
    use std::ffi::{CStr, CString};
    use std::fs;
    use std::os::raw::{c_char, c_int, c_uint, c_void};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    const RTLD_LAZY: c_int = 0x1;
    const RTLD_LOCAL: c_int = 0x0;

    const LLVM_CODEGEN_LEVEL_DEFAULT: c_int = 2; // -O2
    const LLVM_CODEGEN_LEVEL_AGGRESSIVE: c_int = 3; // -O3
    const LLVM_RELOC_DEFAULT: c_int = 0;
    const LLVM_RELOC_PIC: c_int = 2;
    const LLVM_CODE_MODEL_DEFAULT: c_int = 0;
    const LLVM_OBJECT_FILE: c_int = 1;

    type LLVMBool = c_int;
    type LLVMContextRef = *mut c_void;
    type LLVMMemoryBufferRef = *mut c_void;
    type LLVMModuleRef = *mut c_void;
    type LLVMTargetRef = *mut c_void;
    type LLVMTargetMachineRef = *mut c_void;

    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    struct LlvmApi {
        _handle: *mut c_void,
        label: String,
        context_create: unsafe extern "C" fn() -> LLVMContextRef,
        context_dispose: unsafe extern "C" fn(LLVMContextRef),
        create_mem_buf_copy:
            unsafe extern "C" fn(*const c_char, usize, *const c_char) -> LLVMMemoryBufferRef,
        parse_ir_in_context: unsafe extern "C" fn(
            LLVMContextRef,
            LLVMMemoryBufferRef,
            *mut LLVMModuleRef,
            *mut *mut c_char,
        ) -> LLVMBool,
        dispose_module: unsafe extern "C" fn(LLVMModuleRef),
        get_target_from_triple:
            unsafe extern "C" fn(*const c_char, *mut LLVMTargetRef, *mut *mut c_char) -> LLVMBool,
        create_target_machine: unsafe extern "C" fn(
            LLVMTargetRef,
            *const c_char,
            *const c_char,
            *const c_char,
            c_int,
            c_int,
            c_int,
        ) -> LLVMTargetMachineRef,
        dispose_target_machine: unsafe extern "C" fn(LLVMTargetMachineRef),
        emit_to_file: unsafe extern "C" fn(
            LLVMTargetMachineRef,
            LLVMModuleRef,
            *const c_char,
            c_int,
            *mut *mut c_char,
        ) -> LLVMBool,
        dispose_message: unsafe extern "C" fn(*mut c_char),
    }

    unsafe impl Send for LlvmApi {}
    unsafe impl Sync for LlvmApi {}

    static LLVM_API: OnceLock<Option<LlvmApi>> = OnceLock::new();

    unsafe fn sym<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
        let c_name = CString::new(name).ok()?;
        let ptr = dlsym(handle, c_name.as_ptr());
        if ptr.is_null() {
            None
        } else {
            Some(std::mem::transmute_copy(&ptr))
        }
    }

    unsafe fn call_init(handle: *mut c_void, name: &str) {
        if let Some(f) = sym::<unsafe extern "C" fn()>(handle, name) {
            f();
        }
    }

    fn candidate_lib_names() -> &'static [&'static str] {
        if cfg!(target_os = "macos") {
            &[
                "libLLVM-23.dylib",
                "libLLVM.23.dylib",
                "libLLVM-22.dylib",
                "libLLVM-21.dylib",
                "libLLVM-20.dylib",
                "libLLVM-19.dylib",
                "libLLVM-18.dylib",
                "libLLVM.dylib",
            ]
        } else {
            &[
                "libLLVM-23.so",
                "libLLVM.so.23.1",
                "libLLVM.so.23",
                "libLLVM-22.so",
                "libLLVM.so.22",
                "libLLVM-21.so",
                "libLLVM.so.21",
                "libLLVM-20.so",
                "libLLVM.so.20",
                "libLLVM-19.so",
                "libLLVM.so.19",
                "libLLVM-18.so",
                "libLLVM.so.18",
                "libLLVM.so",
            ]
        }
    }

    fn collect_search_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                dirs.push(exe_dir.to_path_buf());
                dirs.push(exe_dir.join("lib"));
                dirs.push(exe_dir.join("llvm").join("lib"));
                if let Some(parent) = exe_dir.parent() {
                    dirs.push(parent.join("lib"));
                    dirs.push(parent.join("llvm").join("lib"));
                    dirs.push(parent.join("share").join("zen").join("llvm").join("lib"));
                }
            }
        }
        if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
            dirs.push(llvm_dir.join("lib"));
            dirs.push(llvm_dir);
        }
        if let Ok(targets_dir) = crate::hz::registry::global_targets_dir() {
            if let Ok(entries) = fs::read_dir(&targets_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        dirs.push(p.join("lib"));
                        dirs.push(p.join("llvm").join("lib"));
                        dirs.push(p.join("bundle").join("lib"));
                    }
                }
            }
        }
        dirs
    }

    include!(concat!(env!("OUT_DIR"), "/embedded_llvm.rs"));

    static LLD_READY: OnceLock<()> = OnceLock::new();

    fn write_embedded_file(dest: &Path, bytes: &[u8]) -> Option<()> {
        let needs_write = match fs::metadata(dest) {
            Ok(meta) => meta.len() != bytes.len() as u64,
            Err(_) => true,
        };
        if needs_write {
            let parent = dest.parent()?;
            fs::create_dir_all(parent).ok()?;
            let fname = dest.file_name().and_then(|n| n.to_str()).unwrap_or("bin");
            let tmp = parent.join(format!(".{}.tmp_{}", fname, std::process::id()));
            fs::write(&tmp, bytes).ok()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
            }
            if fs::rename(&tmp, dest).is_err() {
                let _ = fs::remove_file(&tmp);
                if !dest.is_file() {
                    return None;
                }
            }
        }
        Some(())
    }

    fn extract_embedded_llvm() -> Option<(String, String)> {
        let name = EMBEDDED_LLVM_NAME?;
        if EMBEDDED_LLVM_BYTES.is_empty() {
            return None;
        }
        let lib_dir = crate::hz::registry::global_llvm_dir().ok()?.join("lib");
        let dest = lib_dir.join(name);
        write_embedded_file(&dest, EMBEDDED_LLVM_BYTES)?;
        Some((dest.to_string_lossy().into_owned(), name.to_string()))
    }

    pub fn ensure_embedded_lld() {
        LLD_READY.get_or_init(|| {
            // Extrae libLLVM.so también por si lld usa $ORIGIN/../lib/libLLVM*.so
            let _ = extract_embedded_llvm();

            let Some(name) = EMBEDDED_LLD_NAME else {
                return;
            };
            if EMBEDDED_LLD_BYTES.is_empty() {
                return;
            }
            let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() else {
                return;
            };
            let bin_dir = llvm_dir.join("bin");
            let dest = bin_dir.join(name);
            if write_embedded_file(&dest, EMBEDDED_LLD_BYTES).is_none() {
                return;
            }

            if EMBEDDED_LLD_IS_MULTICALL {
                for alias in ["ld.lld", "lld-link", "ld64.lld", "wasm-ld"] {
                    let link_path = bin_dir.join(alias);
                    let already_ok = fs::read_link(&link_path)
                        .map(|t| t == Path::new(name))
                        .unwrap_or(false);
                    if !already_ok {
                        let _ = fs::remove_file(&link_path);
                        #[cfg(unix)]
                        {
                            let _ = std::os::unix::fs::symlink(name, &link_path);
                        }
                    }
                }
            }
        });
    }

    fn load_llvm_api() -> Option<LlvmApi> {
        let names = candidate_lib_names();
        let search_dirs = collect_search_dirs();

        let mut candidates: Vec<(String, String)> = Vec::new();
        // 0. Prioridad máxima: libLLVM.so embebido dentro del propio binario `zen`/`mazen`
        if let Some(embedded) = extract_embedded_llvm() {
            candidates.push(embedded);
        }
        for dir in &search_dirs {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    let s = p.to_string_lossy().into_owned();
                    candidates.push((s, name.to_string()));
                }
            }
        }
        for name in names {
            candidates.push((name.to_string(), name.to_string()));
        }

        for (spec, short_name) in candidates {
            let Ok(c_spec) = CString::new(spec.as_str()) else {
                continue;
            };
            let handle = unsafe { dlopen(c_spec.as_ptr(), RTLD_LAZY | RTLD_LOCAL) };
            if handle.is_null() {
                continue;
            }

            let api = unsafe {
                let (
                    Some(context_create),
                    Some(context_dispose),
                    Some(create_mem_buf_copy),
                    Some(parse_ir_in_context),
                    Some(dispose_module),
                    Some(get_target_from_triple),
                    Some(create_target_machine),
                    Some(dispose_target_machine),
                    Some(emit_to_file),
                    Some(dispose_message),
                ) = (
                    sym(handle, "LLVMContextCreate"),
                    sym(handle, "LLVMContextDispose"),
                    sym(handle, "LLVMCreateMemoryBufferWithMemoryRangeCopy"),
                    sym(handle, "LLVMParseIRInContext"),
                    sym(handle, "LLVMDisposeModule"),
                    sym(handle, "LLVMGetTargetFromTriple"),
                    sym(handle, "LLVMCreateTargetMachine"),
                    sym(handle, "LLVMDisposeTargetMachine"),
                    sym(handle, "LLVMTargetMachineEmitToFile"),
                    sym(handle, "LLVMDisposeMessage"),
                )
                else {
                    continue;
                };

                // Inicializa solo los targets compilados dentro de esta libLLVM.so
                for arch in ["X86", "AArch64", "ARM", "WebAssembly"] {
                    call_init(handle, &format!("LLVMInitialize{}TargetInfo", arch));
                    call_init(handle, &format!("LLVMInitialize{}Target", arch));
                    call_init(handle, &format!("LLVMInitialize{}TargetMC", arch));
                    call_init(handle, &format!("LLVMInitialize{}AsmPrinter", arch));
                    call_init(handle, &format!("LLVMInitialize{}AsmParser", arch));
                }

                let label = if let Some(get_ver) = sym::<
                    unsafe extern "C" fn(*mut c_uint, *mut c_uint, *mut c_uint),
                >(handle, "LLVMGetVersion")
                {
                    let (mut maj, mut min, mut pat) = (0u32, 0u32, 0u32);
                    get_ver(&mut maj, &mut min, &mut pat);
                    format!("LLVM {}.{}.{} ({})", maj, min, pat, short_name)
                } else {
                    format!("LLVM C API ({})", short_name)
                };

                LlvmApi {
                    _handle: handle,
                    label,
                    context_create,
                    context_dispose,
                    create_mem_buf_copy,
                    parse_ir_in_context,
                    dispose_module,
                    get_target_from_triple,
                    create_target_machine,
                    dispose_target_machine,
                    emit_to_file,
                    dispose_message,
                }
            };
            return Some(api);
        }
        None
    }

    fn get_api() -> Option<&'static LlvmApi> {
        LLVM_API.get_or_init(load_llvm_api).as_ref()
    }

    pub fn detected_version() -> Option<String> {
        get_api().map(|api| api.label.clone())
    }

    unsafe fn take_llvm_msg(api: &LlvmApi, ptr: *mut c_char) -> String {
        if ptr.is_null() {
            return "error desconocido de libLLVM".to_string();
        }
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        (api.dispose_message)(ptr);
        s
    }

    pub fn try_compile_ir_to_obj(
        ir_code: &str,
        obj_path: &Path,
        triple: &str,
        needs_pic: bool,
        release: bool,
    ) -> Option<Result<(), String>> {
        let api = get_api()?;

        let result = (|| -> Result<(), String> {
            let triple_c =
                CString::new(triple).map_err(|_| format!("Triple inválido: {}", triple))?;
            let buf_name = CString::new("zen_module.ll").unwrap();
            let obj_str = obj_path.to_string_lossy();
            let obj_c = CString::new(obj_str.as_ref())
                .map_err(|_| format!("Ruta de objeto inválida: {}", obj_str))?;
            let cpu_c = CString::new("").unwrap();
            let feat_c = CString::new("").unwrap();

            unsafe {
                let ctx = (api.context_create)();
                if ctx.is_null() {
                    return Err("libLLVM: no se pudo crear LLVMContext".to_string());
                }

                // LLVMParseIRInContext toma propiedad de mem_buf; no liberarlo manualmente.
                let mem_buf = (api.create_mem_buf_copy)(
                    ir_code.as_ptr() as *const c_char,
                    ir_code.len(),
                    buf_name.as_ptr(),
                );
                if mem_buf.is_null() {
                    (api.context_dispose)(ctx);
                    return Err("libLLVM: no se pudo crear MemoryBuffer".to_string());
                }

                let mut module: LLVMModuleRef = std::ptr::null_mut();
                let mut err_ptr: *mut c_char = std::ptr::null_mut();
                if (api.parse_ir_in_context)(ctx, mem_buf, &mut module, &mut err_ptr) != 0 {
                    let msg = take_llvm_msg(api, err_ptr);
                    (api.context_dispose)(ctx);
                    return Err(format!("libLLVM error parseando IR:\n{}", msg));
                }

                let mut target: LLVMTargetRef = std::ptr::null_mut();
                let mut t_err: *mut c_char = std::ptr::null_mut();
                if (api.get_target_from_triple)(triple_c.as_ptr(), &mut target, &mut t_err) != 0 {
                    let msg = take_llvm_msg(api, t_err);
                    (api.dispose_module)(module);
                    (api.context_dispose)(ctx);
                    return Err(format!(
                        "libLLVM no soporta el target '{}': {}",
                        triple, msg
                    ));
                }

                let opt_level = if release {
                    LLVM_CODEGEN_LEVEL_AGGRESSIVE
                } else {
                    LLVM_CODEGEN_LEVEL_DEFAULT
                };
                let reloc = if needs_pic {
                    LLVM_RELOC_PIC
                } else {
                    LLVM_RELOC_DEFAULT
                };

                let tm = (api.create_target_machine)(
                    target,
                    triple_c.as_ptr(),
                    cpu_c.as_ptr(),
                    feat_c.as_ptr(),
                    opt_level,
                    reloc,
                    LLVM_CODE_MODEL_DEFAULT,
                );
                if tm.is_null() {
                    (api.dispose_module)(module);
                    (api.context_dispose)(ctx);
                    return Err(format!(
                        "libLLVM: no se pudo crear TargetMachine para '{}'",
                        triple
                    ));
                }

                let mut e_err: *mut c_char = std::ptr::null_mut();
                let emit_res = (api.emit_to_file)(
                    tm,
                    module,
                    obj_c.as_ptr(),
                    LLVM_OBJECT_FILE,
                    &mut e_err,
                );
                (api.dispose_target_machine)(tm);
                (api.dispose_module)(module);
                (api.context_dispose)(ctx);

                if emit_res != 0 {
                    let msg = take_llvm_msg(api, e_err);
                    return Err(format!(
                        "libLLVM error emitiendo objeto {}:\n{}",
                        obj_path.display(),
                        msg
                    ));
                }
            }
            Ok(())
        })();

        Some(result)
    }
}

#[cfg(not(unix))]
mod imp {
    use std::path::Path;

    pub fn detected_version() -> Option<String> {
        None
    }

    pub fn ensure_embedded_lld() {}

    pub fn try_compile_ir_to_obj(
        _ir_code: &str,
        _obj_path: &Path,
        _triple: &str,
        _needs_pic: bool,
        _release: bool,
    ) -> Option<Result<(), String>> {
        None
    }
}

pub(super) fn detected_llvm_lib_version() -> Option<String> {
    imp::detected_version()
}

pub(super) fn ensure_embedded_lld() {
    imp::ensure_embedded_lld();
}

pub(super) fn try_compile_ir_to_obj(
    ir_code: &str,
    obj_path: &Path,
    triple: &str,
    needs_pic: bool,
    release: bool,
) -> Option<Result<(), String>> {
    imp::try_compile_ir_to_obj(ir_code, obj_path, triple, needs_pic, release)
}
