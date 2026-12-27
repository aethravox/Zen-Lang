use std::collections::HashMap;

use crate::core::{Expr, Param, Stmt, ZenType};

use super::closures_ir::emit_closure_lit;
use super::emit_expr::emit_expr;
use super::emit_module::coerce_val;
use super::ir_types::{ir_ty_name, zen_type_to_ir_kind, IrCtx, IrValKind};

fn find_return_expr_ty(stmts: &[Stmt], ctx: &IrCtx) -> Option<ZenType> {
    for stmt in stmts {
        match stmt {
            Stmt::Return { value: Some(e), .. } => {
                let t = ctx.infer_expr_type(e);
                if t != ZenType::Unknown {
                    return Some(t);
                }
            }
            Stmt::If {
                then_body,
                else_body,
                ..
            } => {
                if let Some(t) = find_return_expr_ty(then_body, ctx) {
                    return Some(t);
                }
                if let Some(t) = find_return_expr_ty(else_body, ctx) {
                    return Some(t);
                }
            }
            Stmt::While { body, .. } | Stmt::ForRange { body, .. } | Stmt::ManualBlock { body, .. } => {
                if let Some(t) = find_return_expr_ty(body, ctx) {
                    return Some(t);
                }
            }
            _ => {}
        }
    }
    None
}

fn infer_closure_ret_with_hints(
    body: &[Stmt],
    params: &[Param],
    captures: &[(String, Option<ZenType>)],
    ctx: &mut IrCtx,
) -> ZenType {
    let saved_vars = ctx.var_types.clone();
    let saved_elems = ctx.list_elem_types.clone();
    let saved_maps = ctx.map_types.clone();

    for (cname, cty) in captures {
        if let Some(t) = cty {
            ctx.var_types.entry(cname.clone()).or_insert_with(|| t.clone());
        }
    }
    for p in params {
        if let Some(ref t) = p.ty {
            ctx.var_types.insert(p.name.clone(), t.clone());
            if let ZenType::ListOf(elem) = t {
                ctx.list_elem_types.insert(p.name.clone(), (**elem).clone());
            } else if let ZenType::Map { key, val } = t {
                ctx.map_types
                    .insert(p.name.clone(), ((**key).clone(), (**val).clone()));
            }
        }
    }

    let ret = find_return_expr_ty(body, ctx).unwrap_or(ZenType::Int);
    ctx.var_types = saved_vars;
    ctx.list_elem_types = saved_elems;
    ctx.map_types = saved_maps;
    ret
}

fn emit_hof_callback(
    cb_expr: &Expr,
    param_hints: &[ZenType],
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, Vec<IrValKind>, IrValKind) {
    if let Expr::Closure {
        id,
        params,
        return_type,
        captures,
        body,
        ..
    } = cb_expr
    {
        let patched_params: Vec<Param> = params
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let pty = match &p.ty {
                    Some(t) if *t != ZenType::Unknown => Some(t.clone()),
                    _ => param_hints.get(idx).cloned(),
                };
                Param {
                    name: p.name.clone(),
                    ty: pty,
                    span: p.span,
                }
            })
            .collect();
        let ret_ty = match return_type {
            Some(t) if *t != ZenType::Unknown => t.clone(),
            _ => infer_closure_ret_with_hints(body, &patched_params, captures, ctx),
        };
        let (cell_ptr, cell_kind) = emit_closure_lit(
            *id,
            &patched_params,
            Some(&ret_ty),
            captures,
            body,
            vars,
            out,
            ctx,
        );
        let cell_ptr = coerce_val(&cell_ptr, cell_kind, IrValKind::Ptr, out, ctx);
        let p_kinds = patched_params
            .iter()
            .map(|p| zen_type_to_ir_kind(p.ty.as_ref().unwrap_or(&ZenType::Int)))
            .collect();
        return (cell_ptr, p_kinds, zen_type_to_ir_kind(&ret_ty));
    }

    let cb_ty = ctx.infer_expr_type(cb_expr);
    let (raw, kind) = emit_expr(cb_expr, vars, out, ctx);
    let cell_ptr = coerce_val(&raw, kind, IrValKind::Ptr, out, ctx);
    match cb_ty {
        ZenType::Fn { params, ret } => {
            let p_kinds = params
                .iter()
                .enumerate()
                .map(|(idx, t)| {
                    if *t == ZenType::Unknown {
                        zen_type_to_ir_kind(param_hints.get(idx).unwrap_or(&ZenType::Int))
                    } else {
                        zen_type_to_ir_kind(t)
                    }
                })
                .collect();
            (cell_ptr, p_kinds, zen_type_to_ir_kind(&ret))
        }
        _ => {
            let p_kinds = param_hints.iter().map(zen_type_to_ir_kind).collect();
            (cell_ptr, p_kinds, IrValKind::I64)
        }
    }
}

