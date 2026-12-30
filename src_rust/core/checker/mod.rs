use std::collections::{HashMap, HashSet};

use super::ast::{Expr, Program, ZenType};
use super::diagnostics::Diagnostic;

mod builtins;
mod builtins_io;
mod collections;
mod expr;
mod expr_call;
mod stmt;

pub use builtins::builtin_fn_sigs;
use stmt::check_stmt;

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
    pub(super) fn places_overlap(a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        if a.len() < b.len() {
            b.as_bytes().get(a.len()) == Some(&b'.') && b.starts_with(a)
        } else if b.len() < a.len() {
            a.as_bytes().get(b.len()) == Some(&b'.') && a.starts_with(b)
        } else {
            false
        }
    }

    pub(super) fn owner_borrow_status(&self, owner: &str) -> (bool, bool, Option<String>) {
        let mut has_shared = false;
        let mut has_mut = false;
        let mut first_holder = None;
        for (holder, (o, is_mut)) in &self.active {
            if Self::places_overlap(o, owner) {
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

    pub(super) fn place_path(expr: &Expr) -> Option<String> {
        match expr {
            Expr::Var(name, _) => Some(name.clone()),
            Expr::FieldAccess { target, field, .. } => {
                Self::place_path(target).map(|p| format!("{}.{}", p, field))
            }
            Expr::Index { target, .. } => Self::place_path(target),
            Expr::Borrow { expr, .. } => Self::place_path(expr),
            _ => None,
        }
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
    }

    for f in &program.functions {
        let mut local_vars = global_vars.clone();
        let mut local_freed = HashSet::new();
        let mut local_borrows = BorrowState::default();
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
                visibility,
                &mut local_vars,
                &mut local_freed,
                &mut local_borrows,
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
