use std::collections::{HashMap, HashSet};

use super::super::ast::{Expr, Stmt, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode};
use super::collections::check_collection_index_assign;
use super::expr::check_expr;
use super::{types_compatible, BorrowState, FnSig, VisibilityRules};

#[allow(clippy::too_many_arguments)]
pub(super) fn check_stmt(
    stmt: &Stmt,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vis: &VisibilityRules,
    vars: &mut HashMap<String, ZenType>,
    freed: &mut HashSet<String>,
    borrows: &mut BorrowState,
    mem_mode: &mut MemoryMode,
    expected_ret: Option<&ZenType>,
    in_loop: bool,
) -> Result<(), Diagnostic> {
    match stmt {
        Stmt::LanguageSwitch { .. }
        | Stmt::PlatformDirective { .. }
        | Stmt::RegisterDirective { .. } => Ok(()),
        Stmt::MemorySwitch { mode, .. } => {
            *mem_mode = *mode;
            Ok(())
        }
        Stmt::ManualBlock { body, .. } => {
            let prev = *mem_mode;
            let saved_borrows = borrows.clone();
            *mem_mode = MemoryMode::Manual;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            *borrows = saved_borrows;
            *mem_mode = prev;
            Ok(())
        }
        Stmt::Assign {
            name,
            ty,
            value,
            span,
            lang,
        } => {
            let (has_shared, has_mut, holder) = borrows.owner_borrow_status(name);
            if has_shared || has_mut {
                let hname = holder.unwrap_or_else(|| "?".to_string());
                let msg = match lang {
                    Lang::Spanish => format!(
                        "No se puede modificar '{}' mientras está prestada por '{}'",
                        name, hname
                    ),
                    Lang::English => format!(
                        "Cannot mutate '{}' while it is borrowed by '{}'",
                        name, hname
                    ),
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            let inferred = check_expr(
                value,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            if let Some(explicit) = ty {
                if !types_compatible(explicit, &inferred) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Tipo incompatible para '{}': se declaró {:?} pero se asignó {:?}",
                            name, explicit, inferred
                        ),
                        Lang::English => format!(
                            "Type mismatch for '{}': declared {:?} but assigned {:?}",
                            name, explicit, inferred
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            borrows.release_holder(name);
            if let Expr::Borrow { mutable, expr, .. } = value {
                if let Some(owner) = BorrowState::place_path(expr) {
                    borrows.active.insert(name.clone(), (owner, *mutable));
                }
            }
            vars.insert(name.clone(), ty.clone().unwrap_or(inferred));
            freed.remove(name);
            Ok(())
        }
        Stmt::IndexAssign {
            target,
            index,
            value,
            span,
            lang,
        } => {
            let tty = check_expr(
                target,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            if matches!(tty, ZenType::Ref { mutable: false, .. }) {
                let msg = match lang {
                    Lang::Spanish => "No se puede modificar un elemento a través de una referencia inmutable '&'",
                    Lang::English => "Cannot mutate element through an immutable '&' reference",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            let ity = check_expr(
                index,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            let vty = check_expr(
                value,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            check_collection_index_assign(tty.deref_ty(), &ity, &vty, *span, *lang)?;
            Ok(())
        }
        Stmt::FieldAssign {
            target,
            field,
            value,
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
                *mem_mode,
            )?;
            let vty = check_expr(
                value,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            if matches!(t, ZenType::Ref { mutable: false, .. }) {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "No se puede modificar el campo '{}' a través de una referencia inmutable '&'",
                        field
                    ),
                    Lang::English => format!(
                        "Cannot mutate field '{}' through an immutable '&' reference",
                        field
                    ),
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            if let Some(target_path) = BorrowState::place_path(target) {
                let full_path = format!("{}.{}", target_path, field);
                let (has_shared, has_mut, holder) = borrows.owner_borrow_status(&full_path);
                if has_shared || has_mut {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede modificar '{}.{}' mientras '{}' está prestada por '{}'",
                            target_path, field, target_path, hname
                        ),
                        Lang::English => format!(
                            "Cannot mutate '{}.{}' while '{}' is borrowed by '{}'",
                            target_path, field, target_path, hname
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            if let ZenType::Struct(sname) = t.deref_ty().clone() {
                if vis.is_field_private(&sname, field) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "El campo '{}.{}' es privado y no puede modificarse desde este módulo",
                            sname, field
                        ),
                        Lang::English => format!(
                            "Field '{}.{}' is private and cannot be modified from this module",
                            sname, field
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                if let Some(fields) = struct_defs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        if !types_compatible(fty, &vty) {
                            let msg = match lang {
                                Lang::Spanish => format!(
                                    "Tipo incompatible al asignar '{}.{}': se esperaba {:?}, se encontró {:?}",
                                    sname, field, fty, vty
                                ),
                                Lang::English => format!(
                                    "Type mismatch assigning '{}.{}': expected {:?}, found {:?}",
                                    sname, field, fty, vty
                                ),
                            };
                            return Err(Diagnostic::new(*span, *lang, msg));
                        }
                    } else {
                        let msg = match lang {
                            Lang::Spanish => {
                                format!("La estructura '{}' no tiene el campo '{}'", sname, field)
                            }
                            Lang::English => format!("Struct '{}' has no field '{}'", sname, field),
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                }
            }
            Ok(())
        }
        Stmt::Print { value, .. } => {
            check_expr(
                value,
                fn_sigs,
                struct_defs,
                vis,
                vars,
                freed,
                borrows,
                *mem_mode,
            )?;
            Ok(())
        }
        Stmt::Return { value, span, lang } => {
            if let Some(v) = value {
                let got = check_expr(v, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
                if let Some(exp) = expected_ret {
                    if !types_compatible(exp, &got) {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "Tipo de retorno inválido: se esperaba {:?}, se encontró {:?}",
                                exp, got
                            ),
                            Lang::English => {
                                format!("Return type mismatch: expected {:?}, found {:?}", exp, got)
                            }
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                }
            }
            Ok(())
        }
        Stmt::Break { span, lang } => {
            if !in_loop {
                let msg = match lang {
                    Lang::Spanish => "'romper' solo puede usarse dentro de un bucle",
                    Lang::English => "'break' can only be used inside a loop",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            Ok(())
        }
        Stmt::Continue { span, lang } => {
            if !in_loop {
                let msg = match lang {
                    Lang::Spanish => "'continuar' solo puede usarse dentro de un bucle",
                    Lang::English => "'continue' can only be used inside a loop",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            Ok(())
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            check_expr(cond, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
            let saved_then = borrows.clone();
            for s in then_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            *borrows = saved_then.clone();
            for s in else_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            *borrows = saved_then;
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            check_expr(cond, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
            let saved_borrows = borrows.clone();
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
            *borrows = saved_borrows;
            Ok(())
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            check_expr(start, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
            check_expr(end, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
            vars.insert(var.clone(), ZenType::Int);
            let saved_borrows = borrows.clone();
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
            *borrows = saved_borrows;
            Ok(())
        }
        Stmt::Free { target, span, lang } => {
            if *mem_mode != MemoryMode::Manual {
                let msg = match lang {
                    Lang::Spanish => "No puedes usar 'liberar' en modo Memoria \"auto\". Activa Memoria \"manual\" o usa un bloque 'manual:'",
                    Lang::English => "Cannot use 'free' in Memory \"auto\" mode. Enable Memory \"manual\" or wrap in a 'manual:' block",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            if let Expr::Var(ref name, v_span) = target {
                if freed.contains(name) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Doble liberación detectada sobre '{}' (seguridad de memoria)",
                            name
                        ),
                        Lang::English => {
                            format!("Double-free detected on '{}' (memory safety)", name)
                        }
                    };
                    return Err(Diagnostic::new(*v_span, *lang, msg));
                }
                check_expr(
                    target,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    *mem_mode,
                )?;
                freed.insert(name.clone());
            } else {
                check_expr(
                    target,
                    fn_sigs,
                    struct_defs,
                    vis,
                    vars,
                    freed,
                    borrows,
                    *mem_mode,
                )?;
            }
            Ok(())
        }
        Stmt::ExprStmt { expr, .. } => {
            check_expr(expr, fn_sigs, struct_defs, vis, vars, freed, borrows, *mem_mode)?;
            Ok(())
        }
    }
}
