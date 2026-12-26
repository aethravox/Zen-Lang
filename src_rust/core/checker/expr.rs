use std::collections::{HashMap, HashSet};

use super::super::ast::{BinOp, Expr, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode};
use super::collections::{check_collection_call, check_collection_index};
use super::{check_stmt, types_compatible, BorrowState, FnSig, VisibilityRules};

#[allow(clippy::too_many_arguments)]
pub(super) fn check_expr(
    expr: &Expr,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vis: &VisibilityRules,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    borrows: &BorrowState,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    match expr {
        Expr::Int(_, _) => Ok(ZenType::Int),
        Expr::Float(_, _) => Ok(ZenType::Float),
        Expr::Bool(_, _) => Ok(ZenType::Bool),
        Expr::Str(_, _) => Ok(ZenType::Str),
        Expr::ListLit(items, _) => {
            let mut elem_ty: Option<ZenType> = None;
            for item in items {
                let it = check_expr(
                    item,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                )?;
                if it != ZenType::Unknown {
                    match &elem_ty {
                        None => elem_ty = Some(it),
                        Some(prev) if !types_compatible(prev, &it) => {
                            elem_ty = Some(ZenType::Unknown);
                        }
                        _ => {}
                    }
                }
            }
            match elem_ty {
                Some(t) if t != ZenType::Unknown => Ok(ZenType::ListOf(Box::new(t))),
                _ => Ok(ZenType::List),
            }
        }
        Expr::MapLit {
            entries,
            key_ty,
            val_ty,
            span,
        } => {
            let mut k_inferred = key_ty.clone();
            let mut v_inferred = val_ty.clone();
            for (k, v) in entries {
                let kt = check_expr(k, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
                let vt = check_expr(v, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
                if let Some(ref ek) = k_inferred {
                    if !types_compatible(ek, &kt) {
                        return Err(Diagnostic::new(
                            k.span(),
                            Lang::Spanish,
                            format!(
                                "Clave incompatible en literal de mapa: se esperaba {:?}, se encontró {:?}",
                                ek, kt
                            ),
                        ));
                    }
                } else if kt != ZenType::Unknown {
                    k_inferred = Some(kt);
                }
                if let Some(ref ev) = v_inferred {
                    if !types_compatible(ev, &vt) {
                        return Err(Diagnostic::new(
                            v.span(),
                            Lang::Spanish,
                            format!(
                                "Valor incompatible en literal de mapa: se esperaba {:?}, se encontró {:?}",
                                ev, vt
                            ),
                        ));
                    }
                } else if vt != ZenType::Unknown {
                    v_inferred = Some(vt);
                }
            }
            let _ = span;
            Ok(ZenType::Map {
                key: Box::new(k_inferred.unwrap_or(ZenType::Unknown)),
                val: Box::new(v_inferred.unwrap_or(ZenType::Unknown)),
            })
        }
        Expr::Index {
            target,
            index,
            span,
        } => {
            let tty = check_expr(
                target,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                mem_mode,
            )?;
            let ity = check_expr(
                index,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                mem_mode,
            )?;
            check_collection_index(tty.deref_ty(), &ity, *span)
        }
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => {
            let t = check_expr(
                target,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                mem_mode,
            )?;
            if let ZenType::Struct(sname) = t.deref_ty().clone() {
                if vis.is_field_private(&sname, field) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "El campo '{}.{}' es privado y no es accesible desde este módulo",
                            sname, field
                        ),
                        Lang::English => format!(
                            "Field '{}.{}' is private and cannot be accessed from this module",
                            sname, field
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                if let Some(fields) = struct_defs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        return Ok(fty.clone());
                    }
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("La estructura '{}' no tiene el campo '{}'", sname, field)
                        }
                        Lang::English => format!("Struct '{}' has no field '{}'", sname, field),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Ok(ZenType::Unknown)
        }
        Expr::Var(name, span) => {
            if freed.contains(name) {
                return Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    format!(
                        "Uso después de liberar (use-after-free) de la variable '{}'",
                        name
                    ),
                ));
            }
            if let Some(ty) = vars.get(name) {
                return Ok(ty.clone());
            }
            if vis.is_fn_private(name) {
                return Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    format!(
                        "La función '{}' es privada y no es accesible desde este módulo",
                        name
                    ),
                ));
            }
            if let Some(sig) = fn_sigs.get(name) {
                return Ok(ZenType::Fn {
                    params: sig.params.clone(),
                    ret: Box::new(sig.ret.clone()),
                });
            }
            Err(Diagnostic::new(
                *span,
                Lang::Spanish,
                format!("Variable '{}' no definida en este ámbito", name),
            ))
        }
        Expr::Alloc { size, span, lang } => {
            if mem_mode != MemoryMode::Manual {
                let msg = match lang {
                    Lang::Spanish => "No puedes usar 'reservar' en modo Memoria \"auto\". Activa Memoria \"manual\" o un bloque 'manual:'",
                    Lang::English => "Cannot use 'alloc' in Memory \"auto\" mode. Enable Memory \"manual\" or a 'manual:' block",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            check_expr(size, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            Ok(ZenType::Ptr)
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            check_expr(cond, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            let then_ty = check_expr(
                then_expr,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                mem_mode,
            )?;
            let else_ty = check_expr(
                else_expr,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                mem_mode,
            )?;
            if then_ty != ZenType::Unknown {
                Ok(then_ty)
            } else {
                Ok(else_ty)
            }
        }
        Expr::Unary { op, expr, .. } => {
            let t = check_expr(expr, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            match op {
                UnaryOp::Neg => Ok(t),
                UnaryOp::Not => Ok(ZenType::Bool),
                UnaryOp::BitNot => Ok(ZenType::Int),
            }
        }
        Expr::Borrow {
            mutable,
            expr,
            span,
            lang,
        } => {
            let inner_ty = check_expr(expr, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            if let Some(owner) = BorrowState::root_var(expr) {
                if *mutable && matches!(vars.get(owner), Some(ZenType::Ref { mutable: false, .. })) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede prestar de forma mutable '&mut' la referencia inmutable '{}'",
                            owner
                        ),
                        Lang::English => format!(
                            "Cannot mutably borrow '&mut' immutable reference '{}'",
                            owner
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                let (has_shared, has_mut, holder) = borrows.owner_borrow_status(owner);
                if *mutable && (has_shared || has_mut) {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Préstamo mutable inválido de '{}': ya tiene un préstamo activo por '{}'",
                            owner, hname
                        ),
                        Lang::English => format!(
                            "Invalid mutable borrow of '{}': already borrowed by '{}'",
                            owner, hname
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                if !*mutable && has_mut {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Préstamo inmutable inválido de '{}': ya existe un préstamo mutable activo por '{}'",
                            owner, hname
                        ),
                        Lang::English => format!(
                            "Invalid immutable borrow of '{}': already mutably borrowed by '{}'",
                            owner, hname
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Ok(ZenType::Ref {
                mutable: *mutable,
                inner: Box::new(inner_ty.deref_ty().clone()),
            })
        }
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => {
            let lt = check_expr(left, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            let rt = check_expr(right, fn_sigs, struct_defs, vis, vars, freed, borrows, mem_mode)?;
            match op {
                BinOp::Add => {
                    if lt == ZenType::Str || rt == ZenType::Str {
                        Ok(ZenType::Str)
                    } else if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else {
                        Ok(ZenType::Int)
                    }
                }
                BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                    if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else if (lt == ZenType::Int || lt == ZenType::Unknown)
                        && (rt == ZenType::Int || rt == ZenType::Unknown)
                    {
                        Ok(ZenType::Int)
                    } else {
                        Err(Diagnostic::new(
                            *span,
                            Lang::Spanish,
                            format!("Operación aritmética inválida entre {:?} y {:?}", lt, rt),
                        ))
                    }
                }
                BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                    if (lt == ZenType::Int || lt == ZenType::Unknown)
                        && (rt == ZenType::Int || rt == ZenType::Unknown)
                    {
                        Ok(ZenType::Int)
                    } else {
                        Err(Diagnostic::new(
                            *span,
                            Lang::Spanish,
                            format!("Operación bit a bit inválida entre {:?} y {:?}", lt, rt),
                        ))
                    }
                }
                BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    Ok(ZenType::Bool)
                }
                BinOp::And | BinOp::Or => Ok(ZenType::Bool),
            }
        }
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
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
                    return Err(Diagnostic::new(*span, *lang, msg));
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
                    return Err(Diagnostic::new(*span, *lang, msg));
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
                    if let Some(owner) = BorrowState::root_var(bexpr) {
                        let entry = call_borrows.entry(owner.to_string()).or_insert((false, false));
                        if (*mutable && (entry.0 || entry.1)) || (!*mutable && entry.1) {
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
            if let Some(ret_ty) = check_collection_call(callee, &arg_tys, args, *span, *lang)? {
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
                            return Err(Diagnostic::new(*span, *lang, msg));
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
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                Ok(sig.ret.clone())
            } else {
                let msg = match lang {
                    Lang::Spanish => format!("Función '{}' no declarada", callee),
                    Lang::English => format!("Undeclared function '{}'", callee),
                };
                Err(Diagnostic::new(*span, *lang, msg))
            }
        }
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => {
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
                    if let Some(owner) = BorrowState::root_var(bexpr) {
                        let entry = call_borrows.entry(owner.to_string()).or_insert((false, false));
                        if (*mutable && (entry.0 || entry.1)) || (!*mutable && entry.1) {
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
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                    Ok(*ret)
                }
                ZenType::Unknown => Ok(ZenType::Unknown),
                other => {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("No se puede invocar valor de tipo {:?}", other)
                        }
                        Lang::English => format!("Cannot call value of type {:?}", other),
                    };
                    Err(Diagnostic::new(*span, *lang, msg))
                }
            }
        }
        Expr::Closure {
            params,
            return_type,
            captures,
            body,
            span,
            lang,
            ..
        } => {
            let mut c_vars = HashMap::new();
            for (cname, cty) in captures {
                if freed.contains(cname) {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("Uso después de liberar al capturar '{}'", cname)
                        }
                        Lang::English => {
                            format!("Use-after-free while capturing '{}'", cname)
                        }
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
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
                    return Err(Diagnostic::new(*span, *lang, msg));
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
                    return_type.as_ref(),
                    false,
                )?;
            }
            let ret_ty = return_type.clone().unwrap_or(ZenType::Int);
            Ok(ZenType::Fn {
                params: param_tys,
                ret: Box::new(ret_ty),
            })
        }
    }
}
