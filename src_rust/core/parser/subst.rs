use std::collections::HashMap;

use super::super::ast::{Expr, Stmt, ZenType};
use super::super::diagnostics::Span;

pub(super) fn mangle_ty(ty: &ZenType) -> String {
    match ty {
        ZenType::Int => "i64".to_string(),
        ZenType::Float => "f64".to_string(),
        ZenType::Bool => "bool".to_string(),
        ZenType::Str => "str".to_string(),
        ZenType::List => "list".to_string(),
        ZenType::ListOf(t) => format!("list_{}", mangle_ty(t)),
        ZenType::Map { key, val } => format!("map_{}_{}", mangle_ty(key), mangle_ty(val)),
        ZenType::Ptr => "ptr".to_string(),
        ZenType::Void => "void".to_string(),
        ZenType::Unknown => "unk".to_string(),
        ZenType::Struct(s) => s.clone(),
        ZenType::Fn { params, ret } => {
            let p: Vec<String> = params.iter().map(mangle_ty).collect();
            format!("fn_{}_r_{}", p.join("_"), mangle_ty(ret))
        }
        ZenType::Ref { mutable, inner } => {
            if *mutable {
                format!("ref_mut_{}", mangle_ty(inner))
            } else {
                format!("ref_{}", mangle_ty(inner))
            }
        }
    }
}

pub(super) fn subst_ty(ty: &ZenType, map: &HashMap<String, ZenType>) -> ZenType {
    match ty {
        ZenType::Struct(name) => map.get(name).cloned().unwrap_or_else(|| ty.clone()),
        ZenType::ListOf(inner) => ZenType::ListOf(Box::new(subst_ty(inner, map))),
        ZenType::Map { key, val } => ZenType::Map {
            key: Box::new(subst_ty(key, map)),
            val: Box::new(subst_ty(val, map)),
        },
        ZenType::Fn { params, ret } => ZenType::Fn {
            params: params.iter().map(|p| subst_ty(p, map)).collect(),
            ret: Box::new(subst_ty(ret, map)),
        },
        ZenType::Ref { mutable, inner } => ZenType::Ref {
            mutable: *mutable,
            inner: Box::new(subst_ty(inner, map)),
        },
        other => other.clone(),
    }
}

pub(super) fn subst_ty_expr(expr: Expr, map: &HashMap<String, ZenType>) -> Expr {
    match expr {
        Expr::ListLit(items, span) => Expr::ListLit(
            items.into_iter().map(|e| subst_ty_expr(e, map)).collect(),
            span,
        ),
        Expr::MapLit {
            entries,
            key_ty,
            val_ty,
            span,
        } => Expr::MapLit {
            entries: entries
                .into_iter()
                .map(|(k, v)| (subst_ty_expr(k, map), subst_ty_expr(v, map)))
                .collect(),
            key_ty: key_ty.map(|t| subst_ty(&t, map)),
            val_ty: val_ty.map(|t| subst_ty(&t, map)),
            span,
        },
        Expr::Index {
            target,
            index,
            span,
        } => Expr::Index {
            target: Box::new(subst_ty_expr(*target, map)),
            index: Box::new(subst_ty_expr(*index, map)),
            span,
        },
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => Expr::FieldAccess {
            target: Box::new(subst_ty_expr(*target, map)),
            field,
            span,
            lang,
        },
        Expr::Alloc { size, span, lang } => Expr::Alloc {
            size: Box::new(subst_ty_expr(*size, map)),
            span,
            lang,
        },
        Expr::Unary { op, expr, span } => Expr::Unary {
            op,
            expr: Box::new(subst_ty_expr(*expr, map)),
            span,
        },
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => Expr::Binary {
            op,
            left: Box::new(subst_ty_expr(*left, map)),
            right: Box::new(subst_ty_expr(*right, map)),
            span,
        },
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
            let new_callee = match map.get(&callee) {
                Some(ZenType::Struct(s)) => s.clone(),
                _ => callee,
            };
            Expr::Call {
                callee: new_callee,
                args: args.into_iter().map(|e| subst_ty_expr(e, map)).collect(),
                span,
                lang,
            }
        }
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => Expr::CallExpr {
            callee: Box::new(subst_ty_expr(*callee, map)),
            args: args.into_iter().map(|e| subst_ty_expr(e, map)).collect(),
            span,
            lang,
        },
        Expr::Closure {
            id,
            params,
            return_type,
            captures,
            body,
            span,
            lang,
        } => Expr::Closure {
            id,
            params: params
                .into_iter()
                .map(|mut p| {
                    p.ty = p.ty.map(|t| subst_ty(&t, map));
                    p
                })
                .collect(),
            return_type: return_type.map(|t| subst_ty(&t, map)),
            captures: captures
                .into_iter()
                .map(|(n, t)| (n, t.map(|ty| subst_ty(&ty, map))))
                .collect(),
            body: body.into_iter().map(|s| subst_ty_stmt(s, map)).collect(),
            span,
            lang,
        },
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            span,
        } => Expr::Ternary {
            cond: Box::new(subst_ty_expr(*cond, map)),
            then_expr: Box::new(subst_ty_expr(*then_expr, map)),
            else_expr: Box::new(subst_ty_expr(*else_expr, map)),
            span,
        },
        Expr::Borrow {
            mutable,
            expr,
            span,
            lang,
        } => Expr::Borrow {
            mutable,
            expr: Box::new(subst_ty_expr(*expr, map)),
            span,
            lang,
        },
        other => other,
    }
}

