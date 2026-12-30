use std::collections::{HashMap, HashSet};

use super::super::ast::{Expr, Param, Stmt, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode, Span};
use super::collections::check_collection_call;
use super::expr::check_expr;
use super::{check_stmt, BorrowState, FnSig, VisibilityRules};

#[allow(clippy::too_many_arguments)]
pub(super) fn check_call_expr(
    callee: &str,
    args: &[Expr],
    span: Span,
    lang: Lang,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vis: &VisibilityRules,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    borrows: &BorrowState,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    if !vars.contains_key(callee) {
        if vis.is_struct_private(callee) {
            let msg = match lang {
                Lang::Spanish => format!(
                    "La estructura '{}' es privada y no es accesible desde este módulo",
                    callee
                ),
                Lang::English => format!(
                    "Struct '{}' is private and cannot be accessed from this module",
                    callee
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        if vis.is_fn_private(callee) {
            let msg = match lang {
                Lang::Spanish => format!(
                    "La función o método '{}' es privado y no es accesible desde este módulo",
                    callee
                ),
                Lang::English => format!(
                    "Function or method '{}' is private and cannot be accessed from this module",
                    callee
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
    }
    let mut arg_tys = Vec::with_capacity(args.len());
    let mut call_borrows: HashMap<String, (bool, bool)> = HashMap::new();
    for a in args {
        if let Expr::Borrow {
            mutable,
            expr: bexpr,
            span: bspan,
            lang: blang,
        } = a
        {
            if let Some(owner) = BorrowState::place_path(bexpr) {
                let mut conflict = false;
                for (existing, (has_sh, has_mu)) in &call_borrows {
                    if BorrowState::places_overlap(existing, &owner)
                        && ((*mutable && (*has_sh || *has_mu)) || (!*mutable && *has_mu))
                    {
                        conflict = true;
                        break;
                    }
                }
                if conflict {
                    let msg = match blang {
                        Lang::Spanish => format!(
                            "Conflicto de préstamos en la llamada a '{}': '{}' se presta más de una vez de forma incompatible",
                            callee, owner
                        ),
                        Lang::English => format!(
                            "Borrow conflict in call to '{}': '{}' is borrowed incompatibly more than once",
                            callee, owner
                        ),
                    };
                    return Err(Diagnostic::new(*bspan, *blang, msg));
                }
                let entry = call_borrows.entry(owner).or_insert((false, false));
                if *mutable {
                    entry.1 = true;
                } else {
                    entry.0 = true;
                }
            }
        }
        arg_tys.push(check_expr(
            a,
            fn_sigs,
            struct_defs,
            vis,
            vars,
            freed,
            borrows,
            mem_mode,
        )?);
    }
    if let Some(ret_ty) = check_collection_call(callee, &arg_tys, args, span, lang)? {
        return Ok(ret_ty);
    }
    if let Some(vty) = vars.get(callee) {
        match vty {
            ZenType::Fn { params, ret } => {
                if params.len() != args.len() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "La función '{}' espera {} argumentos, pero recibió {}",
                            callee,
                            params.len(),
                            args.len()
                        ),
                        Lang::English => format!(
                            "Function '{}' expects {} arguments, got {}",
                            callee,
                            params.len(),
                            args.len()
                        ),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                return Ok((**ret).clone());
            }
            ZenType::Unknown => return Ok(ZenType::Unknown),
            _ => {}
        }
    }
    if let Some(sig) = fn_sigs.get(callee) {
        if sig.params.len() != args.len() {
            let msg = match lang {
                Lang::Spanish => format!(
                    "La función '{}' espera {} argumentos, pero recibió {}",
                    callee,
                    sig.params.len(),
                    args.len()
                ),
                Lang::English => format!(
                    "Function '{}' expects {} arguments, got {}",
                    callee,
                    sig.params.len(),
                    args.len()
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        Ok(sig.ret.clone())
    } else {
        let msg = match lang {
            Lang::Spanish => format!("Función '{}' no declarada", callee),
            Lang::English => format!("Undeclared function '{}'", callee),
        };
        Err(Diagnostic::new(span, lang, msg))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check_call_indirect_expr(
    callee: &Expr,
    args: &[Expr],
    span: Span,
    lang: Lang,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vis: &VisibilityRules,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    borrows: &BorrowState,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    let callee_ty = check_expr(
        callee,
        fn_sigs,
        struct_defs,
        vis,
        vars,
        freed,
        borrows,
        mem_mode,
    )?;
    let mut call_borrows: HashMap<String, (bool, bool)> = HashMap::new();
    for a in args {
        if let Expr::Borrow {
            mutable,
            expr: bexpr,
            span: bspan,
            lang: blang,
        } = a
        {
            if let Some(owner) = BorrowState::place_path(bexpr) {
                let mut conflict = false;
                for (existing, (has_sh, has_mu)) in &call_borrows {
                    if BorrowState::places_overlap(existing, &owner)
                        && ((*mutable && (*has_sh || *has_mu)) || (!*mutable && *has_mu))
                    {
                        conflict = true;
                        break;
                    }
                }
                if conflict {
                    let msg = match blang {
                        Lang::Spanish => format!(
                            "Conflicto de préstamos en llamada: '{}' se presta más de una vez de forma incompatible",
                            owner
                        ),
                        Lang::English => format!(
                            "Borrow conflict in call: '{}' is borrowed incompatibly more than once",
                            owner
                        ),
                    };
                    return Err(Diagnostic::new(*bspan, *blang, msg));
                }
                let entry = call_borrows.entry(owner).or_insert((false, false));
                if *mutable {
                    entry.1 = true;
                } else {
                    entry.0 = true;
                }
            }
        }
        check_expr(a, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
    }
    match callee_ty {
        ZenType::Fn { params, ret } => {
            if params.len() != args.len() {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "La expresión de función espera {} argumentos, pero recibió {}",
                        params.len(),
                        args.len()
                    ),
                    Lang::English => format!(
                        "Function expression expects {} arguments, got {}",
                        params.len(),
                        args.len()
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            Ok(*ret)
        }
        ZenType::Unknown => Ok(ZenType::Unknown),
        other => {
            let msg = match lang {
                Lang::Spanish => format!("No se puede invocar valor de tipo {:?}", other),
                Lang::English => format!("Cannot call value of type {:?}", other),
            };
            Err(Diagnostic::new(span, lang, msg))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check_closure_expr(
    params: &[Param],
    return_type: Option<&ZenType>,
    captures: &[(String, Option<ZenType>)],
    body: &[Stmt],
    span: Span,
    lang: Lang,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vis: &VisibilityRules,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    let mut c_vars = HashMap::new();
    for (cname, cty) in captures {
        if freed.contains(cname) {
            let msg = match lang {
                Lang::Spanish => format!("Uso después de liberar al capturar '{}'", cname),
                Lang::English => format!("Use-after-free while capturing '{}'", cname),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        if let Some(vt) = vars.get(cname) {
            c_vars.insert(cname.clone(), vt.clone());
        } else if let Some(sig) = fn_sigs.get(cname) {
            c_vars.insert(
                cname.clone(),
                ZenType::Fn {
                    params: sig.params.clone(),
                    ret: Box::new(sig.ret.clone()),
                },
            );
        } else if let Some(t) = cty {
            c_vars.insert(cname.clone(), t.clone());
        } else {
            let msg = match lang {
                Lang::Spanish => format!(
                    "Variable '{}' capturada por el cierre no está definida",
                    cname
                ),
                Lang::English => {
                    format!("Variable '{}' captured by closure is not defined", cname)
                }
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
    }
    let param_tys: Vec<ZenType> = params
        .iter()
        .map(|p| {
            let ty = p.ty.clone().unwrap_or(ZenType::Unknown);
            c_vars.insert(p.name.clone(), ty.clone());
            ty
        })
        .collect();
    let mut c_freed = freed.clone();
    let mut c_borrows = BorrowState::default();
    let mut c_mem = mem_mode;
    for s in body {
        check_stmt(
            s,
            fn_sigs,
            struct_defs,
            vis,
            &mut c_vars,
            &mut c_freed,
            &mut c_borrows,
            &mut c_mem,
            return_type,
            false,
        )?;
    }
    let ret_ty = return_type.cloned().unwrap_or(ZenType::Int);
    Ok(ZenType::Fn {
        params: param_tys,
        ret: Box::new(ret_ty),
    })
}
