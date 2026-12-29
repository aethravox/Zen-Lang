use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::sync::OnceLock;

use super::llvm_so_embed::{collect_search_dirs, ensure_embedded_lld as embed_lld, extract_embedded_llvm};

const LLVM_CODEGEN_LEVEL_DEFAULT: c_int = 2;
const LLVM_CODEGEN_LEVEL_AGGRESSIVE: c_int = 3;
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

#[cfg(unix)]
extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[cfg(windows)]
extern "system" {
    fn LoadLibraryA(lpLibFileName: *const c_char) -> *mut c_void;
    fn GetProcAddress(hModule: *mut c_void, lpProcName: *const c_char) -> *mut c_void;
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

unsafe fn open_lib(spec: &str) -> *mut c_void {
    let Ok(c_spec) = CString::new(spec) else {
        return std::ptr::null_mut();
    };
    #[cfg(unix)]
    {
        dlopen(c_spec.as_ptr(), 0x1)
    }
    #[cfg(windows)]
    {
        LoadLibraryA(c_spec.as_ptr())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = c_spec;
        std::ptr::null_mut()
    }
}

unsafe fn sym<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let c_name = CString::new(name).ok()?;
    #[cfg(unix)]
    let ptr = dlsym(handle, c_name.as_ptr());
    #[cfg(windows)]
    let ptr = GetProcAddress(handle, c_name.as_ptr());
    #[cfg(not(any(unix, windows)))]
    let ptr: *mut c_void = {
        let _ = (handle, c_name);
        std::ptr::null_mut()
    };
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
    if cfg!(windows) {
        &[
            "LLVM-C.dll",
            "libLLVM-23.dll",
            "libLLVM-22.dll",
            "libLLVM-21.dll",
            "libLLVM-20.dll",
            "libLLVM-19.dll",
            "libLLVM-18.dll",
            "libLLVM.dll",
        ]
    } else if cfg!(target_os = "macos") {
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

fn load_llvm_api() -> Option<LlvmApi> {
    let names = candidate_lib_names();
    let search_dirs = collect_search_dirs();

    let mut candidates: Vec<(String, String)> = Vec::new();
    if let Some(embedded) = extract_embedded_llvm() {
        candidates.push(embedded);
    }
    for dir in &search_dirs {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                candidates.push((p.to_string_lossy().into_owned(), name.to_string()));
            }
        }
    }
    for name in names {
        candidates.push((name.to_string(), name.to_string()));
    }

    for (spec, short_name) in candidates {
        let handle = unsafe { open_lib(&spec) };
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

            for arch in ["X86", "AArch64", "ARM", "WebAssembly"] {
                call_init(handle, &format!("LLVMInitialize{}TargetInfo", arch));
                call_init(handle, &format!("LLVMInitialize{}Target", arch));
                call_init(handle, &format!("LLVMInitialize{}TargetMC", arch));
                call_init(handle, &format!("LLVMInitialize{}AsmPrinter", arch));
                call_init(handle, &format!("LLVMInitialize{}AsmParser", arch));
            }

            let label = if let Some(get_ver) =
                sym::<unsafe extern "C" fn(*mut c_uint, *mut c_uint, *mut c_uint)>(
                    handle,
                    "LLVMGetVersion",
                ) {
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

unsafe fn take_llvm_msg(api: &LlvmApi, ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return "error desconocido de libLLVM".to_string();
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    (api.dispose_message)(ptr);
    s
}

pub(super) fn detected_llvm_lib_version() -> Option<String> {
    LLVM_API.get_or_init(load_llvm_api).as_ref().map(|a| a.label.clone())
}

pub(super) fn ensure_embedded_lld() {
    embed_lld();
}

pub(super) fn try_compile_ir_to_obj(
    ir_code: &str,
    obj_path: &Path,
    triple: &str,
    needs_pic: bool,
    release: bool,
) -> Option<Result<(), String>> {
    let api = LLVM_API.get_or_init(load_llvm_api).as_ref()?;
    let result = (|| -> Result<(), String> {
        let triple_c =
            CString::new(triple).map_err(|_| format!("Triple inválido: {}", triple))?;
        let buf_name = CString::new("zen_module.ll").unwrap();
        let obj_str = obj_path.to_string_lossy();
        let obj_c = CString::new(obj_str.as_ref())
            .map_err(|_| format!("Ruta de objeto inválida: {}", obj_str))?;
        let empty = CString::new("").unwrap();

        unsafe {
            let ctx = (api.context_create)();
            if ctx.is_null() {
                return Err("libLLVM: no se pudo crear LLVMContext".to_string());
            }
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
                return Err(format!("libLLVM no soporta el target '{}': {}", triple, msg));
            }
            let opt = if release { LLVM_CODEGEN_LEVEL_AGGRESSIVE } else { LLVM_CODEGEN_LEVEL_DEFAULT };
            let reloc = if needs_pic { LLVM_RELOC_PIC } else { LLVM_RELOC_DEFAULT };
            let tm = (api.create_target_machine)(
                target,
                triple_c.as_ptr(),
                empty.as_ptr(),
                empty.as_ptr(),
                opt,
                reloc,
                LLVM_CODE_MODEL_DEFAULT,
            );
            if tm.is_null() {
                (api.dispose_module)(module);
                (api.context_dispose)(ctx);
                return Err(format!("libLLVM: no se pudo crear TargetMachine para '{}'", triple));
            }
            let mut e_err: *mut c_char = std::ptr::null_mut();
            let emit_res = (api.emit_to_file)(tm, module, obj_c.as_ptr(), LLVM_OBJECT_FILE, &mut e_err);
            (api.dispose_target_machine)(tm);
            (api.dispose_module)(module);
            (api.context_dispose)(ctx);
            if emit_res != 0 {
                let msg = take_llvm_msg(api, e_err);
                return Err(format!("libLLVM error emitiendo objeto {}:\n{}", obj_path.display(), msg));
            }
        }
        Ok(())
    })();
    Some(result)
}
