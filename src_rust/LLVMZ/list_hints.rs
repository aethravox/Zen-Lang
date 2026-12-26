use std::collections::HashMap;

use crate::core::{Expr, FnSig, FunctionDecl, Program, Stmt, ZenType};

use super::ir_types::build_unique_field_struct_map;
use super::list_expr_hints::{infer_expr_type_strict, scan_expr_list_hints};

#[allow(clippy::too_many_arguments)]
fn scan_stmts_list_hints(
    stmts: &[Stmt],
    fn_name: Option<&str>,
    var_types: &mut HashMap<String, ZenType>,
    list_elems: &mut HashMap<String, ZenType>,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
    param_hints: &mut HashMap<(String, usize), Option<ZenType>>,
    ret_hints: &mut HashMap<String, Option<ZenType>>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign {
                name, ty, value, ..
            } => {
                if let Some(ZenType::Struct(sname)) = ty {
                    if let Expr::Index { target, .. } = value {
                        if let Expr::Var(lname, _) = target.as_ref() {
                            list_elems
                                .entry(lname.clone())
                                .or_insert_with(|| ZenType::Struct(sname.clone()));
                        }
                    }
                }
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                let inferred = infer_expr_type_strict(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                );
                let final_ty = ty.clone().unwrap_or(inferred);
                if final_ty != ZenType::Unknown {
                    var_types.insert(name.clone(), final_ty);
                }
                let list_elem_from_val = if let Some(ZenType::ListOf(elem)) = ty {
                    Some((**elem).clone())
                } else {
                    match value {
                        Expr::ListLit(items, _) => items.first().and_then(|it| {
                            let t = infer_expr_type_strict(
                                it,
                                var_types,
                                list_elems,
                                fn_ret_list_elems,
                                all_structs,
                                all_sigs,
                            );
                            if t != ZenType::Unknown {
                                Some(t)
                            } else {
                                None
                            }
                        }),
                        Expr::Var(src, _) => list_elems.get(src).cloned(),
                        Expr::Call { callee, .. } => {
                            fn_ret_list_elems.get(callee).cloned().or_else(|| {
                                match all_sigs.get(callee).map(|s| &s.ret) {
                                    Some(ZenType::ListOf(elem)) => Some((**elem).clone()),
                                    _ => None,
                                }
                            })
                        }
                        _ => None,
                    }
                };
                if let Some(elem_ty) = list_elem_from_val {
                    list_elems.entry(name.clone()).or_insert(elem_ty);
                }
            }
            Stmt::IndexAssign {
                target,
                index,
                value,
                ..
            } => {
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
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::FieldAssign {
                target, value, ..
            } => {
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
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::Print { value, .. } | Stmt::ExprStmt { expr: value, .. } => {
                scan_expr_list_hints(
                    value,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
            }
            Stmt::Return { value: Some(val), .. } => {
                scan_expr_list_hints(
                    val,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                if let Some(fname) = fn_name {
                    let ret_elem = match val {
                        Expr::Var(lname, _) => list_elems.get(lname).cloned(),
                        Expr::Call { callee, .. } => {
                            fn_ret_list_elems.get(callee).cloned().or_else(|| {
                                match all_sigs.get(callee).map(|s| &s.ret) {
                                    Some(ZenType::ListOf(elem)) => Some((**elem).clone()),
                                    _ => None,
                                }
                            })
                        }
                        Expr::ListLit(items, _) => items.first().and_then(|it| {
                            let t = infer_expr_type_strict(
                                it,
                                var_types,
                                list_elems,
                                fn_ret_list_elems,
                                all_structs,
                                all_sigs,
                            );
                            if t != ZenType::Unknown {
                                Some(t)
                            } else {
                                None
                            }
                        }),
                        _ => None,
                    };
                    if let Some(ety) = ret_elem {
                        match ret_hints.get_mut(fname) {
                            None => {
                                ret_hints.insert(fname.to_string(), Some(ety));
                            }
                            Some(Some(prev)) if *prev != ety => {
                                ret_hints.insert(fname.to_string(), None);
                            }
                            _ => {}
                        }
                    }
                }
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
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
                scan_stmts_list_hints(
                    then_body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
                scan_stmts_list_hints(
                    else_body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::While { cond, body, .. } => {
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
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                ..
            } => {
                scan_expr_list_hints(
                    start,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                scan_expr_list_hints(
                    end,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                );
                var_types.insert(var.clone(), ZenType::Int);
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            Stmt::ManualBlock { body, .. } => {
                scan_stmts_list_hints(
                    body,
                    fn_name,
                    var_types,
                    list_elems,
                    fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    unique_fields,
                    param_hints,
                    ret_hints,
                );
            }
            _ => {}
        }
    }
}

pub(super) fn infer_project_list_types(
    programs: &[Program],
    all_sigs: &HashMap<String, FnSig>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> (HashMap<String, ZenType>, HashMap<(String, usize), ZenType>) {
    let unique_fields = build_unique_field_struct_map(all_structs);
    let mut fn_ret_list_elems: HashMap<String, ZenType> = HashMap::new();
    let mut fn_param_list_elems: HashMap<(String, usize), ZenType> = HashMap::new();

    for _ in 0..6 {
        let mut param_hints: HashMap<(String, usize), Option<ZenType>> = HashMap::new();
        let mut ret_hints: HashMap<String, Option<ZenType>> = HashMap::new();
        for prog in programs {
            for f in &prog.functions {
                let mut var_types = HashMap::new();
                let mut list_elems = HashMap::new();
                for (idx, p) in f.params.iter().enumerate() {
                    if let Some(t) = &p.ty {
                        var_types.insert(p.name.clone(), t.clone());
                        if let ZenType::ListOf(elem) = t {
                            list_elems.insert(p.name.clone(), (**elem).clone());
                        }
                    }
                    if let Some(elem_ty) = fn_param_list_elems.get(&(f.name.clone(), idx)) {
                        list_elems.insert(p.name.clone(), elem_ty.clone());
                    }
                }
                scan_stmts_list_hints(
                    &f.body,
                    Some(&f.name),
                    &mut var_types,
                    &mut list_elems,
                    &fn_ret_list_elems,
                    all_structs,
                    all_sigs,
                    &unique_fields,
                    &mut param_hints,
                    &mut ret_hints,
                );
            }
            let mut top_vars = HashMap::new();
            let mut top_lists = HashMap::new();
            scan_stmts_list_hints(
                &prog.top_stmts,
                None,
                &mut top_vars,
                &mut top_lists,
                &fn_ret_list_elems,
                all_structs,
                all_sigs,
                &unique_fields,
                &mut param_hints,
                &mut ret_hints,
            );
        }
        let mut changed = false;
        for (k, v) in param_hints {
            if let Some(t) = v {
                if !fn_param_list_elems.contains_key(&k) {
                    fn_param_list_elems.insert(k, t);
                    changed = true;
                }
            }
        }
        for (k, v) in ret_hints {
            if let Some(t) = v {
                if !fn_ret_list_elems.contains_key(&k) {
                    fn_ret_list_elems.insert(k, t);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    (fn_ret_list_elems, fn_param_list_elems)
}

pub(super) fn infer_fn_list_elems(
    f: &FunctionDecl,
    fn_ret_list_elems: &HashMap<String, ZenType>,
    fn_param_list_elems: &HashMap<(String, usize), ZenType>,
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
    all_sigs: &HashMap<String, FnSig>,
    unique_fields: &HashMap<String, String>,
) -> HashMap<String, ZenType> {
    let mut var_types = HashMap::new();
    let mut list_elems = HashMap::new();
    for (idx, p) in f.params.iter().enumerate() {
        if let Some(t) = &p.ty {
            var_types.insert(p.name.clone(), t.clone());
            if let ZenType::ListOf(elem) = t {
                list_elems.insert(p.name.clone(), (**elem).clone());
            }
        }
        if let Some(elem_ty) = fn_param_list_elems.get(&(f.name.clone(), idx)) {
            list_elems.insert(p.name.clone(), elem_ty.clone());
        }
    }
    let mut dummy_param_hints = HashMap::new();
    let mut dummy_ret_hints = HashMap::new();
    scan_stmts_list_hints(
        &f.body,
        Some(&f.name),
        &mut var_types,
        &mut list_elems,
        fn_ret_list_elems,
        all_structs,
        all_sigs,
        unique_fields,
        &mut dummy_param_hints,
        &mut dummy_ret_hints,
    );
    list_elems
}
