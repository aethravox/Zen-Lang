use std::collections::{HashMap, HashSet};

use super::ast::{Expr, Program, Stmt, ZenType};
use super::diagnostics::{Diagnostic, Lang, MemoryMode};

mod builtins;
mod collections;
mod expr;

pub use builtins::builtin_fn_sigs;
use collections::check_collection_index_assign;
use expr::check_expr;

pub(super) fn types_compatible(expected: &ZenType, actual: &ZenType) -> bool {
    if expected == actual || *expected == ZenType::Unknown || *actual == ZenType::Unknown {
        return true;
    }
    match (expected, actual) {
        (ZenType::List, ZenType::ListOf(_)) | (ZenType::ListOf(_), ZenType::List) => true,
        (ZenType::ListOf(e), ZenType::ListOf(a)) => types_compatible(e, a),
        (
            ZenType::Map { key: ek, val: ev },
            ZenType::Map { key: ak, val: av },
        ) => types_compatible(ek, ak) && types_compatible(ev, av),
        (
            ZenType::Fn {
                params: ep,
                ret: er,
            },
            ZenType::Fn {
                params: ap,
                ret: ar,
            },
        ) => {
            ep.len() == ap.len()
                && ep
                    .iter()
                    .zip(ap.iter())
                    .all(|(e, a)| types_compatible(e, a))
                && types_compatible(er, ar)
        }
        _ => false,
    }
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<ZenType>,
    pub ret: ZenType,
}

#[derive(Debug, Clone)]
pub struct CheckedInfo {
    pub fn_sigs: HashMap<String, FnSig>,
    pub struct_defs: HashMap<String, Vec<(String, ZenType)>>,
    pub var_types: HashMap<String, ZenType>,
}

pub fn check_program(
    program: &Program,
    external_fns: &HashMap<String, FnSig>,
    external_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> Result<CheckedInfo, Diagnostic> {
    let mut fn_sigs = builtin_fn_sigs();
    for (k, v) in external_fns {
        fn_sigs.insert(k.clone(), v.clone());
    }

    let mut struct_defs = external_structs.clone();
    for s in &program.structs {
        let fields: Vec<(String, ZenType)> = s
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
            .collect();
        let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
        fn_sigs.insert(
            s.name.clone(),
            FnSig {
                params,
                ret: ZenType::Struct(s.name.clone()),
            },
        );
        struct_defs.insert(s.name.clone(), fields);
    }

    for f in &program.functions {
        let params = f
            .params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
            .collect();
        let ret = f.return_type.clone().unwrap_or(ZenType::Int);
        fn_sigs.insert(f.name.clone(), FnSig { params, ret });
    }

    let mut global_vars = HashMap::new();
    let mut freed_vars = HashSet::new();
    let mut mem_mode = program.initial_memory;

    for stmt in &program.top_stmts {
        check_stmt(
            stmt,
            &fn_sigs,
            &struct_defs,
            &mut global_vars,
            &mut freed_vars,
            &mut mem_mode,
            None,
            false,
        )?;
    }

    for f in &program.functions {
        let mut local_vars = global_vars.clone();
        let mut local_freed = HashSet::new();
        for p in &f.params {
            local_vars.insert(p.name.clone(), p.ty.clone().unwrap_or(ZenType::Int));
        }
        let mut fn_mem = mem_mode;
        let expected_ret = f.return_type.clone();
        for stmt in &f.body {
            check_stmt(
                stmt,
                &fn_sigs,
                &struct_defs,
                &mut local_vars,
                &mut local_freed,
                &mut fn_mem,
                expected_ret.as_ref(),
                false,
            )?;
        }
    }

    Ok(CheckedInfo {
        fn_sigs,
        struct_defs,
        var_types: global_vars,
    })
}

pub(super) fn check_stmt(
    stmt: &Stmt,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vars: &mut HashMap<String, ZenType>,
    freed: &mut HashSet<String>,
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
            *mem_mode = MemoryMode::Manual;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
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
            let inferred = check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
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
            let tty = check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            let ity = check_expr(index, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            let vty = check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            check_collection_index_assign(&tty, &ity, &vty, *span, *lang)?;
            Ok(())
        }
        Stmt::FieldAssign {
            target,
            field,
            value,
            span,
            lang,
        } => {
            let t = check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            let vty = check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            if let ZenType::Struct(sname) = t {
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
            check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            Ok(())
        }
        Stmt::Return { value, span, lang } => {
            if let Some(v) = value {
                let got = check_expr(v, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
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
            check_expr(cond, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            for s in then_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            for s in else_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            check_expr(cond, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
            Ok(())
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            check_expr(start, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            check_expr(end, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            vars.insert(var.clone(), ZenType::Int);
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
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
                check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
                freed.insert(name.clone());
            } else {
                check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            }
            Ok(())
        }
        Stmt::ExprStmt { expr, .. } => {
            check_expr(expr, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            Ok(())
        }
    }
}