pub(super) fn subst_ty_stmt(stmt: Stmt, map: &HashMap<String, ZenType>) -> Stmt {
    match stmt {
        Stmt::ManualBlock { body, span } => Stmt::ManualBlock {
            body: body.into_iter().map(|s| subst_ty_stmt(s, map)).collect(),
            span,
        },
        Stmt::Assign {
            name,
            ty,
            value,
            span,
            lang,
        } => Stmt::Assign {
            name,
            ty: ty.map(|t| subst_ty(&t, map)),
            value: subst_ty_expr(value, map),
            span,
            lang,
        },
        Stmt::IndexAssign {
            target,
            index,
            value,
            span,
            lang,
        } => Stmt::IndexAssign {
            target: subst_ty_expr(target, map),
            index: subst_ty_expr(index, map),
            value: subst_ty_expr(value, map),
            span,
            lang,
        },
        Stmt::FieldAssign {
            target,
            field,
            value,
            span,
            lang,
        } => Stmt::FieldAssign {
            target: subst_ty_expr(target, map),
            field,
            value: subst_ty_expr(value, map),
            span,
            lang,
        },
        Stmt::Print { value, span } => Stmt::Print {
            value: subst_ty_expr(value, map),
            span,
        },
        Stmt::Return { value, span, lang } => Stmt::Return {
            value: value.map(|e| subst_ty_expr(e, map)),
            span,
            lang,
        },
        Stmt::If {
            cond,
            then_body,
            else_body,
            span,
        } => Stmt::If {
            cond: subst_ty_expr(cond, map),
            then_body: then_body
                .into_iter()
                .map(|s| subst_ty_stmt(s, map))
                .collect(),
            else_body: else_body
                .into_iter()
                .map(|s| subst_ty_stmt(s, map))
                .collect(),
            span,
        },
        Stmt::While { cond, body, span } => Stmt::While {
            cond: subst_ty_expr(cond, map),
            body: body.into_iter().map(|s| subst_ty_stmt(s, map)).collect(),
            span,
        },
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            span,
        } => Stmt::ForRange {
            var,
            start: subst_ty_expr(start, map),
            end: subst_ty_expr(end, map),
            body: body.into_iter().map(|s| subst_ty_stmt(s, map)).collect(),
            span,
        },
        Stmt::Free { target, span, lang } => Stmt::Free {
            target: subst_ty_expr(target, map),
            span,
            lang,
        },
        Stmt::ExprStmt { expr, span } => Stmt::ExprStmt {
            expr: subst_ty_expr(expr, map),
            span,
        },
        other => other,
    }
}

pub(super) fn default_expr_for_ty(ty: &ZenType, span: Span) -> Expr {
    match ty {
        ZenType::Float => Expr::Float(0.0, span),
        ZenType::Bool => Expr::Bool(false, span),
        ZenType::Str => Expr::Str(String::new(), span),
        ZenType::List | ZenType::ListOf(_) => Expr::ListLit(Vec::new(), span),
        ZenType::Map { key, val } => Expr::MapLit {
            entries: Vec::new(),
            key_ty: Some((**key).clone()),
            val_ty: Some((**val).clone()),
            span,
        },
        _ => Expr::Int(0, span),
    }
}

pub(super) use super::subst_vars::subst_var_expr;

