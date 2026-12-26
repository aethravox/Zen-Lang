use std::collections::{HashMap, HashSet};

use super::super::ast::{Expr, Param, Stmt, ZenType};
use super::super::checker::builtin_fn_sigs;
use super::super::diagnostics::Diagnostic;
use super::super::diagnostics::Lang;
use super::super::tokens::TokenKind;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_closure_expr(&mut self) -> Result<Expr, Diagnostic> {
        let ltok = self.advance();
        let lang = ltok.lang_at_token;
        let mut params = Vec::new();
        if ltok.kind == TokenKind::Pipe {
            while self.peek().kind != TokenKind::Pipe && self.peek().kind != TokenKind::Eof {
                let ptok = self.peek().clone();
                let pname = ident_like_name(&ptok.kind, lang).ok_or_else(|| {
                    Diagnostic::new(
                        ptok.span,
                        lang,
                        match lang {
                            Lang::Spanish => "Se esperaba nombre de parámetro en cierre",
                            Lang::English => "Expected parameter name in closure",
                        },
                    )
                })?;
                self.advance();
                let pty = if self.peek().kind == TokenKind::Colon {
                    self.advance();
                    Some(self.parse_type_name()?)
                } else {
                    None
                };
                params.push(Param {
                    name: pname,
                    ty: pty,
                    span: ptok.span,
                });
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(
                TokenKind::Pipe,
                "Se esperaba '|' al cerrar parámetros del cierre",
                "Expected '|' after closure parameters",
            )?;
        }

        let return_type = if self.peek().kind == TokenKind::Arrow {
            self.advance();
            Some(self.parse_type_name()?)
        } else {
            None
        };

        let outer_types = self.local_types.clone();
        let outer_enums = self.local_enums.clone();
        for p in &params {
            if let Some(ref pty) = p.ty {
                self.local_types.insert(p.name.clone(), pty.clone());
                if let ZenType::Struct(ref ps) = pty {
                    if self.data_enums.contains_key(ps) {
                        self.local_enums.insert(p.name.clone(), ps.clone());
                    }
                }
            } else {
                self.local_types.insert(p.name.clone(), ZenType::Unknown);
                self.local_enums.remove(&p.name);
            }
        }

        let mut inferred_ret: Option<ZenType> = None;
        let body = if self.peek().kind == TokenKind::LBrace {
            self.advance();
            let stmts = self.parse_block_body(true)?;
            if return_type.is_none() {
                inferred_ret = self.infer_block_ret_ty(&stmts);
            }
            stmts
        } else if self.peek().kind == TokenKind::Colon {
            self.advance();
            let stmts = self.parse_block_body(false)?;
            if return_type.is_none() {
                inferred_ret = self.infer_block_ret_ty(&stmts);
            }
            stmts
        } else {
            let expr = self.parse_expr()?;
            if return_type.is_none() {
                inferred_ret = self.infer_expr_ty(&expr);
            }
            vec![Stmt::Return {
                value: Some(expr),
                span: ltok.span,
                lang,
            }]
        };

        self.local_types = outer_types;
        self.local_enums = outer_enums;

        let mut bound: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
        let mut capture_names = Vec::new();
        let mut seen_caps = HashSet::new();
        let builtins = builtin_fn_sigs();
        self.collect_captures_stmts(&body, &mut bound, &builtins, &mut seen_caps, &mut capture_names);

        let captures = capture_names
            .into_iter()
            .map(|cname| {
                let cty = self.local_types.get(&cname).cloned();
                (cname, cty)
            })
            .collect();

        let id = self.match_counter;
        self.match_counter += 1;

        Ok(Expr::Closure {
            id,
            params,
            return_type: return_type.or(inferred_ret),
            captures,
            body,
            span: ltok.span,
            lang,
        })
    }

    fn infer_block_ret_ty(&self, stmts: &[Stmt]) -> Option<ZenType> {
        let mut found_empty_ret = false;
        for stmt in stmts {
            match stmt {
                Stmt::Return { value: Some(e), .. } => {
                    return Some(self.infer_expr_ty(e).unwrap_or(ZenType::Int));
                }
                Stmt::Return { value: None, .. } => {
                    found_empty_ret = true;
                }
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    if let Some(t) = self.infer_block_ret_ty(then_body) {
                        if t != ZenType::Void {
                            return Some(t);
                        }
                        found_empty_ret = true;
                    }
                    if let Some(t) = self.infer_block_ret_ty(else_body) {
                        if t != ZenType::Void {
                            return Some(t);
                        }
                        found_empty_ret = true;
                    }
                }
                Stmt::While { body, .. }
                | Stmt::ForRange { body, .. }
                | Stmt::ManualBlock { body, .. } => {
                    if let Some(t) = self.infer_block_ret_ty(body) {
                        if t != ZenType::Void {
                            return Some(t);
                        }
                        found_empty_ret = true;
                    }
                }
                _ => {}
            }
        }
        if found_empty_ret || !stmts.is_empty() {
            Some(ZenType::Void)
        } else {
            None
        }
    }

    fn is_global_symbol(&self, name: &str, builtins: &HashMap<String, super::super::checker::FnSig>) -> bool {
        self.fn_params.contains_key(name)
            || self.fn_ret_types.contains_key(name)
            || self.generic_fns.contains_key(name)
            || self.struct_fields.contains_key(name)
            || self.generic_structs.contains_key(name)
            || self.enums.contains_key(name)
            || self.data_enums.contains_key(name)
            || self.generic_enums.contains_key(name)
            || builtins.contains_key(name)
    }

    fn collect_captures_stmts(
        &self,
        stmts: &[Stmt],
        bound: &mut HashSet<String>,
        builtins: &HashMap<String, super::super::checker::FnSig>,
        seen: &mut HashSet<String>,
        out: &mut Vec<String>,
    ) {
        for stmt in stmts {
            match stmt {
                Stmt::ManualBlock { body, .. } => {
                    self.collect_captures_stmts(body, bound, builtins, seen, out);
                }
                Stmt::Assign { name, value, .. } => {
                    self.collect_captures_expr(value, bound, builtins, seen, out);
                    bound.insert(name.clone());
                }
                Stmt::IndexAssign {
                    target,
                    index,
                    value,
                    ..
                } => {
                    self.collect_captures_expr(target, bound, builtins, seen, out);
                    self.collect_captures_expr(index, bound, builtins, seen, out);
                    self.collect_captures_expr(value, bound, builtins, seen, out);
                }
                Stmt::FieldAssign { target, value, .. } => {
                    self.collect_captures_expr(target, bound, builtins, seen, out);
                    self.collect_captures_expr(value, bound, builtins, seen, out);
                }
                Stmt::Print { value, .. } => {
                    self.collect_captures_expr(value, bound, builtins, seen, out);
                }
                Stmt::Return { value: Some(v), .. } => {
                    self.collect_captures_expr(v, bound, builtins, seen, out);
                }
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.collect_captures_expr(cond, bound, builtins, seen, out);
                    let mut tb = bound.clone();
                    self.collect_captures_stmts(then_body, &mut tb, builtins, seen, out);
                    let mut eb = bound.clone();
                    self.collect_captures_stmts(else_body, &mut eb, builtins, seen, out);
                }
                Stmt::While { cond, body, .. } => {
                    self.collect_captures_expr(cond, bound, builtins, seen, out);
                    let mut wb = bound.clone();
                    self.collect_captures_stmts(body, &mut wb, builtins, seen, out);
                }
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    self.collect_captures_expr(start, bound, builtins, seen, out);
                    self.collect_captures_expr(end, bound, builtins, seen, out);
                    let mut fb = bound.clone();
                    fb.insert(var.clone());
                    self.collect_captures_stmts(body, &mut fb, builtins, seen, out);
                }
                Stmt::Free { target, .. } => {
                    self.collect_captures_expr(target, bound, builtins, seen, out);
                }
                Stmt::ExprStmt { expr, .. } => {
                    self.collect_captures_expr(expr, bound, builtins, seen, out);
                }
                _ => {}
            }
        }
    }

    fn collect_captures_expr(
        &self,
        expr: &Expr,
        bound: &HashSet<String>,
        builtins: &HashMap<String, super::super::checker::FnSig>,
        seen: &mut HashSet<String>,
        out: &mut Vec<String>,
    ) {
        match expr {
            Expr::Var(name, _) => {
                if !bound.contains(name)
                    && (self.local_types.contains_key(name) || !self.is_global_symbol(name, builtins))
                    && seen.insert(name.clone())
                {
                    out.push(name.clone());
                }
            }
            Expr::ListLit(items, _) => {
                for it in items {
                    self.collect_captures_expr(it, bound, builtins, seen, out);
                }
            }
            Expr::MapLit { entries, .. } => {
                for (k, v) in entries {
                    self.collect_captures_expr(k, bound, builtins, seen, out);
                    self.collect_captures_expr(v, bound, builtins, seen, out);
                }
            }
            Expr::Index { target, index, .. } => {
                self.collect_captures_expr(target, bound, builtins, seen, out);
                self.collect_captures_expr(index, bound, builtins, seen, out);
            }
            Expr::FieldAccess { target, .. } => {
                self.collect_captures_expr(target, bound, builtins, seen, out);
            }
            Expr::Alloc { size, .. } => {
                self.collect_captures_expr(size, bound, builtins, seen, out);
            }
            Expr::Unary { expr, .. } => {
                self.collect_captures_expr(expr, bound, builtins, seen, out);
            }
            Expr::Binary { left, right, .. } => {
                self.collect_captures_expr(left, bound, builtins, seen, out);
                self.collect_captures_expr(right, bound, builtins, seen, out);
            }
            Expr::Call { callee, args, .. } => {
                if !bound.contains(callee)
                    && (self.local_types.contains_key(callee)
                        || !self.is_global_symbol(callee, builtins))
                    && seen.insert(callee.clone())
                {
                    out.push(callee.clone());
                }
                for a in args {
                    self.collect_captures_expr(a, bound, builtins, seen, out);
                }
            }
            Expr::CallExpr { callee, args, .. } => {
                self.collect_captures_expr(callee, bound, builtins, seen, out);
                for a in args {
                    self.collect_captures_expr(a, bound, builtins, seen, out);
                }
            }
            Expr::Closure {
                params,
                captures,
                body,
                ..
            } => {
                for (cname, _) in captures {
                    if !bound.contains(cname)
                        && (self.local_types.contains_key(cname)
                            || !self.is_global_symbol(cname, builtins))
                        && seen.insert(cname.clone())
                    {
                        out.push(cname.clone());
                    }
                }
                let mut inner_bound: HashSet<String> =
                    bound.iter().cloned().chain(params.iter().map(|p| p.name.clone())).collect();
                self.collect_captures_stmts(body, &mut inner_bound, builtins, seen, out);
            }
            Expr::Ternary {
                cond,
                then_expr,
                else_expr,
                ..
            } => {
                self.collect_captures_expr(cond, bound, builtins, seen, out);
                self.collect_captures_expr(then_expr, bound, builtins, seen, out);
                self.collect_captures_expr(else_expr, bound, builtins, seen, out);
            }
            Expr::Borrow { expr, .. } => {
                self.collect_captures_expr(expr, bound, builtins, seen, out);
            }
            _ => {}
        }
    }
}
