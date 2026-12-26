use std::collections::HashSet;

use super::super::ast::{BinOp, Expr, Stmt, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::subst::subst_var_expr;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_match_stmts(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let match_tok = self.advance();
        let lang = match_tok.lang_at_token;
        let scrutinee_raw = self.parse_expr()?;
        let mut matched_enum = self.infer_expr_enum(&scrutinee_raw);
        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después de la expresión en 'elegir'",
            "Expected ':' or '{' after expression in 'match'",
        )?;
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado de casos en 'elegir'",
                "Expected indented arm block in 'match'",
            )?;
        }

        let mut prefix_stmts = Vec::new();
        let scrutinee = match scrutinee_raw {
            Expr::Var(_, _)
            | Expr::Int(_, _)
            | Expr::Float(_, _)
            | Expr::Bool(_, _)
            | Expr::Str(_, _) => scrutinee_raw,
            other => {
                let tmp_name = format!("__zen_match_{}", self.match_counter);
                self.match_counter += 1;
                let span = other.span();
                prefix_stmts.push(Stmt::Assign {
                    name: tmp_name.clone(),
                    ty: None,
                    value: other,
                    span,
                    lang,
                });
                Expr::Var(tmp_name, span)
            }
        };

        let mut conditional_arms: Vec<(Expr, Vec<Stmt>, Span)> = Vec::new();
        let mut default_arm: Option<Vec<Stmt>> = None;
        let mut covered_variants: HashSet<String> = HashSet::new();

        while self.peek().kind != TokenKind::Eof
            && if is_brace {
                self.peek().kind != TokenKind::RBrace
            } else {
                self.peek().kind != TokenKind::Dedent
            }
        {
            if is_brace {
                self.skip_brace_seps();
                if self.peek().kind == TokenKind::RBrace || self.peek().kind == TokenKind::Eof {
                    break;
                }
            } else {
                self.skip_newlines();
                if self.peek().kind == TokenKind::Dedent || self.peek().kind == TokenKind::Eof {
                    break;
                }
            }
            if self.peek().kind == TokenKind::End {
                self.advance();
                if is_brace {
                    self.skip_brace_seps();
                } else {
                    self.skip_newlines();
                }
                continue;
            }

            let arm_tok = self.peek().clone();
            let mut is_wildcard = false;
            let mut patterns: Vec<Expr> = Vec::new();
            let mut data_patterns: Vec<(i64, Vec<(String, String, ZenType)>)> = Vec::new();
            let mut arm_variants: Vec<String> = Vec::new();

            loop {
                match self.peek().kind.clone() {
                    TokenKind::Ident(ref w)
                        if w == "_" || w == "defecto" || w == "default" =>
                    {
                        self.advance();
                        is_wildcard = true;
                    }
                    TokenKind::Ident(ref ename)
                        if (self.data_enums.contains_key(ename)
                            && self.peek_next().kind == TokenKind::ColonColon)
                            || (self.generic_enums.contains_key(ename)
                                && self.peek_next().kind == TokenKind::Lt) =>
                    {
                        let ename = if self.generic_enums.contains_key(ename)
                            && self.peek_next().kind == TokenKind::Lt
                        {
                            let raw_e = ename.clone();
                            let etok = self.advance();
                            let targs = self.parse_type_args()?;
                            self.instantiate_enum(&raw_e, &targs, etok.span, lang)?
                        } else {
                            let e = ename.clone();
                            self.advance();
                            e
                        };
                        if matched_enum.is_none() {
                            matched_enum = Some(ename.clone());
                        }
                        self.expect(
                            TokenKind::ColonColon,
                            "Se esperaba '::' en patrón de enumeración",
                            "Expected '::' in enum pattern",
                        )?;
                        let vtok = self.peek().clone();
                        let vname = ident_like_name(&vtok.kind, vtok.lang_at_token).ok_or_else(
                            || {
                                Diagnostic::new(
                                    vtok.span,
                                    lang,
                                    match lang {
                                        Lang::Spanish => "Se esperaba variante tras '::'",
                                        Lang::English => "Expected variant after '::'",
                                    },
                                )
                            },
                        )?;
                        self.advance();
                        let (tag_id, meta_fields) = self
                            .data_enums
                            .get(&ename)
                            .and_then(|m| m.get(&vname))
                            .cloned()
                            .ok_or_else(|| {
                                Diagnostic::new(
                                    vtok.span,
                                    lang,
                                    format!("Variante '{}::{}' no encontrada", ename, vname),
                                )
                            })?;
                        arm_variants.push(vname);
                        let mut bindings = Vec::new();
                        if self.peek().kind == TokenKind::LParen {
                            self.advance();
                            let mut idx = 0usize;
                            while self.peek().kind != TokenKind::RParen
                                && self.peek().kind != TokenKind::Eof
                            {
                                let btok = self.peek().clone();
                                if let TokenKind::Ident(bname) = btok.kind {
                                    self.advance();
                                    if bname != "_" {
                                        if let Some((slot_name, slot_ty)) = meta_fields.get(idx) {
                                            bindings.push((
                                                bname,
                                                slot_name.clone(),
                                                slot_ty.clone(),
                                            ));
                                        }
                                    }
                                    idx += 1;
                                } else {
                                    break;
                                }
                                if self.peek().kind == TokenKind::Comma {
                                    self.advance();
                                } else {
                                    break;
                                }
                            }
                            self.expect(
                                TokenKind::RParen,
                                "Se esperaba ')' en patrón de enumeración",
                                "Expected ')' in enum pattern",
                            )?;
                        }
                        data_patterns.push((tag_id, bindings));
                    }
                    _ => {
                        if let TokenKind::Ident(ref p_ename) = self.peek().kind {
                            if self.enums.contains_key(p_ename)
                                && matches!(
                                    self.peek_next().kind,
                                    TokenKind::ColonColon | TokenKind::Dot
                                )
                            {
                                if let Some(vtok) = self.tokens.get(self.pos + 2) {
                                    if let Some(vname) =
                                        ident_like_name(&vtok.kind, vtok.lang_at_token)
                                    {
                                        if self
                                            .enums
                                            .get(p_ename)
                                            .and_then(|m| m.get(&vname))
                                            .is_some()
                                        {
                                            if matched_enum.is_none() {
                                                matched_enum = Some(p_ename.clone());
                                            }
                                            arm_variants.push(vname);
                                        }
                                    }
                                }
                            }
                        }
                        let neg = if self.peek().kind == TokenKind::Minus {
                            let mtok = self.advance();
                            Some(mtok.span)
                        } else {
                            None
                        };
                        let mut pat = self.parse_postfix()?;
                        if let Some(mspan) = neg {
                            pat = Expr::Unary {
                                op: UnaryOp::Neg,
                                expr: Box::new(pat),
                                span: mspan,
                            };
                        }
                        patterns.push(pat);
                    }
                }
                if self.peek().kind == TokenKind::Pipe {
                    self.advance();
                } else {
                    break;
                }
            }

            let saved_local_types = self.local_types.clone();
            let saved_local_enums = self.local_enums.clone();
            let active_bindings: Vec<(String, String, ZenType)> = if data_patterns.len() == 1 {
                data_patterns[0].1.clone()
            } else {
                Vec::new()
            };
            for (bname, _, bty) in &active_bindings {
                self.local_types.insert(bname.clone(), bty.clone());
                if let ZenType::Struct(ref bs) = bty {
                    if self.data_enums.contains_key(bs) {
                        self.local_enums.insert(bname.clone(), bs.clone());
                    }
                }
            }

            let arm_guard = if self.peek().kind == TokenKind::If {
                self.advance();
                let mut g = self.parse_expr()?;
                for (bname, slot_name, _) in &active_bindings {
                    let repl = Expr::FieldAccess {
                        target: Box::new(scrutinee.clone()),
                        field: slot_name.clone(),
                        span: arm_tok.span,
                        lang,
                    };
                    g = subst_var_expr(g, bname, &repl);
                }
                Some(g)
            } else {
                None
            };

            if arm_guard.is_none() {
                for vname in arm_variants {
                    covered_variants.insert(vname);
                }
            }

            if matches!(self.peek().kind, TokenKind::Colon | TokenKind::FatArrow) {
                self.advance();
            } else {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba ':' o '=>' después del patrón en 'elegir'",
                    Lang::English => "Expected ':' or '=>' after pattern in 'match'",
                };
                self.local_types = saved_local_types;
                self.local_enums = saved_local_enums;
                return Err(Diagnostic::new(self.peek().span, lang, msg));
            }

            let mut body = if self.peek().kind == TokenKind::LBrace {
                self.advance();
                self.parse_block_body(true)?
            } else if self.peek().kind == TokenKind::Newline {
                self.parse_block()?
            } else if self.peek().kind == TokenKind::Match {
                self.parse_match_stmts()?
            } else if self.peek().kind == TokenKind::For {
                self.parse_for_stmts()?
            } else if matches!(
                self.peek().kind,
                TokenKind::Ident(ref kw) if kw == "hacer" || kw == "do"
            ) && matches!(self.peek_next().kind, TokenKind::Colon | TokenKind::LBrace)
            {
                self.parse_do_while_stmts()?
            } else {
                vec![self.parse_stmt()?]
            };
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            }
            self.local_types = saved_local_types;
            self.local_enums = saved_local_enums;

            if !active_bindings.is_empty() {
                let mut bind_stmts = Vec::with_capacity(active_bindings.len() + body.len());
                for (bname, slot_name, bty) in active_bindings {
                    bind_stmts.push(Stmt::Assign {
                        name: bname,
                        ty: Some(bty),
                        value: Expr::FieldAccess {
                            target: Box::new(scrutinee.clone()),
                            field: slot_name,
                            span: arm_tok.span,
                            lang,
                        },
                        span: arm_tok.span,
                        lang,
                    });
                }
                bind_stmts.extend(body);
                body = bind_stmts;
            }

            if is_wildcard && arm_guard.is_none() {
                default_arm = Some(body);
            } else if is_wildcard {
                conditional_arms.push((arm_guard.unwrap(), body, arm_tok.span));
            } else if !patterns.is_empty() || !data_patterns.is_empty() {
                let mut cond_opt: Option<Expr> = None;
                for pat in patterns {
                    let cmp = Expr::Binary {
                        op: BinOp::Eq,
                        left: Box::new(scrutinee.clone()),
                        right: Box::new(pat),
                        span: arm_tok.span,
                    };
                    cond_opt = Some(match cond_opt {
                        None => cmp,
                        Some(prev) => Expr::Binary {
                            op: BinOp::Or,
                            left: Box::new(prev),
                            right: Box::new(cmp),
                            span: arm_tok.span,
                        },
                    });
                }
                for (tag_id, _) in data_patterns {
                    let cmp = Expr::Binary {
                        op: BinOp::Eq,
                        left: Box::new(Expr::FieldAccess {
                            target: Box::new(scrutinee.clone()),
                            field: "_tag".to_string(),
                            span: arm_tok.span,
                            lang,
                        }),
                        right: Box::new(Expr::Int(tag_id, arm_tok.span)),
                        span: arm_tok.span,
                    };
                    cond_opt = Some(match cond_opt {
                        None => cmp,
                        Some(prev) => Expr::Binary {
                            op: BinOp::Or,
                            left: Box::new(prev),
                            right: Box::new(cmp),
                            span: arm_tok.span,
                        },
                    });
                }
                if let Some(mut cond) = cond_opt {
                    if let Some(guard) = arm_guard {
                        cond = Expr::Binary {
                            op: BinOp::And,
                            left: Box::new(cond),
                            right: Box::new(guard),
                            span: arm_tok.span,
                        };
                    }
                    conditional_arms.push((cond, body, arm_tok.span));
                }
            }

            if is_brace {
                self.skip_brace_seps();
            } else {
                self.skip_stmt_seps();
            }
        }
        if is_brace {
            self.expect(
                TokenKind::RBrace,
                "Se esperaba '}' al cerrar 'elegir'",
                "Expected '}' to close 'match'",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        if default_arm.is_none() {
            if let Some(ref ename) = matched_enum {
                let missing = self.missing_enum_variants(ename, &covered_variants);
                if !missing.is_empty() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "El bloque 'elegir' sobre '{}' no es exhaustivo; faltan variantes: {}",
                            ename,
                            missing.join(", ")
                        ),
                        Lang::English => format!(
                            "'match' on '{}' is not exhaustive; missing variants: {}",
                            ename,
                            missing.join(", ")
                        ),
                    };
                    return Err(Diagnostic::new(match_tok.span, lang, msg));
                }
            }
        }

        let mut else_body = default_arm.unwrap_or_default();
        for (cond, then_body, span) in conditional_arms.into_iter().rev() {
            else_body = vec![Stmt::If {
                cond,
                then_body,
                else_body,
                span,
            }];
        }

        prefix_stmts.extend(else_body);
        Ok(prefix_stmts)
    }
}
