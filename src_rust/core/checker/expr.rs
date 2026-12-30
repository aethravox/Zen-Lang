use std::collections::{HashMap, HashSet};

use super::super::ast::{BinOp, Expr, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode};
use super::collections::check_collection_index;
use super::expr_call::{check_call_expr, check_call_indirect_expr, check_closure_expr};
use super::{types_compatible, BorrowState, FnSig, VisibilityRules};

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
            if let Some(owner_path) = BorrowState::place_path(expr) {
                let root_owner = BorrowState::root_var(expr).unwrap_or(owner_path.as_str());
                if *mutable
                    && matches!(vars.get(root_owner), Some(ZenType::Ref { mutable: false, .. }))
                {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede prestar de forma mutable '&mut' la referencia inmutable '{}'",
                            root_owner
                        ),
                        Lang::English => format!(
                            "Cannot mutably borrow '&mut' immutable reference '{}'",
                            root_owner
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                let (has_shared, has_mut, holder) = borrows.owner_borrow_status(&owner_path);
                if *mutable && (has_shared || has_mut) {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Préstamo mutable inválido de '{}': ya tiene un préstamo activo por '{}'",
                            owner_path, hname
                        ),
                        Lang::English => format!(
                            "Invalid mutable borrow of '{}': already borrowed by '{}'",
                            owner_path, hname
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                if !*mutable && has_mut {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Préstamo inmutable inválido de '{}': ya existe un préstamo mutable activo por '{}'",
                            owner_path, hname
                        ),
                        Lang::English => format!(
                            "Invalid immutable borrow of '{}': already mutably borrowed by '{}'",
                            owner_path, hname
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
        } => check_call_expr(
            callee,
            args,
            *span,
            *lang,
            fn_sigs,
            struct_defs,
            vis,
            vars,
            freed,
            borrows,
            mem_mode,
        ),
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => check_call_indirect_expr(
            callee,
            args,
            *span,
            *lang,
            fn_sigs,
            struct_defs,
            vis,
            vars,
            freed,
            borrows,
            mem_mode,
        ),
        Expr::Closure {
            params,
            return_type,
            captures,
            body,
            span,
            lang,
            ..
        } => check_closure_expr(
            params,
            return_type.as_ref(),
            captures,
            body,
            *span,
            *lang,
            fn_sigs,
            struct_defs,
            vis,
            vars,
            freed,
            mem_mode,
        ),
    }
}
