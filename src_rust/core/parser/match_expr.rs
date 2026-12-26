use std::collections::HashSet;

use super::super::ast::{BinOp, Expr, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::subst::subst_var_expr;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_match_expr(&mut self) -> Result<Expr, Diagnostic> {
        let match_tok = self.advance();
        let lang = match_tok.lang_at_token;
        let scrutinee = self.parse_expr()?;
        let mut matched_enum = self.infer_expr_enum(&scrutinee);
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
                "Se esperaba bloque indentado de casos en expresión 'elegir'",
                "Expected indented arm block in 'match' expression",
            )?;
        }

        let mut conditional_arms: Vec<(Expr, Expr, Span, bool)> = Vec::new();
        let mut default_expr: Option<Expr> = None;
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
                self.skip_stmt_seps();
                if self.peek().kind == TokenKind::Dedent || self.peek().kind == TokenKind::Eof {
                    break;
                }
            }
            if self.peek().kind == TokenKind::End {
                self.advance();
                if is_brace {
                    self.skip_brace_seps();
                } else {
                    self.skip_stmt_seps();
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

            let active_bindings: Vec<(String, String, ZenType)> = if data_patterns.len() == 1 {
                data_patterns[0].1.clone()
            } else {
                Vec::new()
            };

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
                return Err(Diagnostic::new(self.peek().span, lang, msg));
            }

            let mut value = self.parse_expr()?;
            for (bname, slot_name, _) in &active_bindings {
                let repl = Expr::FieldAccess {
                    target: Box::new(scrutinee.clone()),
                    field: slot_name.clone(),
                    span: arm_tok.span,
                    lang,
                };
                value = subst_var_expr(value, bname, &repl);
            }
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            }

            let has_guard = arm_guard.is_some();
            if is_wildcard && !has_guard {
                default_expr = Some(value);
            } else if is_wildcard {
                conditional_arms.push((arm_guard.unwrap(), value, arm_tok.span, true));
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
                    conditional_arms.push((cond, value, arm_tok.span, has_guard));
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
                "Se esperaba '}' al cerrar expresión 'elegir'",
                "Expected '}' to close 'match' expression",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        let mut enum_exhaustive = false;
        if default_expr.is_none() {
            if let Some(ref ename) = matched_enum {
                let missing = self.missing_enum_variants(ename, &covered_variants);
                if !missing.is_empty() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "La expresión 'elegir' sobre '{}' no es exhaustiva; faltan variantes: {}",
                            ename,
                            missing.join(", ")
                        ),
                        Lang::English => format!(
                            "'match' expression on '{}' is not exhaustive; missing variants: {}",
                            ename,
                            missing.join(", ")
                        ),
                    };
                    return Err(Diagnostic::new(match_tok.span, lang, msg));
                }
                enum_exhaustive = true;
            }
        }

        let mut acc = if let Some(def) = default_expr {
            def
        } else if enum_exhaustive && !conditional_arms.is_empty() {
            if !conditional_arms.last().unwrap().3 {
                conditional_arms.pop().unwrap().1
            } else if let Some(pos) = conditional_arms.iter().rposition(|a| !a.3) {
                conditional_arms[pos].1.clone()
            } else {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba un brazo por defecto '_' en la expresión 'elegir'",
                    Lang::English => "Expected a default '_' arm in 'match' expression",
                };
                return Err(Diagnostic::new(match_tok.span, lang, msg));
            }
        } else {
            let msg = match lang {
                Lang::Spanish => "Se esperaba un brazo por defecto '_' en la expresión 'elegir'",
                Lang::English => "Expected a default '_' arm in 'match' expression",
            };
            return Err(Diagnostic::new(match_tok.span, lang, msg));
        };
        for (cond, then_expr, span, _) in conditional_arms.into_iter().rev() {
            acc = Expr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(acc),
                span,
            };
        }
        Ok(acc)
    }
}
