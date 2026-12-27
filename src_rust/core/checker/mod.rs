use std::collections::{HashMap, HashSet};

use super::ast::{Expr, Program, Stmt, ZenType};
use super::diagnostics::{Diagnostic, Lang, MemoryMode};

mod builtins;
mod collections;
mod expr;
mod ownership;

pub use builtins::builtin_fn_sigs;
use collections::check_collection_index_assign;
use expr::check_expr;
use ownership::OwnershipState;

#[derive(Debug, Clone, Default)]
pub struct VisibilityRules {
    pub private_fns: HashSet<String>,
    pub private_structs: HashSet<String>,
    pub private_fields: HashMap<String, HashSet<String>>,
}

impl VisibilityRules {
    pub fn is_fn_private(&self, name: &str) -> bool {
        self.private_fns.contains(name)
    }

    pub fn is_struct_private(&self, name: &str) -> bool {
        self.private_structs.contains(name)
    }

    pub fn is_field_private(&self, struct_name: &str, field: &str) -> bool {
        self.private_fields
            .get(struct_name)
            .map(|set| set.contains(field))
            .unwrap_or(false)
    }
}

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
        (
            ZenType::Ref {
                mutable: em,
                inner: ei,
            },
            ZenType::Ref {
                mutable: am,
                inner: ai,
            },
        ) => (!em || *am) && types_compatible(ei, ai),
        (ZenType::Ref { inner: ei, .. }, actual) => types_compatible(ei, actual),
        (expected, ZenType::Ref { inner: ai, .. }) => types_compatible(expected, ai),
        _ => false,
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct BorrowState {
    // binding_name -> (owner_var_name, is_mut)
    pub(super) active: HashMap<String, (String, bool)>,
}

impl BorrowState {
    pub(super) fn owner_borrow_status(&self, owner: &str) -> (bool, bool, Option<String>) {
        let mut has_shared = false;
        let mut has_mut = false;
        let mut first_holder = None;
        for (holder, (o, is_mut)) in &self.active {
            if o == owner {
                if *is_mut {
                    has_mut = true;
                } else {
                    has_shared = true;
                }
                if first_holder.is_none() {
                    first_holder = Some(holder.clone());
                }
            }
        }
        (has_shared, has_mut, first_holder)
    }

    pub(super) fn release_holder(&mut self, holder: &str) {
        self.active.remove(holder);
    }

