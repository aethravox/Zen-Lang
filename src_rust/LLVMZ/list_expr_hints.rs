use std::collections::HashMap;

use crate::core::{BinOp, Expr, FnSig, UnaryOp, ZenType};

pub(super) fn infer_expr_type_strict(
    expr: &Expr,
    var_types: &HashMap<String, ZenType>,
    list_elems: &HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
) -> ZenType {
    match expr {
        Expr::Int(_, _) => ZenType::Int,
        Expr::Float(_, _) => ZenType::Float,
        Expr::Bool(_, _) => ZenType::Bool,
        Expr::Str(_, _) => ZenType::Str,
        Expr::ListLit(_, _) => ZenType::List,
        Expr::MapLit {
            entries,
            key_ty,
            val_ty,
            ..
        } => {
            let k = key_ty
                .clone()
                .or_else(|| {
                    entries.first().map(|(ke, _)| {
                        infer_expr_type_strict(
                            ke,
                            var_types,
                            list_elems,
                            fn_ret_list_elems,
                            all_structs,
                            all_sigs,
                        )
                    })
                })
                .unwrap_or(ZenType::Unknown);
            let v = val_ty
                .clone()
                .or_else(|| {
                    entries.first().map(|(_, ve)| {
                        infer_expr_type_strict(
                            ve,
                            var_types,
                            list_elems,
                            fn_ret_list_elems,
                            all_structs,
                            all_sigs,
                        )
                    })
                })
                .unwrap_or(ZenType::Unknown);
            ZenType::Map {
                key: Box::new(k),
                val: Box::new(v),
            }
        }
        Expr::Alloc { .. } => ZenType::Ptr,
        Expr::Ternary {
            then_expr,
            else_expr,
            ..
        } => {
            let t = infer_expr_type_strict(
                then_expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            );
            if t != ZenType::Unknown {
                t
            } else {
                infer_expr_type_strict(
                    else_expr,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                )
            }
        }
        Expr::Var(name, _) => {
            if let Some(ty) = var_types.get(name) {
                return ty.clone();
            }
            if let Some(sig) = all_sigs.get(name) {
                if !all_structs.contains_key(name) {
                    return ZenType::Fn {
                        params: sig.params.clone(),
                        ret: Box::new(sig.ret.clone()),
                    };
                }
            }
            ZenType::Unknown
        }
        Expr::Index { target, .. } => match target.as_ref() {
            Expr::Var(lname, _) => list_elems.get(lname).cloned().unwrap_or(ZenType::Unknown),
            Expr::Call { callee, .. } => fn_ret_list_elems
                .get(callee)
                .cloned()
                .or_else(|| match all_sigs.get(callee).map(|s| &s.ret) {
                    Some(ZenType::ListOf(elem)) => Some((**elem).clone()),
                    _ => None,
                })
                .unwrap_or(ZenType::Unknown),
            _ => ZenType::Unknown,
        },
        Expr::FieldAccess { target, field, .. } => {
            let tty = infer_expr_type_strict(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            );
            if let ZenType::Struct(sname) = tty.deref_ty() {
                if let Some(fields) = all_structs.get(sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        return fty.clone();
                    }
                }
            }
            ZenType::Unknown
        }
        Expr::Borrow { mutable, expr, .. } => ZenType::Ref {
            mutable: *mutable,
            inner: Box::new(infer_expr_type_strict(
                expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            )),
        },
        Expr::Unary { op, expr, .. } => match op {
            UnaryOp::Not => ZenType::Bool,
            UnaryOp::Neg => infer_expr_type_strict(
                expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
            ),
            UnaryOp::BitNot => ZenType::Int,
        },
        Expr::Binary {
            op, left, right, ..
        } => match op {
            BinOp::Eq
            | BinOp::Neq
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => ZenType::Bool,
            BinOp::Add => {
                let lt = infer_expr_type_strict(
                    left,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                let rt = infer_expr_type_strict(
                    right,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                if lt == ZenType::Str || rt == ZenType::Str {
                    ZenType::Str
                } else if lt == ZenType::Float || rt == ZenType::Float {
                    ZenType::Float
                } else {
                    ZenType::Int
                }
            }
            BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                let lt = infer_expr_type_strict(
                    left,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                let rt = infer_expr_type_strict(
                    right,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                if lt == ZenType::Float || rt == ZenType::Float {
                    ZenType::Float
                } else {
                    ZenType::Int
                }
            }
            _ => ZenType::Int,
        },
        Expr::Call { callee, args, .. } => {
            if let Some(ZenType::Fn { ret, .. }) = var_types.get(callee) {
                return (**ret).clone();
            }
            if all_structs.contains_key(callee) {
                return ZenType::Struct(callee.clone());
            }
            if callee == "sacar_elemento" || callee == "list_pop" {
                if let Some(Expr::Var(lname, _)) = args.first() {
                    if let Some(t) = list_elems.get(lname) {
                        return t.clone();
                    }
                }
                return ZenType::Unknown;
            }
            all_sigs
                .get(callee)
                .map(|s| s.ret.clone())
                .unwrap_or(ZenType::Unknown)
        }
        Expr::CallExpr { callee, .. } => match infer_expr_type_strict(
            callee,
            var_types,
            list_elems,
            fn_ret_list_elems,
            all_structs,
            all_sigs,
        ) {
            ZenType::Fn { ret, .. } => *ret,
            _ => ZenType::Unknown,
        },
        Expr::Closure {
            params,
            return_type,
            ..
        } => ZenType::Fn {
            params: params
                .iter()
                .map(|p| p.ty.clone().unwrap_or(ZenType::Unknown))
                .collect(),
            ret: Box::new(return_type.clone().unwrap_or(ZenType::Int)),
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn scan_expr_list_hints(
    expr: &Expr,
    var_types: &HashMap<String, ZenType>,
    list_elems: &mut HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
    param_hints: &mut HashMap<(String, usize), Option<ZenType>>,
) {
    match expr {
        Expr::ListLit(items, _) => {
            for it in items {
                scan_expr_list_hints(
                    it,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
        }
        Expr::MapLit { entries, .. } => {
            for (k, v) in entries {
                scan_expr_list_hints(
                    k,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    v,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
        }
        Expr::Index { target, index, .. } => {
            scan_expr_list_hints(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                index,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::FieldAccess { target, field, .. } => {
            if let Expr::Index { target: list_expr, .. } = target.as_ref() {
                if let Expr::Var(lname, _) = list_expr.as_ref() {
                    if !list_elems.contains_key(lname) {
                        if let Some(sname) = unique_fields.get(field) {
                            list_elems.insert(lname.clone(), ZenType::Struct(sname.clone()));
                        }
                    }
                }
            }
            scan_expr_list_hints(
                target,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Unary { expr: inner, .. } => {
            scan_expr_list_hints(
                inner,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Binary { left, right, .. } => {
            scan_expr_list_hints(
                left,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                right,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Alloc { size, .. } | Expr::Borrow { expr: size, .. } => {
            scan_expr_list_hints(
                size,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            scan_expr_list_hints(
                cond,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                then_expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            scan_expr_list_hints(
                else_expr,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
        }
        Expr::Call { callee, args, .. } => {
            for a in args {
                scan_expr_list_hints(
                    a,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            if callee == "agregar_elemento" || callee == "list_push" {
                if let (Some(Expr::Var(lname, _)), Some(val_expr)) = (args.first(), args.get(1)) {
                    let ety = infer_expr_type_strict(
                        val_expr,
                        var_types,
                        list_elems,
                        fn_ret_list_elems,
                        all_structs,
                        all_sigs,
                    );
                    if ety != ZenType::Unknown {
                        list_elems.entry(lname.clone()).or_insert(ety);
                    }
                }
            } else if all_sigs.contains_key(callee) {
                for (idx, a) in args.iter().enumerate() {
                    if let Expr::Var(lname, _) = a {
                        if let Some(ety) = list_elems.get(lname) {
                            match param_hints.get_mut(&(callee.clone(), idx)) {
                                None => {
                                    param_hints.insert((callee.clone(), idx), Some(ety.clone()));
                                }
                                Some(Some(prev)) if *prev != *ety => {
                                    param_hints.insert((callee.clone(), idx), None);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        Expr::CallExpr { callee, args, .. } => {
            scan_expr_list_hints(
                callee,
                var_types,
                list_elems,
                fn_ret_list_elems,
                all_structs,
                all_sigs,
                unique_fields,
                param_hints,
            );
            for a in args {
                scan_expr_list_hints(
                    a,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
        }
        _ => {}
    }
}
