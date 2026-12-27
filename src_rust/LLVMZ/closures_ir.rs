use std::collections::HashMap;

use crate::core::{Expr, Param, Stmt, ZenType};

use super::emit_expr::emit_expr;
use super::emit_module::{coerce_val, is_builtin_intrinsic, sanitize_sym};
use super::emit_stmt::emit_stmt;
use super::ir_types::{ir_ty_name, zen_type_to_ir_kind, IrCtx, IrValKind};

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_closure_lit(
    id: usize,
    params: &[Param],
    return_type: Option<&ZenType>,
    captures: &[(String, Option<ZenType>)],
    body: &[Stmt],
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    let mut cap_kinds = Vec::with_capacity(captures.len());
    let mut cap_tys = Vec::with_capacity(captures.len());
    let mut cap_i64_regs = Vec::with_capacity(captures.len());

    for (cname, cty_opt) in captures {
        if let Some((slot, kind)) = vars.get(cname).cloned() {
            let loaded = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = load {}, ptr {}\n",
                loaded,
                ir_ty_name(kind),
                slot
            ));
            let reg_i64 = coerce_val(&loaded, kind, IrValKind::I64, out, ctx);
            let ty = ctx
                .var_types
                .get(cname)
                .cloned()
                .or_else(|| cty_opt.clone())
                .unwrap_or(match kind {
                    IrValKind::Ptr => ZenType::Ptr,
                    IrValKind::F64 => ZenType::Float,
                    IrValKind::I64 => ZenType::Int,
                });
            cap_kinds.push(kind);
            cap_tys.push(ty);
            cap_i64_regs.push(reg_i64);
        } else if ctx.all_sigs.contains_key(cname)
            && !ctx.all_structs.contains_key(cname)
            && !is_builtin_intrinsic(cname)
        {
            let (cell, kind) = emit_fn_ref_cell(cname, out, ctx);
            let reg_i64 = coerce_val(&cell, kind, IrValKind::I64, out, ctx);
            let sig = ctx.all_sigs.get(cname).unwrap();
            cap_kinds.push(IrValKind::Ptr);
            cap_tys.push(ZenType::Fn {
                params: sig.params.clone(),
                ret: Box::new(sig.ret.clone()),
            });
            cap_i64_regs.push(reg_i64);
        } else {
            cap_kinds.push(IrValKind::I64);
            cap_tys.push(cty_opt.clone().unwrap_or(ZenType::Int));
            cap_i64_regs.push("0".to_string());
        }
    }

    let closure_sym = format!("__zen_closure_{}", id);
    if ctx.emitted_closures.insert(id) {
        let saved_allocas = std::mem::take(&mut ctx.entry_allocas);
        let saved_var_types = ctx.var_types.clone();
        let saved_list_elems = ctx.list_elem_types.clone();
        let saved_map_types = ctx.map_types.clone();
        let saved_loops = std::mem::take(&mut ctx.loop_stack);

        ctx.var_types.clear();

        let ret_ty = return_type
            .filter(|t| **t != ZenType::Unknown)
            .cloned()
            .unwrap_or(ZenType::Int);
        let ret_kind = zen_type_to_ir_kind(&ret_ty);
        let ret_ll = ir_ty_name(ret_kind);

        let mut sig_parts = vec!["ptr %__env".to_string()];
        for p in params {
            let pty = p.ty.clone().unwrap_or(ZenType::Int);
            let pll = ir_ty_name(zen_type_to_ir_kind(&pty));
            sig_parts.push(format!("{} %arg_{}", pll, sanitize_sym(&p.name)));
        }

        let mut fn_body = String::new();
        let mut c_vars: HashMap<String, (String, IrValKind)> = HashMap::new();

        for (idx, (cname, _)) in captures.iter().enumerate() {
            let kind = cap_kinds[idx];
            let llty = ir_ty_name(kind);
            let cty = cap_tys[idx].clone();
            let gep = ctx.next_tmp();
            fn_body.push_str(&format!(
                "  {} = getelementptr inbounds i64, ptr %__env, i64 {}\n",
                gep,
                idx + 1
            ));
            let raw_i64 = ctx.next_tmp();
            fn_body.push_str(&format!("  {} = load i64, ptr {}\n", raw_i64, gep));
            let val_reg = coerce_val(&raw_i64, IrValKind::I64, kind, &mut fn_body, ctx);
            let slot = ctx.alloc_entry(llty);
            fn_body.push_str(&format!("  store {} {}, ptr {}\n", llty, val_reg, slot));
            c_vars.insert(cname.clone(), (slot, kind));
            ctx.var_types.insert(cname.clone(), cty);
            if let Some(elem_ty) = saved_list_elems.get(cname) {
                ctx.list_elem_types.insert(cname.clone(), elem_ty.clone());
            }
            if let Some(kv_ty) = saved_map_types.get(cname) {
                ctx.map_types.insert(cname.clone(), kv_ty.clone());
            }
        }

        for p in params {
            let sname = sanitize_sym(&p.name);
            let pty = p.ty.clone().unwrap_or(ZenType::Int);
            let kind = zen_type_to_ir_kind(&pty);
            let llty = ir_ty_name(kind);
            let slot = ctx.alloc_entry(llty);
            fn_body.push_str(&format!("  store {} %arg_{}, ptr {}\n", llty, sname, slot));
            c_vars.insert(p.name.clone(), (slot, kind));
            if let ZenType::ListOf(ref elem) = pty {
                ctx.list_elem_types
                    .insert(p.name.clone(), (**elem).clone());
            } else if let ZenType::Map { ref key, ref val } = pty {
                ctx.map_types
                    .insert(p.name.clone(), ((**key).clone(), (**val).clone()));
            }
            ctx.var_types.insert(p.name.clone(), pty);
        }

        let mut returned = false;
        for s in body {
            if emit_stmt(s, &mut c_vars, &mut fn_body, ctx, Some(ret_kind)) {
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

        let mut def = format!(
            "define internal {} @{}({}) {{\nentry:\n",
            ret_ll,
            closure_sym,
            sig_parts.join(", ")
        );
        def.push_str(&ctx.entry_allocas);
        def.push_str(&fn_body);
        def.push_str("}\n");
        ctx.closure_defs.push(def);

        ctx.entry_allocas = saved_allocas;
        ctx.var_types = saved_var_types;
        ctx.list_elem_types = saved_list_elems;
        ctx.map_types = saved_map_types;
        ctx.loop_stack = saved_loops;
    }

    let n_slots = 1 + captures.len();
    let cell_ptr = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = call ptr @zen_rt_alloc(i64 {})\n",
        cell_ptr,
        n_slots * 8
    ));
    let fp_i64 = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = ptrtoint ptr @{} to i64\n",
        fp_i64, closure_sym
    ));
    out.push_str(&format!("  store i64 {}, ptr {}\n", fp_i64, cell_ptr));

    for (idx, reg_i64) in cap_i64_regs.iter().enumerate() {
        let slot_ptr = ctx.next_tmp();
        out.push_str(&format!(
            "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
            slot_ptr,
            cell_ptr,
            idx + 1
        ));
        out.push_str(&format!("  store i64 {}, ptr {}\n", reg_i64, slot_ptr));
    }

    (cell_ptr, IrValKind::Ptr)
}

