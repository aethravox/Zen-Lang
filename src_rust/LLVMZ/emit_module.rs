use std::collections::{HashMap, HashSet};

use crate::core::{CheckedInfo, FnSig, Program, ZenType};

use super::emit_stmt::emit_stmt;
use super::ir_types::{
    build_unique_field_struct_map, ir_ty_name, zen_type_to_ir_kind, ExternCAbi, IrCtx, IrValKind,
};
use super::list_hints::infer_fn_list_elems;
use super::platform::TargetPlatform;

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_module_ir(
    prog: &Program,
    info: Option<&CheckedInfo>,
    all_sigs: &HashMap<String, FnSig>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    fn_param_list_elems: &HashMap<(String, usize), ZenType>,
    target: TargetPlatform,
    is_entry: bool,
) -> String {
    let empty_externs = HashMap::new();
    emit_module_ir_with_externs(
        prog,
        info,
        all_sigs,
        all_structs,
        fn_ret_list_elems,
        fn_param_list_elems,
        target,
        is_entry,
        &empty_externs,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_module_ir_with_externs(
    prog: &Program,
    _info: Option<&CheckedInfo>,
    all_sigs: &HashMap<String, FnSig>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    fn_param_list_elems: &HashMap<(String, usize), ZenType>,
    target: TargetPlatform,
    is_entry: bool,
    project_extern_abis: &HashMap<String, ExternCAbi>,
) -> String {
    let mut defined_here = HashMap::new();
    for f in &prog.functions {
        defined_here.insert(f.name.clone(), f.clone());
    }

    let mut extern_c_abis = project_extern_abis.clone();
    for ef in &prog.extern_fns {
        extern_c_abis.insert(
            ef.name.clone(),
            ExternCAbi {
                params: ef.c_params.clone(),
                ret: ef.c_ret.clone(),
                ret_unsigned: ef.c_ret_unsigned,
            },
        );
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
        extern_c_abis,
        struct_order,
        fn_ret_list_elems: fn_ret_list_elems.clone(),
        var_types: HashMap::new(),
        list_elem_types: HashMap::new(),
        map_types: HashMap::new(),
        loop_stack: Vec::new(),
        entry_allocas: String::new(),
        closure_defs: Vec::new(),
        emitted_closures: HashSet::new(),
        emitted_fn_wraps: HashSet::new(),
    };

    let mut body_ir = String::new();

    for f in &prog.functions {
        ctx.var_types.clear();
        ctx.map_types.clear();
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
            if let ZenType::Map { ref key, ref val } = pty {
                ctx.map_types
                    .insert(p.name.clone(), ((**key).clone(), (**val).clone()));
            }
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
            match ret_kind {
                IrValKind::Ptr => fn_body.push_str("  ret ptr null\n"),
                IrValKind::F64 => fn_body.push_str("  ret double 0.0\n"),
                IrValKind::I64 => fn_body.push_str("  ret i64 0\n"),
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
        ctx.map_types.clear();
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
            let mut exit_i64: Option<String> = None;
            if ctx.defined_here.contains_key("principal") || ctx.all_sigs.contains_key("principal")
            {
                let res = ctx.next_tmp();
                fn_body.push_str(&format!("  {} = call i64 @principal()\n", res));
                let ret_kind = ctx
                    .defined_here
                    .get("principal")
                    .map(|f| zen_type_to_ir_kind(f.return_type.as_ref().unwrap_or(&ZenType::Int)))
                    .or_else(|| {
                        ctx.all_sigs
                            .get("principal")
                            .map(|sig| zen_type_to_ir_kind(&sig.ret))
                    })
                    .unwrap_or(IrValKind::I64);
                if ret_kind == IrValKind::I64 {
                    exit_i64 = Some(res);
                }
            } else if ctx.defined_here.contains_key("main") {
                let res = ctx.next_tmp();
                fn_body.push_str(&format!("  {} = call i64 @zen_user_main()\n", res));
                let ret_kind = ctx
                    .defined_here
                    .get("main")
                    .map(|f| zen_type_to_ir_kind(f.return_type.as_ref().unwrap_or(&ZenType::Int)))
                    .unwrap_or(IrValKind::I64);
                if ret_kind == IrValKind::I64 {
                    exit_i64 = Some(res);
                }
            }
            if ctx.is_wasm {
                if let Some(rc) = exit_i64 {
                    fn_body.push_str(&format!("  ret i64 {}\n", rc));
                } else {
                    fn_body.push_str("  ret i64 0\n");
                }
            } else if let Some(rc) = exit_i64 {
                let tr = ctx.next_tmp();
                fn_body.push_str(&format!("  {} = trunc i64 {} to i32\n", tr, rc));
                fn_body.push_str(&format!("  ret i32 {}\n", tr));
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

    for cdef in &ctx.closure_defs {
        body_ir.push_str(cdef);
        body_ir.push('\n');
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
    header.push_str("declare ptr @zen_rt_str_join(ptr)\n");
    header.push_str("declare ptr @zen_rt_int_to_str(i64)\n");
    header.push_str("declare ptr @zen_rt_f64_to_str(double)\n");
    header.push_str("declare void @zen_rt_print_f64(double)\n");
    header.push_str("declare double @zen_rt_parse_f64(ptr)\n");
    header.push_str("declare double @zen_rt_fmod(double, double)\n");
    header.push_str("declare void @zen_rt_panic_div_zero()\n");
    header.push_str("declare i64 @zen_rt_parse_int(ptr)\n");
    header.push_str("declare i64 @zen_rt_str_find(ptr, ptr, i64)\n");
    header.push_str("declare ptr @zen_rt_list_new(i64)\n");
    header.push_str("declare i64 @zen_rt_list_len(ptr)\n");
    header.push_str("declare i64 @zen_rt_list_get(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_list_set(ptr, i64, i64)\n");
    header.push_str("declare i64 @zen_rt_list_push(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_list_pop(ptr)\n");
    header.push_str("declare i64 @zen_rt_list_contains(ptr, i64, i64)\n");
    header.push_str("declare ptr @zen_rt_map_new(i64, i64)\n");
    header.push_str("declare i64 @zen_rt_map_len(ptr)\n");
    header.push_str("declare i64 @zen_rt_map_find_idx(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_map_has(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_map_get(ptr, i64)\n");
    header.push_str("declare i64 @zen_rt_map_get_or(ptr, i64, i64)\n");
    header.push_str("declare i64 @zen_rt_map_set(ptr, i64, i64)\n");
    header.push_str("declare i64 @zen_rt_map_remove(ptr, i64)\n");
    header.push_str("declare ptr @zen_rt_map_keys(ptr)\n");
    header.push_str("declare ptr @zen_rt_map_values(ptr)\n");
    header.push_str("declare ptr @zen_rt_read_file(ptr)\n");
    header.push_str("declare i64 @zen_rt_write_file(ptr, ptr)\n");
    header.push_str("declare i64 @zen_rt_file_exists(ptr)\n");
    header.push_str("declare i64 @zen_rt_is_dir(ptr)\n");
    header.push_str("declare ptr @zen_rt_list_dir(ptr)\n");
    header.push_str("declare i64 @zen_rt_create_dir(ptr)\n");
    header.push_str("declare i64 @zen_rt_delete_file(ptr)\n");
    header.push_str("declare i64 @zen_rt_argc()\n");
    header.push_str("declare ptr @zen_rt_argv(i64)\n");
    header.push_str("declare i64 @zen_rt_run_cmd(ptr)\n");
    header.push_str("declare i64 @zen_rt_exit(i64)\n");
    header.push_str("declare i64 @zen_rt_time_ms()\n");
    header.push_str("declare ptr @zen_rt_env_get(ptr)\n");
    header.push_str("declare ptr @zen_rt_read_line()\n");
    header.push_str("declare void @zen_rt_eprint_str(ptr)\n");
    header.push_str("declare void @zen_rt_eprint_i64(i64)\n");
    header.push_str("declare i64 @zen_rt_llvm_compile_obj(ptr, ptr, ptr, i64)\n");
    header.push_str("declare ptr @zen_rt_llvm_version()\n");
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
            ctx.extern_c_abis.contains_key(*name)
                || (!ctx.defined_here.contains_key(*name)
                    && !is_builtin_intrinsic(name)
                    && !ctx.all_structs.contains_key(*name))
        })
        .cloned()
        .collect();
    for k in ctx.extern_c_abis.keys() {
        if !external_names.contains(k) {
            external_names.push(k.clone());
        }
    }
    external_names.sort();
    for ext in external_names {
        let sym = if ext == "main" {
            "zen_user_main".to_string()
        } else {
            sanitize_sym(&ext)
        };
        if let Some(abi) = ctx.extern_c_abis.get(&ext) {
            header.push_str(&format!(
                "declare {} @{}({})\n",
                abi.ret,
                sym,
                abi.params.join(", ")
            ));
        } else if let Some(sig) = ctx.all_sigs.get(&ext) {
            let ptypes: Vec<&str> = sig
                .params
                .iter()
                .map(|t| ir_ty_name(zen_type_to_ir_kind(t)))
                .collect();
            let ret_ll = ir_ty_name(zen_type_to_ir_kind(&sig.ret));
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

pub(super) fn is_builtin_intrinsic(name: &str) -> bool {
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
            | "mapear"
            | "list_map"
            | "filtrar"
            | "list_filter"
            | "reducir"
            | "list_reduce"
            | "cada_uno"
            | "for_each"
            | "contiene"
            | "contains"
            | "map_has"
            | "claves"
            | "keys"
            | "valores"
            | "values"
            | "eliminar"
            | "remove"
            | "obtener_o"
            | "get_or"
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
            | "unir_textos"
            | "str_join"
            | "entero_a_cadena"
            | "int_to_str"
            | "convertir_entero"
            | "parse_int"
            | "decimal_a_cadena"
            | "float_to_str"
            | "convertir_decimal"
            | "parse_float"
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
            | "es_directorio"
            | "is_dir"
            | "listar_dir"
            | "list_dir"
            | "crear_dir"
            | "create_dir"
            | "borrar_archivo"
            | "delete_file"
            | "tiempo_ms"
            | "now_ms"
            | "obtener_env"
            | "get_env"
            | "leer_linea"
            | "read_line"
            | "mostrar_error"
            | "eprint"
            | "llvm_compilar_ir_objeto"
            | "llvm_version_nativa"
    )
}

pub(super) fn sanitize_sym(name: &str) -> String {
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

pub(super) fn coerce_val(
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
        (IrValKind::I64, IrValKind::F64) => {
            out.push_str(&format!("  {} = sitofp i64 {} to double\n", tmp, reg));
        }
        (IrValKind::F64, IrValKind::I64) => {
            out.push_str(&format!("  {} = fptosi double {} to i64\n", tmp, reg));
        }
        (IrValKind::F64, IrValKind::Ptr) => {
            out.push_str(&format!("  {} = fptosi double {} to i64\n", tmp, reg));
            let tmp2 = ctx.next_tmp();
            out.push_str(&format!("  {} = inttoptr i64 {} to ptr\n", tmp2, tmp));
            return tmp2;
        }
        (IrValKind::Ptr, IrValKind::F64) => {
            out.push_str(&format!("  {} = ptrtoint ptr {} to i64\n", tmp, reg));
            let tmp2 = ctx.next_tmp();
            out.push_str(&format!("  {} = sitofp i64 {} to double\n", tmp2, tmp));
            return tmp2;
        }
        _ => return reg.to_string(),
    }
    tmp
}

pub(super) fn pack_slot_i64(
    reg: &str,
    from: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if from == IrValKind::F64 {
        let tmp = ctx.next_tmp();
        out.push_str(&format!("  {} = bitcast double {} to i64\n", tmp, reg));
        tmp
    } else {
        coerce_val(reg, from, IrValKind::I64, out, ctx)
    }
}

pub(super) fn unpack_slot_i64(
    reg: &str,
    to: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if to == IrValKind::F64 {
        let tmp = ctx.next_tmp();
        out.push_str(&format!("  {} = bitcast i64 {} to double\n", tmp, reg));
        tmp
    } else {
        coerce_val(reg, IrValKind::I64, to, out, ctx)
    }
}
