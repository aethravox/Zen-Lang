use std::collections::HashMap;

use crate::core::{Expr, FnSig, ZenType};

use super::list_expr_hints::infer_expr_type_strict;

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
