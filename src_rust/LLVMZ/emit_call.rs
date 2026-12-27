use std::collections::HashMap;

use crate::core::{Expr, ZenType};

use super::closures_ir::emit_indirect_call;
use super::collections_ir::emit_collection_call;
use super::emit_expr::emit_expr;
use super::emit_module::{coerce_val, is_builtin_intrinsic, pack_slot_i64, sanitize_sym, unpack_slot_i64};
use super::ir_types::{ir_ty_name, zen_type_to_ir_kind, IrCtx, IrValKind};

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

pub(super) fn emit_expr_call(
    expr: &Expr,
    callee: &str,
    args: &[Expr],
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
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
            let is_map = ctx.infer_map_types(arg0).is_some() || arg_ty.is_map();
            let (r0, k0) = emit_expr(arg0, vars, out, ctx);
            let p0 = coerce_val(&r0, k0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            if arg_ty == ZenType::Str {
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_strlen(ptr {})\n",
                    res, p0
                ));
            } else if is_map {
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_map_len(ptr {})\n",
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

    if let Some(res) = emit_collection_call(expr, callee, args, vars, out, ctx) {
        return res;
    }

    let mut arg_regs = Vec::new();
    for a in args {
        arg_regs.push(emit_expr(a, vars, out, ctx));
    }

    // 3. Self-hosting List, Text, File, CLI & Process intrinsics
    match callee {
        "agregar_elemento" | "list_push" => {
            if let (Some(Expr::Var(lname, _)), Some(val_expr)) = (args.first(), args.get(1)) {
                let ety = ctx.infer_expr_type(val_expr);
                if ety != ZenType::Unknown {
                    ctx.list_elem_types.entry(lname.clone()).or_insert(ety);
                }
            }
            let target_elem_kind = args
                .first()
                .and_then(|a| ctx.infer_list_elem_type(a))
                .map(|t| zen_type_to_ir_kind(&t));
            let lp = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let val = if let Some((r, k)) = arg_regs.get(1) {
                if target_elem_kind == Some(IrValKind::F64) && *k == IrValKind::I64 {
                    let f = coerce_val(r, *k, IrValKind::F64, out, ctx);
                    pack_slot_i64(&f, IrValKind::F64, out, ctx)
                } else {
                    pack_slot_i64(r, *k, out, ctx)
                }
            } else {
                "0".to_string()
            };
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
            let coerced = unpack_slot_i64(&res, elem_kind, out, ctx);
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
        "es_directorio" | "is_dir" => {
            let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_is_dir(ptr {})\n",
                res, p
            ));
            return (res, IrValKind::I64);
        }
        "listar_dir" | "list_dir" => {
            let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_list_dir(ptr {})\n",
                res, p
            ));
            return (res, IrValKind::Ptr);
        }
        "crear_dir" | "create_dir" => {
            let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_create_dir(ptr {})\n",
                res, p
            ));
            return (res, IrValKind::I64);
        }
        "borrar_archivo" | "delete_file" => {
            let p = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_delete_file(ptr {})\n",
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
        "unir_textos" | "str_join" => {
            let lst = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_str_join(ptr {})\n", res, lst));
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
        "decimal_a_cadena" | "float_to_str" => {
            let x = arg_as(&arg_regs, 0, IrValKind::F64, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_f64_to_str(double {})\n",
                res, x
            ));
            return (res, IrValKind::Ptr);
        }
        "convertir_decimal" | "parse_float" => {
            let s = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call double @zen_rt_parse_f64(ptr {})\n",
                res, s
            ));
            return (res, IrValKind::F64);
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
        "tiempo_ms" | "now_ms" => {
            let res = ctx.next_tmp();
            out.push_str(&format!("  {} = call i64 @zen_rt_time_ms()\n", res));
            return (res, IrValKind::I64);
        }
        "obtener_env" | "get_env" => {
            let key = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_env_get(ptr {})\n", res, key));
            return (res, IrValKind::Ptr);
        }
        "leer_linea" | "read_line" => {
            let res = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_read_line()\n", res));
            return (res, IrValKind::Ptr);
        }
        "mostrar_error" | "eprint" => {
            if let Some((reg, kind)) = arg_regs.first() {
                if *kind == IrValKind::Ptr {
                    out.push_str(&format!("  call void @zen_rt_eprint_str(ptr {})\n", reg));
                } else if *kind == IrValKind::F64 {
                    let s = ctx.next_tmp();
                    out.push_str(&format!("  {} = call ptr @zen_rt_f64_to_str(double {})\n", s, reg));
                    out.push_str(&format!("  call void @zen_rt_eprint_str(ptr {})\n", s));
                    out.push_str(&format!("  call void @zen_rt_free(ptr {})\n", s));
                } else {
                    let v = coerce_val(reg, *kind, IrValKind::I64, out, ctx);
                    out.push_str(&format!("  call void @zen_rt_eprint_i64(i64 {})\n", v));
                }
            }
            return ("0".to_string(), IrValKind::I64);
        }
        "llvm_compilar_ir_objeto" => {
            let ir = arg_as(&arg_regs, 0, IrValKind::Ptr, out, ctx);
            let obj = arg_as(&arg_regs, 1, IrValKind::Ptr, out, ctx);
            let tri = arg_as(&arg_regs, 2, IrValKind::Ptr, out, ctx);
            let flg = arg_as(&arg_regs, 3, IrValKind::I64, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_llvm_compile_obj(ptr {}, ptr {}, ptr {}, i64 {})\n",
                res, ir, obj, tri, flg
            ));
            return (res, IrValKind::I64);
        }
        "llvm_version_nativa" => {
            let res = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_llvm_version()\n", res));
            return (res, IrValKind::Ptr);
        }
        _ => {}
    }

    // 4. VGZ Window intrinsics
    let mapped_vgz = match callee {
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

    if vars.contains_key(callee) && !ctx.all_structs.contains_key(callee) {
        return emit_indirect_call(
            &Expr::Var(callee.to_string(), expr.span()),
            args,
            vars,
            out,
            ctx,
        );
    }

    // 4b. C FFI external functions (`externo` / `extern`)
    if let Some(abi) = ctx.extern_c_abis.get(callee).cloned() {
        let sym = sanitize_sym(callee);
        let mut formatted_args = Vec::with_capacity(args.len());
        for (idx, (r, k)) in arg_regs.into_iter().enumerate() {
            let c_ty = abi
                .params
                .get(idx)
                .map(|s| s.as_str())
                .unwrap_or_else(|| ir_ty_name(k));
            match c_ty {
                "i8" | "i16" | "i32" => {
                    let i64_r = coerce_val(&r, k, IrValKind::I64, out, ctx);
                    let trunc = ctx.next_tmp();
                    out.push_str(&format!("  {} = trunc i64 {} to {}\n", trunc, i64_r, c_ty));
                    formatted_args.push(format!("{} {}", c_ty, trunc));
                }
                "i64" => {
                    let i64_r = coerce_val(&r, k, IrValKind::I64, out, ctx);
                    formatted_args.push(format!("i64 {}", i64_r));
                }
                "float" => {
                    let d_r = coerce_val(&r, k, IrValKind::F64, out, ctx);
                    let f_r = ctx.next_tmp();
                    out.push_str(&format!("  {} = fptrunc double {} to float\n", f_r, d_r));
                    formatted_args.push(format!("float {}", f_r));
                }
                "double" => {
                    let d_r = coerce_val(&r, k, IrValKind::F64, out, ctx);
                    formatted_args.push(format!("double {}", d_r));
                }
                "ptr" => {
                    let p_r = coerce_val(&r, k, IrValKind::Ptr, out, ctx);
                    formatted_args.push(format!("ptr {}", p_r));
                }
                _ => {
                    formatted_args.push(format!("{} {}", ir_ty_name(k), r));
                }
            }
        }
        return match abi.ret.as_str() {
            "void" => {
                out.push_str(&format!(
                    "  call void @{}({})\n",
                    sym,
                    formatted_args.join(", ")
                ));
                ("0".to_string(), IrValKind::I64)
            }
            "i8" | "i16" | "i32" => {
                let raw = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call {} @{}({})\n",
                    raw,
                    abi.ret,
                    sym,
                    formatted_args.join(", ")
                ));
                let ext_op = if abi.ret_unsigned { "zext" } else { "sext" };
                let ext = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = {} {} {} to i64\n",
                    ext, ext_op, abi.ret, raw
                ));
                (ext, IrValKind::I64)
            }
            "float" => {
                let raw = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call float @{}({})\n",
                    raw,
                    sym,
                    formatted_args.join(", ")
                ));
                let dv = ctx.next_tmp();
                out.push_str(&format!("  {} = fpext float {} to double\n", dv, raw));
                (dv, IrValKind::F64)
            }
            "double" => {
                let raw = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call double @{}({})\n",
                    raw,
                    sym,
                    formatted_args.join(", ")
                ));
                (raw, IrValKind::F64)
            }
            "ptr" => {
                let raw = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call ptr @{}({})\n",
                    raw,
                    sym,
                    formatted_args.join(", ")
                ));
                (raw, IrValKind::Ptr)
            }
            _ => {
                let raw = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @{}({})\n",
                    raw,
                    sym,
                    formatted_args.join(", ")
                ));
                (raw, IrValKind::I64)
            }
        };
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
