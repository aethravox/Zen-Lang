use super::super::ast::{BinOp, Expr, ZenType};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::calls_args::map_collection_method;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek().kind {
                TokenKind::LBracket => {
                    let btok = self.advance();
                    let index = self.parse_expr()?;
                    self.expect(
                        TokenKind::RBracket,
                        "Se esperaba ']' tras índice",
                        "Expected ']' after index",
                    )?;
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        span: btok.span,
                    };
                }
                TokenKind::LParen => {
                    let ltok = self.peek().clone();
                    let raw_args = self.parse_call_args()?;
                    let args: Vec<Expr> = raw_args.into_iter().map(|(_, e)| e).collect();
                    expr = Expr::CallExpr {
                        callee: Box::new(expr),
                        args,
                        span: ltok.span,
                        lang: ltok.lang_at_token,
                    };
                }
                TokenKind::ColonColon => {
                    let ctok = self.advance();
                    let mtok = self.peek().clone();
                    let member = match ident_like_name(&mtok.kind, mtok.lang_at_token) {
                        Some(m) => {
                            self.advance();
                            m
                        }
                        None => {
                            let msg = match ctok.lang_at_token {
                                Lang::Spanish => "Se esperaba nombre de variante o método tras '::'",
                                Lang::English => "Expected variant or method name after '::'",
                            };
                            return Err(Diagnostic::new(mtok.span, ctok.lang_at_token, msg));
                        }
                    };
                    let is_assoc_turbofish = self.peek().kind == TokenKind::ColonColon
                        && self
                            .tokens
                            .get(self.pos + 1)
                            .map(|t| t.kind == TokenKind::Lt)
                            .unwrap_or(false);
                    let assoc_generic_key = if let Expr::Var(ref tname, _) = expr {
                        let resolved_raw = if tname == "Self" || tname == "Propia" {
                            self.current_impl.clone().unwrap_or_else(|| tname.clone())
                        } else {
                            tname.clone()
                        };
                        let resolved = match self.type_aliases.get(&resolved_raw) {
                            Some(ZenType::Struct(s)) => s.clone(),
                            _ => resolved_raw,
                        };
                        let candidate = format!("{}__{}", resolved, member);
                        if self.generic_fns.contains_key(&candidate) {
                            Some(candidate)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(gkey) = assoc_generic_key {
                        if is_assoc_turbofish || self.peek().kind == TokenKind::Lt {
                            if is_assoc_turbofish {
                                self.advance();
                            }
                            let targs = self.parse_type_args()?;
                            let raw_args = self.parse_call_args()?;
                            let mangled =
                                self.instantiate_fn(&gkey, &targs, mtok.span, ctok.lang_at_token)?;
                            let args = self.resolve_call_args(
                                &mangled,
                                raw_args,
                                mtok.span,
                                ctok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee: mangled,
                                args,
                                span: mtok.span,
                                lang: ctok.lang_at_token,
                            };
                            continue;
                        }
                        if self.peek().kind == TokenKind::LParen {
                            let raw_args = self.parse_call_args()?;
                            let targs = self.infer_generic_fn_args(
                                &gkey,
                                &raw_args,
                                mtok.span,
                                ctok.lang_at_token,
                            )?;
                            let mangled =
                                self.instantiate_fn(&gkey, &targs, mtok.span, ctok.lang_at_token)?;
                            let args = self.resolve_call_args(
                                &mangled,
                                raw_args,
                                mtok.span,
                                ctok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee: mangled,
                                args,
                                span: mtok.span,
                                lang: ctok.lang_at_token,
                            };
                            continue;
                        }
                    }
                    if self.peek().kind == TokenKind::LParen {
                        let raw_args = self.parse_call_args()?;
                        if let Expr::Var(ref tname, _) = expr {
                            let resolved_raw = if tname == "Self" || tname == "Propia" {
                                self.current_impl.clone().unwrap_or_else(|| tname.clone())
                            } else {
                                tname.clone()
                            };
                            let resolved = match self.type_aliases.get(&resolved_raw) {
                                Some(ZenType::Struct(s)) => s.clone(),
                                _ => resolved_raw,
                            };
                            let callee = format!("{}__{}", resolved, member);
                            let args = self.resolve_call_args(
                                &callee,
                                raw_args,
                                mtok.span,
                                ctok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee,
                                args,
                                span: mtok.span,
                                lang: ctok.lang_at_token,
                            };
                            continue;
                        }
                    }
                    if let Expr::Var(ref ename, _) = expr {
                        if let Some(val) = self
                            .enums
                            .get(ename)
                            .and_then(|variants| variants.get(&member))
                            .copied()
                        {
                            expr = Expr::Int(val, mtok.span);
                            continue;
                        }
                        if let Some((_, fields)) = self
                            .data_enums
                            .get(ename)
                            .and_then(|variants| variants.get(&member))
                        {
                            if fields.is_empty() {
                                expr = Expr::Call {
                                    callee: format!("{}__{}", ename, member),
                                    args: Vec::new(),
                                    span: mtok.span,
                                    lang: ctok.lang_at_token,
                                };
                                continue;
                            }
                        }
                    }
                    let msg = match ctok.lang_at_token {
                        Lang::Spanish => {
                            format!("Variante o función '{}' no encontrada tras '::'", member)
                        }
                        Lang::English => format!(
                            "Variant or associated function '{}' not found after '::'",
                            member
                        ),
                    };
                    return Err(Diagnostic::new(mtok.span, ctok.lang_at_token, msg));
                }
                TokenKind::Dot => {
                    let dtok = self.advance();
                    let ftok = self.peek().clone();
                    if let TokenKind::IntLit(idx) = ftok.kind {
                        self.advance();
                        let is_tuple_target = matches!(
                            self.infer_expr_ty(&expr),
                            Some(ZenType::Struct(ref s)) if s.starts_with("__zen_tuple_")
                        );
                        if is_tuple_target {
                            expr = Expr::FieldAccess {
                                target: Box::new(expr),
                                field: format!("_{}", idx),
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                        } else {
                            expr = Expr::Index {
                                target: Box::new(expr),
                                index: Box::new(Expr::Int(idx, ftok.span)),
                                span: ftok.span,
                            };
                        }
                        continue;
                    }
                    let field = match ident_like_name(&ftok.kind, ftok.lang_at_token) {
                        Some(f) => {
                            self.advance();
                            f
                        }
                        None => {
                            let msg = match dtok.lang_at_token {
                                Lang::Spanish => "Se esperaba nombre de campo o método tras '.'",
                                Lang::English => "Expected field or method name after '.'",
                            };
                            return Err(Diagnostic::new(ftok.span, dtok.lang_at_token, msg));
                        }
                    };
                    let is_dot_turbofish = self.peek().kind == TokenKind::ColonColon
                        && self
                            .tokens
                            .get(self.pos + 1)
                            .map(|t| t.kind == TokenKind::Lt)
                            .unwrap_or(false);
                    let mut generic_owner: Option<String> = None;
                    if let Some(ZenType::Struct(sname)) = self.infer_expr_ty(&expr) {
                        if self
                            .generic_methods
                            .get(&sname)
                            .map(|m| m.contains(&field))
                            .unwrap_or(false)
                        {
                            generic_owner = Some(sname);
                        }
                    }
                    if generic_owner.is_none() {
                        let mut gmatches = Vec::new();
                        for (sname, gset) in &self.generic_methods {
                            if gset.contains(&field) {
                                gmatches.push(sname.clone());
                            }
                        }
                        if gmatches.len() == 1 {
                            generic_owner = gmatches.pop();
                        }
                    }
                    if let Some(sname) = generic_owner {
                        if is_dot_turbofish || self.peek().kind == TokenKind::Lt {
                            if is_dot_turbofish {
                                self.advance();
                            }
                            let gkey = format!("{}__{}", sname, field);
                            let targs = self.parse_type_args()?;
                            let mut args = self.parse_call_args()?;
                            args.insert(0, (None, expr));
                            let mangled =
                                self.instantiate_fn(&gkey, &targs, ftok.span, dtok.lang_at_token)?;
                            let args = self.resolve_call_args(
                                &mangled,
                                args,
                                ftok.span,
                                dtok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee: mangled,
                                args,
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                            continue;
                        }
                        if self.peek().kind == TokenKind::LParen {
                            let gkey = format!("{}__{}", sname, field);
                            let mut args = self.parse_call_args()?;
                            args.insert(0, (None, expr));
                            let targs = self.infer_generic_fn_args(
                                &gkey,
                                &args,
                                ftok.span,
                                dtok.lang_at_token,
                            )?;
                            let mangled =
                                self.instantiate_fn(&gkey, &targs, ftok.span, dtok.lang_at_token)?;
                            let args = self.resolve_call_args(
                                &mangled,
                                args,
                                ftok.span,
                                dtok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee: mangled,
                                args,
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                            continue;
                        }
                    }
                    if self.peek().kind == TokenKind::LParen {
                        let mut args = self.parse_call_args()?;
                        let mut owner: Option<String> = None;
                        if let Some(ZenType::Struct(sname)) = self.infer_expr_ty(&expr) {
                            if self
                                .methods
                                .get(&sname)
                                .map(|m| m.contains_key(&field))
                                .unwrap_or(false)
                            {
                                owner = Some(sname);
                            }
                        }
                        if owner.is_none() {
                            let mut matches = Vec::new();
                            for (sname, mmap) in &self.methods {
                                if mmap.contains_key(&field) {
                                    matches.push(sname.clone());
                                }
                            }
                            if matches.len() == 1 {
                                owner = matches.pop();
                            }
                        }
                        if owner.is_none() {
                            if let Some(ZenType::Struct(tp)) = self.infer_expr_ty(&expr) {
                                if self.active_type_params.contains(&tp)
                                    && self
                                        .traits
                                        .values()
                                        .any(|ms| ms.iter().any(|m| m.0 == field))
                                {
                                    owner = Some(tp);
                                }
                            }
                        }
                        if let Some(sname) = owner {
                            let callee = format!("{}__{}", sname, field);
                            args.insert(0, (None, expr));
                            let args = self.resolve_call_args(
                                &callee,
                                args,
                                ftok.span,
                                dtok.lang_at_token,
                            )?;
                            expr = Expr::Call {
                                callee,
                                args,
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                            continue;
                        }
                        let is_callable_field = matches!(
                            self.infer_expr_ty(&expr),
                            Some(ZenType::Struct(ref sname))
                                if self
                                    .struct_fields
                                    .get(sname)
                                    .and_then(|fm| fm.get(&field))
                                    .is_some()
                        );
                        if is_callable_field {
                            let pos_args: Vec<Expr> = args.into_iter().map(|(_, e)| e).collect();
                            let field_access = Expr::FieldAccess {
                                target: Box::new(expr),
                                field,
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                            expr = Expr::CallExpr {
                                callee: Box::new(field_access),
                                args: pos_args,
                                span: ftok.span,
                                lang: dtok.lang_at_token,
                            };
                            continue;
                        }
                        if !matches!(self.infer_expr_ty(&expr), Some(ZenType::Struct(_))) {
                            if let Some(mapped) = map_collection_method(&field) {
                                let mut pos_args = Vec::with_capacity(args.len() + 1);
                                pos_args.push(expr);
                                for (_, e) in args {
                                    pos_args.push(e);
                                }
                                expr = Expr::Call {
                                    callee: mapped.to_string(),
                                    args: pos_args,
                                    span: ftok.span,
                                    lang: dtok.lang_at_token,
                                };
                                continue;
                            }
                        }
                        let msg = match dtok.lang_at_token {
                            Lang::Spanish => {
                                format!("Método '{}' no encontrado para esta expresión", field)
                            }
                            Lang::English => {
                                format!("Method '{}' not found for this expression", field)
                            }
                        };
                        return Err(Diagnostic::new(ftok.span, dtok.lang_at_token, msg));
                    }
                    if let Expr::Var(ref ename, _) = expr {
                        if let Some(val) = self
                            .enums
                            .get(ename)
                            .and_then(|variants| variants.get(&field))
                            .copied()
                        {
                            expr = Expr::Int(val, ftok.span);
                            continue;
                        }
                    }
                    expr = Expr::FieldAccess {
                        target: Box::new(expr),
                        field,
                        span: ftok.span,
                        lang: dtok.lang_at_token,
                    };
                }
                TokenKind::Ident(ref kw) if kw == "como" || kw == "as" => {
                    let as_tok = self.advance();
                    let target_ty = self.parse_type_name()?;
                    let src_ty = self.infer_expr_ty(&expr);
                    expr = match target_ty {
                        ZenType::Str if src_ty != Some(ZenType::Str) => Expr::Call {
                            callee: "entero_a_cadena".to_string(),
                            args: vec![expr],
                            span: as_tok.span,
                            lang: as_tok.lang_at_token,
                        },
                        ZenType::Int if src_ty == Some(ZenType::Str) => Expr::Call {
                            callee: "convertir_entero".to_string(),
                            args: vec![expr],
                            span: as_tok.span,
                            lang: as_tok.lang_at_token,
                        },
                        ZenType::Bool if src_ty != Some(ZenType::Bool) => Expr::Binary {
                            op: BinOp::Neq,
                            left: Box::new(expr),
                            right: Box::new(Expr::Int(0, as_tok.span)),
                            span: as_tok.span,
                        },
                        _ => expr,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }
}