fn emit_closure_dispatch(
    cell_ptr: &str,
    p_kinds: &[IrValKind],
    ret_kind: IrValKind,
    raw_args: &[(String, IrValKind)],
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    let fn_i64 = ctx.next_tmp();
    out.push_str(&format!("  {} = load i64, ptr {}\n", fn_i64, cell_ptr));
    let fn_ptr = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = inttoptr i64 {} to ptr\n",
        fn_ptr, fn_i64
    ));

    let mut formatted = Vec::with_capacity(1 + raw_args.len());
    formatted.push(format!("ptr {}", cell_ptr));
    for (idx, (reg, rkind)) in raw_args.iter().enumerate() {
        let ek = p_kinds.get(idx).copied().unwrap_or(*rkind);
        let coerced = coerce_val(reg, *rkind, ek, out, ctx);
        formatted.push(format!("{} {}", ir_ty_name(ek), coerced));
    }
    let res = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = call {} {}({})\n",
        res,
        ir_ty_name(ret_kind),
        fn_ptr,
        formatted.join(", ")
    ));
    (res, ret_kind)
}

pub(super) fn emit_collection_call(
    expr: &Expr,
    callee: &str,
    args: &[Expr],
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> Option<(String, IrValKind)> {
    match callee {
        "mapear" | "list_map" | "filtrar" | "list_filter" | "cada_uno" | "for_each" => {
            let list_expr = args.first()?;
            let cb_expr = args.get(1)?;
            let elem_ty = ctx
                .infer_list_elem_type(list_expr)
                .filter(|t| *t != ZenType::Unknown)
                .unwrap_or(ZenType::Int);
            let (l_raw, l_kind) = emit_expr(list_expr, vars, out, ctx);
            let list_ptr = coerce_val(&l_raw, l_kind, IrValKind::Ptr, out, ctx);
            let (cell_ptr, p_kinds, r_kind) =
                emit_hof_callback(cb_expr, &[elem_ty], vars, out, ctx);

            let len_reg = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                len_reg, list_ptr
            ));
            let is_each = matches!(callee, "cada_uno" | "for_each");
            let is_filter = matches!(callee, "filtrar" | "list_filter");
            let out_list = if !is_each {
                let ptr = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call ptr @zen_rt_list_new(i64 {})\n",
                    ptr, len_reg
                ));
                Some(ptr)
            } else {
                None
            };

            let idx_slot = ctx.alloc_entry("i64");
            out.push_str(&format!("  store i64 0, ptr {}\n", idx_slot));
            let l_cond = ctx.next_lbl("hof_cond");
            let l_body = ctx.next_lbl("hof_body");
            let l_end = ctx.next_lbl("hof_end");
            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let cur_i = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur_i, idx_slot));
            let ok = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp slt i64 {}, {}\n", ok, cur_i, len_reg));
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                ok, l_body, l_end
            ));
            out.push_str(&format!("{}:\n", l_body));
            let elem_i64 = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_list_get(ptr {}, i64 {})\n",
                elem_i64, list_ptr, cur_i
            ));
            let (cb_res, cb_kind) = emit_closure_dispatch(
                &cell_ptr,
                &p_kinds,
                r_kind,
                &[(elem_i64.clone(), IrValKind::I64)],
                out,
                ctx,
            );
            let res_i64 = coerce_val(&cb_res, cb_kind, IrValKind::I64, out, ctx);
            if let Some(ref out_ptr) = out_list {
                if is_filter {
                    let keep = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", keep, res_i64));
                    let l_push = ctx.next_lbl("flt_push");
                    let l_skip = ctx.next_lbl("flt_skip");
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        keep, l_push, l_skip
                    ));
                    out.push_str(&format!("{}:\n", l_push));
                    let ign = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_list_push(ptr {}, i64 {})\n",
                        ign, out_ptr, elem_i64
                    ));
                    out.push_str(&format!("  br label %{}\n", l_skip));
                    out.push_str(&format!("{}:\n", l_skip));
                } else {
                    let ign = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call i64 @zen_rt_list_push(ptr {}, i64 {})\n",
                        ign, out_ptr, res_i64
                    ));
                }
            }
            let next_i = ctx.next_tmp();
            out.push_str(&format!("  {} = add i64 {}, 1\n", next_i, cur_i));
            out.push_str(&format!("  store i64 {}, ptr {}\n", next_i, idx_slot));
            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_end));

            if let Some(out_ptr) = out_list {
                Some((out_ptr, IrValKind::Ptr))
            } else {
                Some((len_reg, IrValKind::I64))
            }
        }
        "reducir" | "list_reduce" => {
            let list_expr = args.first()?;
            let init_expr = args.get(1)?;
            let cb_expr = args.get(2)?;
            let elem_ty = ctx
                .infer_list_elem_type(list_expr)
                .filter(|t| *t != ZenType::Unknown)
                .unwrap_or(ZenType::Int);
            let init_ty = {
                let t = ctx.infer_expr_type(init_expr);
                if t == ZenType::Unknown {
                    ZenType::Int
                } else {
                    t
                }
            };
            let (l_raw, l_kind) = emit_expr(list_expr, vars, out, ctx);
            let list_ptr = coerce_val(&l_raw, l_kind, IrValKind::Ptr, out, ctx);
            let (init_raw, init_kind) = emit_expr(init_expr, vars, out, ctx);
            let (cell_ptr, p_kinds, r_kind) =
                emit_hof_callback(cb_expr, &[init_ty, elem_ty], vars, out, ctx);

            let acc_kind = if init_kind == IrValKind::Ptr || r_kind == IrValKind::Ptr {
                IrValKind::Ptr
            } else if init_kind == IrValKind::F64 || r_kind == IrValKind::F64 {
                IrValKind::F64
            } else {
                IrValKind::I64
            };
            let acc_ll = ir_ty_name(acc_kind);
            let acc_init = coerce_val(&init_raw, init_kind, acc_kind, out, ctx);
            let acc_slot = ctx.alloc_entry(acc_ll);
            out.push_str(&format!("  store {} {}, ptr {}\n", acc_ll, acc_init, acc_slot));

            let len_reg = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                len_reg, list_ptr
            ));
            let idx_slot = ctx.alloc_entry("i64");
            out.push_str(&format!("  store i64 0, ptr {}\n", idx_slot));

            let l_cond = ctx.next_lbl("red_cond");
            let l_body = ctx.next_lbl("red_body");
            let l_end = ctx.next_lbl("red_end");
            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let cur_i = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur_i, idx_slot));
            let ok = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp slt i64 {}, {}\n", ok, cur_i, len_reg));
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                ok, l_body, l_end
            ));
            out.push_str(&format!("{}:\n", l_body));
            let acc_cur = ctx.next_tmp();
            out.push_str(&format!("  {} = load {}, ptr {}\n", acc_cur, acc_ll, acc_slot));
            let elem_i64 = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_list_get(ptr {}, i64 {})\n",
                elem_i64, list_ptr, cur_i
            ));
            let (next_acc_raw, next_acc_kind) = emit_closure_dispatch(
                &cell_ptr,
                &p_kinds,
                r_kind,
                &[(acc_cur, acc_kind), (elem_i64, IrValKind::I64)],
                out,
                ctx,
            );
            let next_acc = coerce_val(&next_acc_raw, next_acc_kind, acc_kind, out, ctx);
            out.push_str(&format!("  store {} {}, ptr {}\n", acc_ll, next_acc, acc_slot));
            let next_i = ctx.next_tmp();
            out.push_str(&format!("  {} = add i64 {}, 1\n", next_i, cur_i));
            out.push_str(&format!("  store i64 {}, ptr {}\n", next_i, idx_slot));
            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_end));

            let final_acc = ctx.next_tmp();
            out.push_str(&format!("  {} = load {}, ptr {}\n", final_acc, acc_ll, acc_slot));
            Some((final_acc, acc_kind))
        }
        "contiene" | "contains" | "map_has" => {
            let target = args.first()?;
            let key = args.get(1)?;
            let is_map = ctx.infer_map_types(target).is_some() || ctx.infer_expr_type(target).is_map();
            let (t_raw, t_kind) = emit_expr(target, vars, out, ctx);
            let t_ptr = coerce_val(&t_raw, t_kind, IrValKind::Ptr, out, ctx);
            let (k_raw, k_kind) = emit_expr(key, vars, out, ctx);
            let k_i64 = coerce_val(&k_raw, k_kind, IrValKind::I64, out, ctx);
            let res = ctx.next_tmp();
            if is_map {
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_map_has(ptr {}, i64 {})\n",
                    res, t_ptr, k_i64
                ));
            } else {
                let elem_is_str = matches!(ctx.infer_list_elem_type(target), Some(ZenType::Str))
                    || ctx.infer_expr_type(key) == ZenType::Str;
                let flag = if elem_is_str { 1 } else { 0 };
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_contains(ptr {}, i64 {}, i64 {})\n",
                    res, t_ptr, k_i64, flag
                ));
            }
            Some((res, IrValKind::I64))
        }
        "claves" | "keys" => {
            let (m_raw, m_kind) = emit_expr(args.first()?, vars, out, ctx);
            let m_ptr = coerce_val(&m_raw, m_kind, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_map_keys(ptr {})\n",
                res, m_ptr
            ));
            Some((res, IrValKind::Ptr))
        }
        "valores" | "values" => {
            let (m_raw, m_kind) = emit_expr(args.first()?, vars, out, ctx);
            let m_ptr = coerce_val(&m_raw, m_kind, IrValKind::Ptr, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_map_values(ptr {})\n",
                res, m_ptr
            ));
            Some((res, IrValKind::Ptr))
        }
        "eliminar" | "remove" => {
            let (m_raw, m_kind) = emit_expr(args.first()?, vars, out, ctx);
            let m_ptr = coerce_val(&m_raw, m_kind, IrValKind::Ptr, out, ctx);
            let (k_raw, k_kind) = emit_expr(args.get(1)?, vars, out, ctx);
            let k_i64 = coerce_val(&k_raw, k_kind, IrValKind::I64, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_map_remove(ptr {}, i64 {})\n",
                res, m_ptr, k_i64
            ));
            Some((res, IrValKind::I64))
        }
        "obtener_o" | "get_or" => {
            let ret_ty = ctx.infer_expr_type(expr);
            let ret_kind = zen_type_to_ir_kind(&ret_ty);
            let (m_raw, m_kind) = emit_expr(args.first()?, vars, out, ctx);
            let m_ptr = coerce_val(&m_raw, m_kind, IrValKind::Ptr, out, ctx);
            let (k_raw, k_kind) = emit_expr(args.get(1)?, vars, out, ctx);
            let k_i64 = coerce_val(&k_raw, k_kind, IrValKind::I64, out, ctx);
            let (d_raw, d_kind) = emit_expr(args.get(2)?, vars, out, ctx);
            let d_i64 = coerce_val(&d_raw, d_kind, IrValKind::I64, out, ctx);
            let res = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @zen_rt_map_get_or(ptr {}, i64 {}, i64 {})\n",
                res, m_ptr, k_i64, d_i64
            ));
            let coerced = coerce_val(&res, IrValKind::I64, ret_kind, out, ctx);
            Some((coerced, ret_kind))
        }
        _ => None,
    }
}
