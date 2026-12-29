use std::collections::HashMap;

use crate::core::{Expr, ZenType};

use super::closures_ir::{emit_closure_lit, emit_fn_ref_cell, emit_indirect_call};
use super::emit_call::emit_expr_call;
use super::emit_expr_ops::{emit_binary_expr, emit_unary_expr};
use super::emit_module::{coerce_val, is_builtin_intrinsic, pack_slot_i64, unpack_slot_i64};
use super::ir_types::{ir_ty_name, zen_type_to_ir_kind, IrCtx, IrValKind};

pub(super) fn emit_expr(
    expr: &Expr,
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    match expr {
        Expr::Int(v, _) => (v.to_string(), IrValKind::I64),
        Expr::Float(v, _) => (format!("0x{:016X}", v.to_bits()), IrValKind::F64),
        Expr::Bool(b, _) => (if *b { "1" } else { "0" }.to_string(), IrValKind::I64),
        Expr::Str(s, _) => {
            let (name, _) = ctx.add_str(s);
            (name, IrValKind::Ptr)
        }
        Expr::Var(name, _) => {
            if let Some((slot, kind)) = vars.get(name).cloned() {
                let reg = ctx.next_tmp();
                let llty = ir_ty_name(kind);
                out.push_str(&format!("  {} = load {}, ptr {}\n", reg, llty, slot));
                (reg, kind)
            } else if ctx.all_sigs.contains_key(name)
                && !ctx.all_structs.contains_key(name)
                && !is_builtin_intrinsic(name)
            {
                emit_fn_ref_cell(name, out, ctx)
            } else {
                ("0".to_string(), IrValKind::I64)
            }
        }
        Expr::ListLit(items, _) => {
            let init_cap = items.len().max(8) as i64;
            let list_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_list_new(i64 {})\n",
                list_ptr, init_cap
            ));
            for item in items {
                let (val_reg, kind) = emit_expr(item, vars, out, ctx);
                let val_i64 = pack_slot_i64(&val_reg, kind, out, ctx);
                let ign = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_push(ptr {}, i64 {})\n",
                    ign, list_ptr, val_i64
                ));
            }
            (list_ptr, IrValKind::Ptr)
        }
        Expr::MapLit {
            entries, key_ty, ..
        } => {
            let init_cap = entries.len().max(8) as i64;
            let key_is_str = matches!(key_ty, Some(ZenType::Str))
                || entries
                    .first()
                    .map(|(k, _)| ctx.infer_expr_type(k) == ZenType::Str)
                    .unwrap_or(false);
            let flag = if key_is_str { 1 } else { 0 };
            let map_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @zen_rt_map_new(i64 {}, i64 {})\n",
                map_ptr, init_cap, flag
            ));
            for (k_expr, v_expr) in entries {
                let (kr, kk) = emit_expr(k_expr, vars, out, ctx);
                let ki = pack_slot_i64(&kr, kk, out, ctx);
                let (vr, vk) = emit_expr(v_expr, vars, out, ctx);
                let vi = pack_slot_i64(&vr, vk, out, ctx);
                let ign = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_map_set(ptr {}, i64 {}, i64 {})\n",
                    ign, map_ptr, ki, vi
                ));
            }
            (map_ptr, IrValKind::Ptr)
        }
        Expr::Index { target, index, .. } => {
            let elem_ty = ctx.infer_expr_type(expr);
            let elem_kind = zen_type_to_ir_kind(&elem_ty);
            let is_map = ctx.infer_map_types(target).is_some() || ctx.infer_expr_type(target).is_map();
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let (i_reg_raw, i_kind) = emit_expr(index, vars, out, ctx);
            let i_reg = coerce_val(&i_reg_raw, i_kind, IrValKind::I64, out, ctx);
            if t_kind != IrValKind::Ptr {
                return ("0".to_string(), IrValKind::I64);
            }
            let loaded = ctx.next_tmp();
            let rt_fn = if is_map {
                "zen_rt_map_get"
            } else {
                "zen_rt_list_get"
            };
            out.push_str(&format!(
                "  {} = call i64 @{}(ptr {}, i64 {})\n",
                loaded, rt_fn, t_reg, i_reg
            ));
            let coerced = unpack_slot_i64(&loaded, elem_kind, out, ctx);
            (coerced, elem_kind)
        }
        Expr::FieldAccess { target, field, .. } => {
            let target_ty = ctx.infer_expr_type(target);
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let t_ptr = coerce_val(&t_reg, t_kind, IrValKind::Ptr, out, ctx);
            let (field_idx, field_kind, _) = ctx.resolve_struct_field(&target_ty, field);
            let f_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
                f_ptr, t_ptr, field_idx
            ));
            let llty = ir_ty_name(field_kind);
            let loaded = ctx.next_tmp();
            out.push_str(&format!("  {} = load {}, ptr {}\n", loaded, llty, f_ptr));
            (loaded, field_kind)
        }
        Expr::Alloc { size, .. } => {
            let (sz_raw, sz_kind) = emit_expr(size, vars, out, ctx);
            let sz = coerce_val(&sz_raw, sz_kind, IrValKind::I64, out, ctx);
            let reg = ctx.next_tmp();
            out.push_str(&format!("  {} = call ptr @zen_rt_alloc(i64 {})\n", reg, sz));
            (reg, IrValKind::Ptr)
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            let res_ty = ctx.infer_expr_type(then_expr);
            let res_kind = zen_type_to_ir_kind(&res_ty);
            let res_llty = ir_ty_name(res_kind);
            let slot = ctx.alloc_entry(res_llty);
            let (c_raw, ck) = emit_expr(cond, vars, out, ctx);
            let cb = ctx.next_tmp();
            if ck == IrValKind::F64 {
                out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", cb, c_raw));
            } else {
                let c_i64 = coerce_val(&c_raw, ck, IrValKind::I64, out, ctx);
                out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", cb, c_i64));
            }
            let l_then = ctx.next_lbl("tern_then");
            let l_else = ctx.next_lbl("tern_else");
            let l_end = ctx.next_lbl("tern_end");
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                cb, l_then, l_else
            ));
            out.push_str(&format!("{}:\n", l_then));
            let (t_raw, tk) = emit_expr(then_expr, vars, out, ctx);
            let t_val = coerce_val(&t_raw, tk, res_kind, out, ctx);
            out.push_str(&format!("  store {} {}, ptr {}\n", res_llty, t_val, slot));
            out.push_str(&format!("  br label %{}\n", l_end));
            out.push_str(&format!("{}:\n", l_else));
            let (e_raw, ek) = emit_expr(else_expr, vars, out, ctx);
            let e_val = coerce_val(&e_raw, ek, res_kind, out, ctx);
            out.push_str(&format!("  store {} {}, ptr {}\n", res_llty, e_val, slot));
            out.push_str(&format!("  br label %{}\n", l_end));
            out.push_str(&format!("{}:\n", l_end));
            let loaded = ctx.next_tmp();
            out.push_str(&format!("  {} = load {}, ptr {}\n", loaded, res_llty, slot));
            (loaded, res_kind)
        }
        Expr::Unary { op, expr, .. } => emit_unary_expr(op, expr, vars, out, ctx),
        Expr::Borrow { expr, .. } => emit_expr(expr, vars, out, ctx),
        Expr::Binary {
            op, left, right, ..
        } => emit_binary_expr(op, left, right, vars, out, ctx),
        Expr::Call { callee, args, .. } => emit_expr_call(expr, callee, args, vars, out, ctx),
        Expr::CallExpr { callee, args, .. } => emit_indirect_call(callee, args, vars, out, ctx),
        Expr::Closure {
            id,
            params,
            return_type,
            captures,
            body,
            ..
        } => emit_closure_lit(
            *id,
            params,
            return_type.as_ref(),
            captures,
            body,
            vars,
            out,
            ctx,
        ),
    }
}
