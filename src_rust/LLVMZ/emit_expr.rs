use std::collections::HashMap;

use crate::core::{BinOp, Expr, UnaryOp, ZenType};

use super::closures_ir::{emit_closure_lit, emit_fn_ref_cell, emit_indirect_call};
use super::emit_call::emit_expr_call;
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
        Expr::Unary { op, expr, .. } => {
            let (r_raw, rk) = emit_expr(expr, vars, out, ctx);
            if rk == IrValKind::F64 {
                let tmp = ctx.next_tmp();
                return match op {
                    UnaryOp::Neg => {
                        out.push_str(&format!("  {} = fneg double {}\n", tmp, r_raw));
                        (tmp, IrValKind::F64)
                    }
                    UnaryOp::Not => {
                        let cmp = ctx.next_tmp();
                        out.push_str(&format!("  {} = fcmp oeq double {}, 0.0\n", cmp, r_raw));
                        out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                        (tmp, IrValKind::I64)
                    }
                    UnaryOp::BitNot => {
                        let i = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
                        out.push_str(&format!("  {} = xor i64 {}, -1\n", tmp, i));
                        (tmp, IrValKind::I64)
                    }
                };
            }
            let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
            let tmp = ctx.next_tmp();
            match op {
                UnaryOp::Neg => out.push_str(&format!("  {} = sub i64 0, {}\n", tmp, r)),
                UnaryOp::Not => {
                    let cmp = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp eq i64 {}, 0\n", cmp, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                }
                UnaryOp::BitNot => out.push_str(&format!("  {} = xor i64 {}, -1\n", tmp, r)),
            }
            (tmp, IrValKind::I64)
        }
        Expr::Borrow { expr, .. } => emit_expr(expr, vars, out, ctx),
        Expr::Binary {
            op, left, right, ..
        } => {
            if matches!(op, BinOp::And | BinOp::Or) {
                let sc_slot = ctx.alloc_entry("i64");
                let (l_raw, lk) = emit_expr(left, vars, out, ctx);
                let lb = ctx.next_tmp();
                if lk == IrValKind::F64 {
                    out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", lb, l_raw));
                } else {
                    let l = coerce_val(&l_raw, lk, IrValKind::I64, out, ctx);
                    out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", lb, l));
                }

                if *op == BinOp::And {
                    let l_rhs = ctx.next_lbl("and_rhs");
                    let l_false = ctx.next_lbl("and_false");
                    let l_end = ctx.next_lbl("and_end");
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        lb, l_rhs, l_false
                    ));
                    out.push_str(&format!("{}:\n", l_false));
                    out.push_str(&format!("  store i64 0, ptr {}\n", sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_rhs));
                    let (r_raw, rk) = emit_expr(right, vars, out, ctx);
                    let rb = ctx.next_tmp();
                    let rz = ctx.next_tmp();
                    if rk == IrValKind::F64 {
                        out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", rb, r_raw));
                    } else {
                        let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
                        out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", rb, r));
                    }
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", rz, rb));
                    out.push_str(&format!("  store i64 {}, ptr {}\n", rz, sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_end));
                } else {
                    let l_true = ctx.next_lbl("or_true");
                    let l_rhs = ctx.next_lbl("or_rhs");
                    let l_end = ctx.next_lbl("or_end");
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        lb, l_true, l_rhs
                    ));
                    out.push_str(&format!("{}:\n", l_true));
                    out.push_str(&format!("  store i64 1, ptr {}\n", sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_rhs));
                    let (r_raw, rk) = emit_expr(right, vars, out, ctx);
                    let rb = ctx.next_tmp();
                    let rz = ctx.next_tmp();
                    if rk == IrValKind::F64 {
                        out.push_str(&format!("  {} = fcmp one double {}, 0.0\n", rb, r_raw));
                    } else {
                        let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
                        out.push_str(&format!("  {} = icmp ne i64 {}, 0\n", rb, r));
                    }
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", rz, rb));
                    out.push_str(&format!("  store i64 {}, ptr {}\n", rz, sc_slot));
                    out.push_str(&format!("  br label %{}\n", l_end));
                    out.push_str(&format!("{}:\n", l_end));
                }

                let res = ctx.next_tmp();
                out.push_str(&format!("  {} = load i64, ptr {}\n", res, sc_slot));
                return (res, IrValKind::I64);
            }

            let lt = ctx.infer_expr_type(left);
            let rt = ctx.infer_expr_type(right);
            let (l_raw, lk) = emit_expr(left, vars, out, ctx);
            let (r_raw, rk) = emit_expr(right, vars, out, ctx);

            if *op == BinOp::Add
                && (lt == ZenType::Str
                    || rt == ZenType::Str
                    || lk == IrValKind::Ptr
                    || rk == IrValKind::Ptr)
            {
                let ls = if lk == IrValKind::Ptr {
                    if lt.is_list() || lt.is_map() {
                        let len_fn = if lt.is_map() {
                            "zen_rt_map_len"
                        } else {
                            "zen_rt_list_len"
                        };
                        let lreg = ctx.next_tmp();
                        out.push_str(&format!("  {} = call i64 @{}(ptr {})\n", lreg, len_fn, l_raw));
                        let sreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                            sreg, lreg
                        ));
                        sreg
                    } else {
                        l_raw
                    }
                } else if lt == ZenType::Str {
                    coerce_val(&l_raw, lk, IrValKind::Ptr, out, ctx)
                } else if lk == IrValKind::F64 {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_f64_to_str(double {})\n",
                        sreg, l_raw
                    ));
                    sreg
                } else {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                        sreg, l_raw
                    ));
                    sreg
                };

                let rs = if rk == IrValKind::Ptr {
                    if rt.is_list() || rt.is_map() {
                        let len_fn = if rt.is_map() {
                            "zen_rt_map_len"
                        } else {
                            "zen_rt_list_len"
                        };
                        let lreg = ctx.next_tmp();
                        out.push_str(&format!("  {} = call i64 @{}(ptr {})\n", lreg, len_fn, r_raw));
                        let sreg = ctx.next_tmp();
                        out.push_str(&format!(
                            "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                            sreg, lreg
                        ));
                        sreg
                    } else {
                        r_raw
                    }
                } else if rt == ZenType::Str {
                    coerce_val(&r_raw, rk, IrValKind::Ptr, out, ctx)
                } else if rk == IrValKind::F64 {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_f64_to_str(double {})\n",
                        sreg, r_raw
                    ));
                    sreg
                } else {
                    let sreg = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = call ptr @zen_rt_int_to_str(i64 {})\n",
                        sreg, r_raw
                    ));
                    sreg
                };

                let cat = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call ptr @zen_rt_strcat(ptr {}, ptr {})\n",
                    cat, ls, rs
                ));
                return (cat, IrValKind::Ptr);
            }

            if matches!(op, BinOp::Eq | BinOp::Neq) && (lt == ZenType::Str || rt == ZenType::Str) {
                let ls = coerce_val(&l_raw, lk, IrValKind::Ptr, out, ctx);
                let rs = coerce_val(&r_raw, rk, IrValKind::Ptr, out, ctx);
                let eq = ctx.next_tmp();
                out.push_str(&format!(
                    "  {} = call i64 @zen_rt_streq(ptr {}, ptr {})\n",
                    eq, ls, rs
                ));
                if *op == BinOp::Eq {
                    return (eq, IrValKind::I64);
                } else {
                    let cmp = ctx.next_tmp();
                    let neq = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp eq i64 {}, 0\n", cmp, eq));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", neq, cmp));
                    return (neq, IrValKind::I64);
                }
            }

            if (lk == IrValKind::F64 || rk == IrValKind::F64)
                && matches!(
                    op,
                    BinOp::Add
                        | BinOp::Sub
                        | BinOp::Mul
                        | BinOp::Div
                        | BinOp::Mod
                        | BinOp::Eq
                        | BinOp::Neq
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                )
            {
                let lf = coerce_val(&l_raw, lk, IrValKind::F64, out, ctx);
                let rf = coerce_val(&r_raw, rk, IrValKind::F64, out, ctx);
                let tmp = ctx.next_tmp();
                return match op {
                    BinOp::Add => {
                        out.push_str(&format!("  {} = fadd double {}, {}\n", tmp, lf, rf));
                        (tmp, IrValKind::F64)
                    }
                    BinOp::Sub => {
                        out.push_str(&format!("  {} = fsub double {}, {}\n", tmp, lf, rf));
                        (tmp, IrValKind::F64)
                    }
                    BinOp::Mul => {
                        out.push_str(&format!("  {} = fmul double {}, {}\n", tmp, lf, rf));
                        (tmp, IrValKind::F64)
                    }
                    BinOp::Div => {
                        out.push_str(&format!("  {} = fdiv double {}, {}\n", tmp, lf, rf));
                        (tmp, IrValKind::F64)
                    }
                    BinOp::Mod => {
                        out.push_str(&format!(
                            "  {} = call double @zen_rt_fmod(double {}, double {})\n",
                            tmp, lf, rf
                        ));
                        (tmp, IrValKind::F64)
                    }
                    BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        let pred = match op {
                            BinOp::Eq => "oeq",
                            BinOp::Neq => "one",
                            BinOp::Lt => "olt",
                            BinOp::Le => "ole",
                            BinOp::Gt => "ogt",
                            BinOp::Ge => "oge",
                            _ => unreachable!(),
                        };
                        let cmp = ctx.next_tmp();
                        out.push_str(&format!("  {} = fcmp {} double {}, {}\n", cmp, pred, lf, rf));
                        out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                        (tmp, IrValKind::I64)
                    }
                    _ => unreachable!(),
                };
            }

            let l = coerce_val(&l_raw, lk, IrValKind::I64, out, ctx);
            let r = coerce_val(&r_raw, rk, IrValKind::I64, out, ctx);
            let tmp = ctx.next_tmp();
            match op {
                BinOp::Add => out.push_str(&format!("  {} = add i64 {}, {}\n", tmp, l, r)),
                BinOp::Sub => out.push_str(&format!("  {} = sub i64 {}, {}\n", tmp, l, r)),
                BinOp::Mul => out.push_str(&format!("  {} = mul i64 {}, {}\n", tmp, l, r)),
                BinOp::Div | BinOp::Mod => {
                    let is_zero = ctx.next_tmp();
                    let l_trap = ctx.next_lbl("div0");
                    let l_chk_min = ctx.next_lbl("div_chk");
                    let l_ok = ctx.next_lbl("div_ok");
                    let l_min_ovf = ctx.next_lbl("div_min");
                    let l_done = ctx.next_lbl("div_done");
                    let res_slot = ctx.alloc_entry("i64");
                    out.push_str(&format!("  {} = icmp eq i64 {}, 0\n", is_zero, r));
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        is_zero, l_trap, l_chk_min
                    ));
                    out.push_str(&format!("{}:\n", l_trap));
                    out.push_str("  call void @zen_rt_panic_div_zero()\n");
                    out.push_str(&format!("  store i64 0, ptr {}\n", res_slot));
                    out.push_str(&format!("  br label %{}\n", l_done));
                    out.push_str(&format!("{}:\n", l_chk_min));
                    let is_min = ctx.next_tmp();
                    let is_neg1 = ctx.next_tmp();
                    let is_min_neg1 = ctx.next_tmp();
                    out.push_str(&format!(
                        "  {} = icmp eq i64 {}, -9223372036854775808\n",
                        is_min, l
                    ));
                    out.push_str(&format!("  {} = icmp eq i64 {}, -1\n", is_neg1, r));
                    out.push_str(&format!(
                        "  {} = and i1 {}, {}\n",
                        is_min_neg1, is_min, is_neg1
                    ));
                    out.push_str(&format!(
                        "  br i1 {}, label %{}, label %{}\n",
                        is_min_neg1, l_min_ovf, l_ok
                    ));
                    out.push_str(&format!("{}:\n", l_min_ovf));
                    let edge_val = if *op == BinOp::Div {
                        "-9223372036854775808"
                    } else {
                        "0"
                    };
                    out.push_str(&format!("  store i64 {}, ptr {}\n", edge_val, res_slot));
                    out.push_str(&format!("  br label %{}\n", l_done));
                    out.push_str(&format!("{}:\n", l_ok));
                    let raw_res = ctx.next_tmp();
                    let op_name = if *op == BinOp::Div { "sdiv" } else { "srem" };
                    out.push_str(&format!("  {} = {} i64 {}, {}\n", raw_res, op_name, l, r));
                    out.push_str(&format!("  store i64 {}, ptr {}\n", raw_res, res_slot));
                    out.push_str(&format!("  br label %{}\n", l_done));
                    out.push_str(&format!("{}:\n", l_done));
                    out.push_str(&format!("  {} = load i64, ptr {}\n", tmp, res_slot));
                }
                BinOp::BitAnd => out.push_str(&format!("  {} = and i64 {}, {}\n", tmp, l, r)),
                BinOp::BitOr => out.push_str(&format!("  {} = or i64 {}, {}\n", tmp, l, r)),
                BinOp::BitXor => out.push_str(&format!("  {} = xor i64 {}, {}\n", tmp, l, r)),
                BinOp::Shl => {
                    let sh = ctx.next_tmp();
                    out.push_str(&format!("  {} = and i64 {}, 63\n", sh, r));
                    out.push_str(&format!("  {} = shl i64 {}, {}\n", tmp, l, sh));
                }
                BinOp::Shr => {
                    let sh = ctx.next_tmp();
                    out.push_str(&format!("  {} = and i64 {}, 63\n", sh, r));
                    out.push_str(&format!("  {} = ashr i64 {}, {}\n", tmp, l, sh));
                }
                BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let pred = match op {
                        BinOp::Eq => "eq",
                        BinOp::Neq => "ne",
                        BinOp::Lt => "slt",
                        BinOp::Le => "sle",
                        BinOp::Gt => "sgt",
                        BinOp::Ge => "sge",
                        _ => unreachable!(),
                    };
                    let cmp = ctx.next_tmp();
                    out.push_str(&format!("  {} = icmp {} i64 {}, {}\n", cmp, pred, l, r));
                    out.push_str(&format!("  {} = zext i1 {} to i64\n", tmp, cmp));
                }
                BinOp::And | BinOp::Or => unreachable!(),
            }
            (tmp, IrValKind::I64)
        }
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