pub(super) fn emit_fn_ref_cell(
    name: &str,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    let target_sym = if name == "main" {
        "zen_user_main".to_string()
    } else {
        sanitize_sym(name)
    };
    let wrap_sym = format!("__zen_fnwrap_{}", target_sym);
    if ctx.emitted_fn_wraps.insert(name.to_string()) {
        let sig = ctx.all_sigs.get(name).cloned();
        let ret_kind = sig
            .as_ref()
            .map(|s| zen_type_to_ir_kind(&s.ret))
            .unwrap_or(IrValKind::I64);
        let ret_ll = ir_ty_name(ret_kind);
        let params = sig.map(|s| s.params).unwrap_or_default();
        let mut sig_parts = vec!["ptr %__env".to_string()];
        let mut call_args = Vec::with_capacity(params.len());
        for (idx, pty) in params.iter().enumerate() {
            let pll = ir_ty_name(zen_type_to_ir_kind(pty));
            sig_parts.push(format!("{} %a{}", pll, idx));
            call_args.push(format!("{} %a{}", pll, idx));
        }
        let def = format!(
            "define internal {} @{}({}) {{\nentry:\n  %res = call {} @{}({})\n  ret {} %res\n}}\n",
            ret_ll,
            wrap_sym,
            sig_parts.join(", "),
            ret_ll,
            target_sym,
            call_args.join(", "),
            ret_ll
        );
        ctx.closure_defs.push(def);
    }

    let cell_ptr = ctx.next_tmp();
    out.push_str(&format!("  {} = call ptr @zen_rt_alloc(i64 8)\n", cell_ptr));
    let fp_i64 = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = ptrtoint ptr @{} to i64\n",
        fp_i64, wrap_sym
    ));
    out.push_str(&format!("  store i64 {}, ptr {}\n", fp_i64, cell_ptr));
    (cell_ptr, IrValKind::Ptr)
}

pub(super) fn emit_indirect_call(
    callee: &Expr,
    args: &[Expr],
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    let callee_ty = ctx.infer_expr_type(callee);
    let (c_raw, c_kind) = emit_expr(callee, vars, out, ctx);
    let cell_ptr = coerce_val(&c_raw, c_kind, IrValKind::Ptr, out, ctx);

    let mut arg_regs = Vec::with_capacity(args.len());
    for a in args {
        arg_regs.push(emit_expr(a, vars, out, ctx));
    }

    let fn_sig = match callee_ty {
        ZenType::Fn { params, ret } => Some((params, *ret)),
        _ => None,
    };
    let ret_kind = fn_sig
        .as_ref()
        .map(|(_, r)| zen_type_to_ir_kind(r))
        .unwrap_or(IrValKind::I64);
    let ret_ll = ir_ty_name(ret_kind);

    let fn_i64 = ctx.next_tmp();
    out.push_str(&format!("  {} = load i64, ptr {}\n", fn_i64, cell_ptr));
    let fn_ptr = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = inttoptr i64 {} to ptr\n",
        fn_ptr, fn_i64
    ));

    let mut formatted_args = Vec::with_capacity(1 + arg_regs.len());
    formatted_args.push(format!("ptr {}", cell_ptr));
    for (idx, (r, k)) in arg_regs.into_iter().enumerate() {
        let expected_kind = fn_sig
            .as_ref()
            .and_then(|(ps, _)| ps.get(idx))
            .map(zen_type_to_ir_kind)
            .unwrap_or(k);
        let final_r = coerce_val(&r, k, expected_kind, out, ctx);
        formatted_args.push(format!("{} {}", ir_ty_name(expected_kind), final_r));
    }

    let res = ctx.next_tmp();
    out.push_str(&format!(
        "  {} = call {} {}({})\n",
        res,
        ret_ll,
        fn_ptr,
        formatted_args.join(", ")
    ));
    (res, ret_kind)
}