    pub(super) fn root_var(expr: &Expr) -> Option<&str> {
        match expr {
            Expr::Var(name, _) => Some(name.as_str()),
            Expr::FieldAccess { target, .. } | Expr::Index { target, .. } => Self::root_var(target),
            Expr::Borrow { expr, .. } => Self::root_var(expr),
            _ => None,
        }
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
    check_program_with_visibility(
        program,
        external_fns,
        external_structs,
        &VisibilityRules::default(),
    )
}

pub fn check_program_with_visibility(
    program: &Program,
    external_fns: &HashMap<String, FnSig>,
    external_structs: &HashMap<String, Vec<(String, ZenType)>>,
    visibility: &VisibilityRules,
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

    for ef in &program.extern_fns {
        let params = ef
            .params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
            .collect();
        fn_sigs.insert(
            ef.name.clone(),
            FnSig {
                params,
                ret: ef.return_type.clone(),
            },
        );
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
    let mut global_borrows = BorrowState::default();
    let mut global_ownership = OwnershipState::default();
    let mut mem_mode = program.initial_memory;

    for stmt in &program.top_stmts {
        check_stmt(
            stmt,
            &fn_sigs,
            &struct_defs,
            visibility,
            &mut global_vars,
            &mut freed_vars,
            &mut global_borrows,
            &mut mem_mode,
            None,
            false,
        )?;
        track_ownership_stmt(stmt, &global_vars, &global_borrows, &mut global_ownership)?;
    }

    for f in &program.functions {
        let mut local_vars = global_vars.clone();
        let mut local_freed = HashSet::new();
        let mut local_borrows = BorrowState::default();
        let mut local_ownership = OwnershipState::default();
        for p in &f.params {
            local_vars.insert(p.name.clone(), p.ty.clone().unwrap_or(ZenType::Int));
            local_ownership.declare_local(&p.name);
        }
        let mut fn_mem = mem_mode;
        let expected_ret = f.return_type.clone();
        for stmt in &f.body {
            check_stmt(
                stmt,
                &fn_sigs,
                &struct_defs,
                visibility,
                &mut local_vars,
                &mut local_freed,
                &mut local_borrows,
                &mut fn_mem,
                expected_ret.as_ref(),
                false,
            )?;
            track_ownership_stmt(stmt, &local_vars, &local_borrows, &mut local_ownership)?;
        }
    }

    Ok(CheckedInfo {
        fn_sigs,
        struct_defs,
        var_types: global_vars,
    })
}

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
                if let Some(owner) = BorrowState::root_var(expr) {
                    borrows
                        .active
                        .insert(name.clone(), (owner.to_string(), *mutable));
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
            if let Some(root) = BorrowState::root_var(target) {
                let (has_shared, has_mut, holder) = borrows.owner_borrow_status(root);
                if has_shared || has_mut {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede modificar '{}.{}' mientras '{}' está prestada por '{}'",
                            root, field, root, hname
                        ),
                        Lang::English => format!(
                            "Cannot mutate '{}.{}' while '{}' is borrowed by '{}'",
                            root, field, root, hname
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
                let (has_shared, has_mut, holder) = borrows.owner_borrow_status(name);
                if has_shared || has_mut {
                    let hname = holder.unwrap_or_else(|| "?".to_string());
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede liberar '{}' mientras está prestada por '{}'",
                            name, hname
                        ),
                        Lang::English => format!(
                            "Cannot free '{}' while it is borrowed by '{}'",
                            name, hname
                        ),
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

fn track_ownership_expr(
    expr: &Expr,
    vars: &HashMap<String, ZenType>,
    borrows: &BorrowState,
    own: &mut OwnershipState,
) -> Result<(), Diagnostic> {
    match expr {
        Expr::Var(name, span) => own.check_usable(name, *span, Lang::Spanish),
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
            if (callee == "mover" || callee == "move") && args.len() == 1 {
                if let Expr::Var(ref name, _) = args[0] {
                    return own.transfer_move(name, vars.get(name), borrows, *span, *lang);
                }
            }
            for a in args {
                track_ownership_expr(a, vars, borrows, own)?;
            }
            Ok(())
        }
        Expr::Borrow { expr: inner, .. } | Expr::Unary { expr: inner, .. } => {
            track_ownership_expr(inner, vars, borrows, own)
        }
        Expr::Binary { left, right, .. } => {
            track_ownership_expr(left, vars, borrows, own)?;
            track_ownership_expr(right, vars, borrows, own)
        }
        Expr::FieldAccess { target, .. } => track_ownership_expr(target, vars, borrows, own),
        Expr::Index { target, index, .. } => {
            track_ownership_expr(target, vars, borrows, own)?;
            track_ownership_expr(index, vars, borrows, own)
        }
        Expr::ListLit(items, _) => {
            for item in items {
                track_ownership_expr(item, vars, borrows, own)?;
            }
            Ok(())
        }
        Expr::MapLit { entries, .. } => {
            for (k, v) in entries {
                track_ownership_expr(k, vars, borrows, own)?;
                track_ownership_expr(v, vars, borrows, own)?;
            }
            Ok(())
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            track_ownership_expr(cond, vars, borrows, own)?;
            track_ownership_expr(then_expr, vars, borrows, own)?;
            track_ownership_expr(else_expr, vars, borrows, own)
        }
        _ => Ok(()),
    }
}

fn track_ownership_stmt(
    stmt: &Stmt,
    vars: &HashMap<String, ZenType>,
    borrows: &BorrowState,
    own: &mut OwnershipState,
) -> Result<(), Diagnostic> {
    match stmt {
        Stmt::Assign { name, value, .. } => {
            track_ownership_expr(value, vars, borrows, own)?;
            own.declare_local(name);
            Ok(())
        }
        Stmt::Return { value, span, lang } => {
            if let Some(v) = value {
                track_ownership_expr(v, vars, borrows, own)?;
                own.check_no_dangling_return(v, *span, *lang)?;
            }
            Ok(())
        }
        Stmt::Print { value, .. } | Stmt::ExprStmt { expr: value, .. } => {
            track_ownership_expr(value, vars, borrows, own)
        }
        Stmt::IndexAssign {
            target,
            index,
            value,
            ..
        } => {
            track_ownership_expr(target, vars, borrows, own)?;
            track_ownership_expr(index, vars, borrows, own)?;
            track_ownership_expr(value, vars, borrows, own)
        }
        Stmt::FieldAssign { target, value, .. } => {
            track_ownership_expr(target, vars, borrows, own)?;
            track_ownership_expr(value, vars, borrows, own)
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            track_ownership_expr(cond, vars, borrows, own)?;
            let mut then_own = own.clone();
            for s in then_body {
                track_ownership_stmt(s, vars, borrows, &mut then_own)?;
            }
            let mut else_own = own.clone();
            for s in else_body {
                track_ownership_stmt(s, vars, borrows, &mut else_own)?;
            }
            own.merge_branches(&then_own, &else_own);
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            track_ownership_expr(cond, vars, borrows, own)?;
            let snapshot = own.clone();
            let mut loop_own = own.clone();
            for s in body {
                track_ownership_stmt(s, vars, borrows, &mut loop_own)?;
            }
            own.merge_branches(&loop_own, &snapshot);
            Ok(())
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            track_ownership_expr(start, vars, borrows, own)?;
            track_ownership_expr(end, vars, borrows, own)?;
            let snapshot = own.clone();
            let mut loop_own = own.clone();
            loop_own.declare_local(var);
            for s in body {
                track_ownership_stmt(s, vars, borrows, &mut loop_own)?;
            }
            own.merge_branches(&loop_own, &snapshot);
            Ok(())
        }
        Stmt::ManualBlock { body, .. } => {
            for s in body {
                track_ownership_stmt(s, vars, borrows, own)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
