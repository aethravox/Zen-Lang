use std::collections::HashMap;

use crate::core::{Stmt, ZenType};

use super::emit_expr::emit_expr;
use super::emit_module::{coerce_val, pack_slot_i64};
use super::ir_types::{ir_ty_name, zen_type_to_ir_kind, IrCtx, IrValKind};

pub(super) fn emit_stmt(
    stmt: &Stmt,
    vars: &mut HashMap<String, (String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
    fn_ret_kind: Option<IrValKind>,
) -> bool {
    match stmt {
        Stmt::LanguageSwitch { .. }
        | Stmt::PlatformDirective { .. }
        | Stmt::RegisterDirective { .. }
        | Stmt::MemorySwitch { .. } => false,
        Stmt::ManualBlock { body, .. } => {
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    return true;
                }
            }
            false
        }
        Stmt::Assign {
            name, ty, value, ..
        } => {
            let inferred_raw = ctx.infer_expr_type(value);
            if let Some(ZenType::ListOf(elem)) = ty {
                ctx.list_elem_types.insert(name.clone(), (**elem).clone());
            } else if let Some(elem_ty) = ctx.infer_list_elem_type(value) {
                if elem_ty != ZenType::Unknown {
                    ctx.list_elem_types.insert(name.clone(), elem_ty);
                }
            }
            if let Some(ZenType::Map { key, val }) = ty {
                ctx.map_types
                    .insert(name.clone(), ((**key).clone(), (**val).clone()));
            } else if let Some(kv) = ctx.infer_map_types(value) {
                ctx.map_types.insert(name.clone(), kv);
            }
            let final_ty = if let Some(explicit) = ty {
                explicit.clone()
            } else if inferred_raw == ZenType::Unknown {
                ctx.var_types.get(name).cloned().unwrap_or(ZenType::Int)
            } else {
                inferred_raw
            };
            ctx.var_types.insert(name.clone(), final_ty.clone());
            let patched_value;
            let value_ref = if let (
                ZenType::Map { key, val },
                crate::core::Expr::MapLit {
                    entries,
                    key_ty,
                    val_ty,
                    span,
                },
            ) = (&final_ty, value)
            {
                if key_ty.is_none() || val_ty.is_none() {
                    patched_value = crate::core::Expr::MapLit {
                        entries: entries.clone(),
                        key_ty: key_ty.clone().or_else(|| Some((**key).clone())),
                        val_ty: val_ty.clone().or_else(|| Some((**val).clone())),
                        span: *span,
                    };
                    &patched_value
                } else {
                    value
                }
            } else {
                value
            };
            let (raw_reg, raw_kind) = emit_expr(value_ref, vars, out, ctx);
            let kind = zen_type_to_ir_kind(&final_ty);
            let val_reg = coerce_val(&raw_reg, raw_kind, kind, out, ctx);
            let llty = ir_ty_name(kind);
            let slot = if let Some((existing_slot, existing_kind)) = vars.get(name) {
                if *existing_kind == kind {
                    existing_slot.clone()
                } else {
                    let s = ctx.alloc_entry(llty);
                    vars.insert(name.clone(), (s.clone(), kind));
                    s
                }
            } else {
                let s = ctx.alloc_entry(llty);
                vars.insert(name.clone(), (s.clone(), kind));
                s
            };
            out.push_str(&format!("  store {} {}, ptr {}\n", llty, val_reg, slot));
            false
        }
        Stmt::IndexAssign {
            target,
            index,
            value,
            ..
        } => {
            let is_map = ctx.infer_map_types(target).is_some() || ctx.infer_expr_type(target).is_map();
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let (i_raw, i_kind) = emit_expr(index, vars, out, ctx);
            let i_reg = coerce_val(&i_raw, i_kind, IrValKind::I64, out, ctx);
            let (v_raw, v_kind) = emit_expr(value, vars, out, ctx);
            let expected_val_kind = if is_map {
                ctx.infer_map_types(target)
                    .map(|(_, vt)| zen_type_to_ir_kind(&vt))
            } else {
                ctx.infer_list_elem_type(target)
                    .map(|et| zen_type_to_ir_kind(&et))
            };
            let v_reg = if expected_val_kind == Some(IrValKind::F64) && v_kind == IrValKind::I64 {
                let f = coerce_val(&v_raw, v_kind, IrValKind::F64, out, ctx);
                pack_slot_i64(&f, IrValKind::F64, out, ctx)
            } else {
                pack_slot_i64(&v_raw, v_kind, out, ctx)
            };
            if t_kind == IrValKind::Ptr {
                let ign = ctx.next_tmp();
                let rt_fn = if is_map {
                    "zen_rt_map_set"
                } else {
                    "zen_rt_list_set"
                };
                out.push_str(&format!(
                    "  {} = call i64 @{}(ptr {}, i64 {}, i64 {})\n",
                    ign, rt_fn, t_reg, i_reg, v_reg
                ));
            }
            false
        }
        Stmt::FieldAssign {
            target,
            field,
            value,
            ..
        } => {
            let target_ty = ctx.infer_expr_type(target);
            let (t_reg, t_kind) = emit_expr(target, vars, out, ctx);
            let t_ptr = coerce_val(&t_reg, t_kind, IrValKind::Ptr, out, ctx);
            let (v_raw, v_kind) = emit_expr(value, vars, out, ctx);
            let (field_idx, field_kind, _) = ctx.resolve_struct_field(&target_ty, field);
            let coerced_v = coerce_val(&v_raw, v_kind, field_kind, out, ctx);
            let f_ptr = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = getelementptr inbounds i64, ptr {}, i64 {}\n",
                f_ptr, t_ptr, field_idx
            ));
            out.push_str(&format!(
                "  store {} {}, ptr {}\n",
                ir_ty_name(field_kind),
                coerced_v,
                f_ptr
            ));
            false
        }
        Stmt::Print { value, .. } => {
            let val_ty = ctx.infer_expr_type(value);
            let (reg, kind) = emit_expr(value, vars, out, ctx);
            if kind == IrValKind::Ptr && val_ty == ZenType::Str {
                out.push_str(&format!("  call void @zen_rt_print_str(ptr {})\n", reg));
            } else if kind == IrValKind::Ptr && val_ty.is_map() {
                let len_reg = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_map_len(ptr {})\n",
                    len_reg, reg
                ));
                out.push_str(&format!("  call void @zen_rt_print_i64(i64 {})\n", len_reg));
            } else if kind == IrValKind::Ptr && val_ty.is_list() {
                let len_reg = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_list_len(ptr {})\n",
                    len_reg, reg
                ));
                out.push_str(&format!("  call void @zen_rt_print_i64(i64 {})\n", len_reg));
            } else if kind == IrValKind::F64 {
                out.push_str(&format!("  call void @zen_rt_print_f64(double {})\n", reg));
            } else {
                let ireg = coerce_val(&reg, kind, IrValKind::I64, out, ctx);
                out.push_str(&format!("  call void @zen_rt_print_i64(i64 {})\n", ireg));
            }
            false
        }
        Stmt::Return { value, .. } => {
            match fn_ret_kind {
                None => {
                    // Entry main() -> i32/i64
                    let ret_ty = if ctx.is_wasm { "i64" } else { "i32" };
                    if let Some(expr) = value {
                        let (r, k) = emit_expr(expr, vars, out, ctx);
                        let ir = coerce_val(&r, k, IrValKind::I64, out, ctx);
                        if ctx.is_wasm {
                            out.push_str(&format!("  ret i64 {}\n", ir));
                        } else {
                            let tr = ctx.next_tmp();
                            out.push_str(&format!("  {} = trunc i64 {} to i32\n", tr, ir));
                            out.push_str(&format!("  ret i32 {}\n", tr));
                        }
                    } else {
                        out.push_str(&format!("  ret {} 0\n", ret_ty));
                    }
                }
                Some(expected_kind) => {
                    let ll_ret = ir_ty_name(expected_kind);
                    if let Some(expr) = value {
                        let (r, k) = emit_expr(expr, vars, out, ctx);
                        let final_r = coerce_val(&r, k, expected_kind, out, ctx);
                        out.push_str(&format!("  ret {} {}\n", ll_ret, final_r));
                    } else if expected_kind == IrValKind::Ptr {
                        out.push_str("  ret ptr null\n");
                    } else if expected_kind == IrValKind::F64 {
                        out.push_str("  ret double 0.0\n");
                    } else {
                        out.push_str("  ret i64 0\n");
                    }
                }
            }
            true
        }
        Stmt::Break { .. } => {
            if let Some((_, break_lbl)) = ctx.loop_stack.last().cloned() {
                out.push_str(&format!("  br label %{}\n", break_lbl));
                true
            } else {
                false
            }
        }
        Stmt::Continue { .. } => {
            if let Some((cont_lbl, _)) = ctx.loop_stack.last().cloned() {
                out.push_str(&format!("  br label %{}\n", cont_lbl));
                true
            } else {
                false
            }
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            let (creg, ckind) = emit_expr(cond, vars, out, ctx);
            let cmp = ctx.next_tmp();
            if ckind == IrValKind::F64 {
                out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", cmp, creg));
            } else {
                let ci = coerce_val(&creg, ckind, IrValKind::I64, out, ctx);
                out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", cmp, ci));
            }

            if else_body.is_empty() {
                let l_then = ctx.next_lbl("then");
                let l_end = ctx.next_lbl("endif");
                out.push_str(&format!(
                    "  br i1 {}, label %{}, label %{}\n",
                    cmp, l_then, l_end
                ));
                out.push_str(&format!("{}:\n", l_then));
                let mut then_ret = false;
                for s in then_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        then_ret = true;
                        break;
                    }
                }
                if !then_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }
                out.push_str(&format!("{}:\n", l_end));
            } else {
                let l_then = ctx.next_lbl("then");
                let l_else = ctx.next_lbl("else");
                let l_end = ctx.next_lbl("endif");
                out.push_str(&format!(
                    "  br i1 {}, label %{}, label %{}\n",
                    cmp, l_then, l_else
                ));
                out.push_str(&format!("{}:\n", l_then));
                let mut then_ret = false;
                for s in then_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        then_ret = true;
                        break;
                    }
                }
                if !then_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }

                out.push_str(&format!("{}:\n", l_else));
                let mut else_ret = false;
                for s in else_body {
                    if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                        else_ret = true;
                        break;
                    }
                }
                if !else_ret {
                    out.push_str(&format!("  br label %{}\n", l_end));
                }

                if then_ret && else_ret {
                    return true;
                }
                out.push_str(&format!("{}:\n", l_end));
            }
            false
        }
        Stmt::While { cond, body, .. } => {
            let l_cond = ctx.next_lbl("while_cond");
            let l_body = ctx.next_lbl("while_body");
            let l_end = ctx.next_lbl("while_end");

            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let (creg, ckind) = emit_expr(cond, vars, out, ctx);
            let cmp = ctx.next_tmp();
            if ckind == IrValKind::F64 {
                out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", cmp, creg));
            } else {
                let ci = coerce_val(&creg, ckind, IrValKind::I64, out, ctx);
                out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", cmp, ci));
            }
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                cmp, l_body, l_end
            ));

            out.push_str(&format!("{}:\n", l_body));
            ctx.loop_stack.push((l_cond.clone(), l_end.clone()));
            let mut body_ret = false;
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    body_ret = true;
                    break;
                }
            }
            ctx.loop_stack.pop();
            if !body_ret {
                out.push_str(&format!("  br label %{}\n", l_cond));
            }
            out.push_str(&format!("{}:\n", l_end));
            false
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            let (s_reg_raw, s_kind) = emit_expr(start, vars, out, ctx);
            let s_reg = coerce_val(&s_reg_raw, s_kind, IrValKind::I64, out, ctx);
            let (e_reg_raw, e_kind) = emit_expr(end, vars, out, ctx);
            let e_reg = coerce_val(&e_reg_raw, e_kind, IrValKind::I64, out, ctx);

            ctx.var_types.insert(var.clone(), ZenType::Int);
            let slot = if let Some((existing_slot, IrValKind::I64)) = vars.get(var) {
                existing_slot.clone()
            } else {
                let s = ctx.alloc_entry("i64");
                vars.insert(var.clone(), (s.clone(), IrValKind::I64));
                s
            };
            out.push_str(&format!("  store i64 {}, ptr {}\n", s_reg, slot));

            let l_cond = ctx.next_lbl("for_cond");
            let l_body = ctx.next_lbl("for_body");
            let l_step = ctx.next_lbl("for_step");
            let l_end = ctx.next_lbl("for_end");

            out.push_str(&format!("  br label %{}\n", l_cond));
            out.push_str(&format!("{}:\n", l_cond));
            let cur = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur, slot));
            let cmp = ctx.next_tmp();
            out.push_str(&format!("  {} = icmp slt i64 {}, {}\n", cmp, cur, e_reg));
            out.push_str(&format!(
                "  br i1 {}, label %{}, label %{}\n",
                cmp, l_body, l_end
            ));

            out.push_str(&format!("{}:\n", l_body));
            ctx.loop_stack.push((l_step.clone(), l_end.clone()));
            let mut body_ret = false;
            for s in body {
                if emit_stmt(s, vars, out, ctx, fn_ret_kind) {
                    body_ret = true;
                    break;
                }
            }
            ctx.loop_stack.pop();
            if !body_ret {
                out.push_str(&format!("  br label %{}\n", l_step));
            }

            out.push_str(&format!("{}:\n", l_step));
            let cur2 = ctx.next_tmp();
            out.push_str(&format!("  {} = load i64, ptr {}\n", cur2, slot));
            let next_v = ctx.next_tmp();
            out.push_str(&format!("  {} = add i64 {}, 1\n", next_v, cur2));
            out.push_str(&format!("  store i64 {}, ptr {}\n", next_v, slot));
            out.push_str(&format!("  br label %{}\n", l_cond));

            out.push_str(&format!("{}:\n", l_end));
            false
        }
        Stmt::Free { target, .. } => {
            let (reg, kind) = emit_expr(target, vars, out, ctx);
            if kind == IrValKind::Ptr {
                out.push_str(&format!("  call void @zen_rt_free(ptr {})\n", reg));
            }
            false
        }
        Stmt::ExprStmt { expr, .. } => {
            emit_expr(expr, vars, out, ctx);
            false
        }
    }
}
