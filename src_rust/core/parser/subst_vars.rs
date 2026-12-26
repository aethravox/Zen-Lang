use super::super::ast::{Expr, Stmt};

pub(super) fn subst_var_expr(expr: Expr, name: &str, replacement: &Expr) -> Expr {
    match expr {
        Expr::Var(ref v, _) if v == name => replacement.clone(),
        Expr::ListLit(items, span) => Expr::ListLit(
            items
                .into_iter()
                .map(|e| subst_var_expr(e, name, replacement))
                .collect(),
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
                .map(|(k, v)| {
                    (
                        subst_var_expr(k, name, replacement),
                        subst_var_expr(v, name, replacement),
                    )
                })
                .collect(),
            key_ty,
            val_ty,
            span,
        },
        Expr::Index {
            target,
            index,
            span,
        } => Expr::Index {
            target: Box::new(subst_var_expr(*target, name, replacement)),
            index: Box::new(subst_var_expr(*index, name, replacement)),
            span,
        },
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => Expr::FieldAccess {
            target: Box::new(subst_var_expr(*target, name, replacement)),
            field,
            span,
            lang,
        },
        Expr::Alloc { size, span, lang } => Expr::Alloc {
            size: Box::new(subst_var_expr(*size, name, replacement)),
            span,
            lang,
        },
        Expr::Unary { op, expr, span } => Expr::Unary {
            op,
            expr: Box::new(subst_var_expr(*expr, name, replacement)),
            span,
        },
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => Expr::Binary {
            op,
            left: Box::new(subst_var_expr(*left, name, replacement)),
            right: Box::new(subst_var_expr(*right, name, replacement)),
            span,
        },
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => Expr::Call {
            callee,
            args: args
                .into_iter()
                .map(|e| subst_var_expr(e, name, replacement))
                .collect(),
            span,
            lang,
        },
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => Expr::CallExpr {
            callee: Box::new(subst_var_expr(*callee, name, replacement)),
            args: args
                .into_iter()
                .map(|e| subst_var_expr(e, name, replacement))
                .collect(),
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
        } => {
            let shadowed = params.iter().any(|p| p.name == name);
            let new_body = if shadowed {
                body
            } else {
                body.into_iter()
                    .map(|s| subst_var_stmt(s, name, replacement))
                    .collect()
            };
            Expr::Closure {
                id,
                params,
                return_type,
                captures,
                body: new_body,
                span,
                lang,
            }
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            span,
        } => Expr::Ternary {
            cond: Box::new(subst_var_expr(*cond, name, replacement)),
            then_expr: Box::new(subst_var_expr(*then_expr, name, replacement)),
            else_expr: Box::new(subst_var_expr(*else_expr, name, replacement)),
            span,
        },
        Expr::Borrow {
            mutable,
            expr,
            span,
            lang,
        } => Expr::Borrow {
            mutable,
            expr: Box::new(subst_var_expr(*expr, name, replacement)),
            span,
            lang,
        },
        other => other,
    }
}

fn subst_var_stmt(stmt: Stmt, name: &str, replacement: &Expr) -> Stmt {
    match stmt {
        Stmt::ManualBlock { body, span } => Stmt::ManualBlock {
            body: body
                .into_iter()
                .map(|s| subst_var_stmt(s, name, replacement))
                .collect(),
            span,
        },
        Stmt::Assign {
            name: var,
            ty,
            value,
            span,
            lang,
        } => Stmt::Assign {
            name: var,
            ty,
            value: subst_var_expr(value, name, replacement),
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
            target: subst_var_expr(target, name, replacement),
            index: subst_var_expr(index, name, replacement),
            value: subst_var_expr(value, name, replacement),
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
            target: subst_var_expr(target, name, replacement),
            field,
            value: subst_var_expr(value, name, replacement),
            span,
            lang,
        },
        Stmt::Print { value, span } => Stmt::Print {
            value: subst_var_expr(value, name, replacement),
            span,
        },
        Stmt::Return { value, span, lang } => Stmt::Return {
            value: value.map(|e| subst_var_expr(e, name, replacement)),
            span,
            lang,
        },
        Stmt::If {
            cond,
            then_body,
            else_body,
            span,
        } => Stmt::If {
            cond: subst_var_expr(cond, name, replacement),
            then_body: then_body
                .into_iter()
                .map(|s| subst_var_stmt(s, name, replacement))
                .collect(),
            else_body: else_body
                .into_iter()
                .map(|s| subst_var_stmt(s, name, replacement))
                .collect(),
            span,
        },
        Stmt::While { cond, body, span } => Stmt::While {
            cond: subst_var_expr(cond, name, replacement),
            body: body
                .into_iter()
                .map(|s| subst_var_stmt(s, name, replacement))
                .collect(),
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
            start: subst_var_expr(start, name, replacement),
            end: subst_var_expr(end, name, replacement),
            body: body
                .into_iter()
                .map(|s| subst_var_stmt(s, name, replacement))
                .collect(),
            span,
        },
        Stmt::Free { target, span, lang } => Stmt::Free {
            target: subst_var_expr(target, name, replacement),
            span,
            lang,
        },
        Stmt::ExprStmt { expr, span } => Stmt::ExprStmt {
            expr: subst_var_expr(expr, name, replacement),
            span,
        },
        other => other,
    }
}
