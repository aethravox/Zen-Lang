use std::collections::HashMap;

use super::super::ast::{Expr, ZenType};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::IntLit(v) => {
                self.advance();
                Ok(Expr::Int(v, tok.span))
            }
            TokenKind::FloatLit(v) => {
                self.advance();
                Ok(Expr::Float(v, tok.span))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true, tok.span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false, tok.span))
            }
            TokenKind::StrLit(s) => {
                self.advance();
                Ok(Expr::Str(s, tok.span))
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof
                {
                    items.push(self.parse_expr()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(
                    TokenKind::RBracket,
                    "Se esperaba ']' al cerrar la lista",
                    "Expected ']' after list items",
                )?;
                Ok(Expr::ListLit(items, tok.span))
            }
            TokenKind::LBrace => {
                self.advance();
                self.skip_brace_seps();
                let mut entries = Vec::new();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let key = self.parse_expr()?;
                    self.expect(
                        TokenKind::Colon,
                        "Se esperaba ':' entre clave y valor del mapa",
                        "Expected ':' between map key and value",
                    )?;
                    self.skip_brace_seps();
                    let val = self.parse_expr()?;
                    entries.push((key, val));
                    self.skip_brace_seps();
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                        self.skip_brace_seps();
                    } else {
                        break;
                    }
                }
                self.expect(
                    TokenKind::RBrace,
                    "Se esperaba '}' al cerrar el mapa",
                    "Expected '}' after map entries",
                )?;
                Ok(Expr::MapLit {
                    entries,
                    key_ty: None,
                    val_ty: None,
                    span: tok.span,
                })
            }
            TokenKind::Alloc => {
                self.advance();
                self.expect(
                    TokenKind::LParen,
                    "Se esperaba '(' tras 'reservar'",
                    "Expected '(' after 'alloc'",
                )?;
                let size = self.parse_expr()?;
                self.expect(TokenKind::RParen, "Se esperaba ')'", "Expected ')'")?;
                Ok(Expr::Alloc {
                    size: Box::new(size),
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::If => {
                let if_tok = self.advance();
                let cond = self.parse_expr()?;
                let then_tok = self.peek().clone();
                if matches!(then_tok.kind, TokenKind::Ident(ref w) if w == "entonces" || w == "then")
                {
                    self.advance();
                } else {
                    let msg = match if_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba 'entonces' en expresión condicional 'si'",
                        Lang::English => "Expected 'then' in conditional 'if' expression",
                    };
                    return Err(Diagnostic::new(then_tok.span, if_tok.lang_at_token, msg));
                }
                let then_expr = self.parse_expr()?;
                self.expect(
                    TokenKind::Else,
                    "Se esperaba 'sino' en expresión condicional 'si'",
                    "Expected 'else' in conditional 'if' expression",
                )?;
                let else_expr = self.parse_expr()?;
                Ok(Expr::Ternary {
                    cond: Box::new(cond),
                    then_expr: Box::new(then_expr),
                    else_expr: Box::new(else_expr),
                    span: if_tok.span,
                })
            }
            TokenKind::Pipe | TokenKind::Or => self.parse_closure_expr(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::Ident(name) => {
                self.advance();
                let is_turbofish = self.peek().kind == TokenKind::ColonColon
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .map(|t| t.kind == TokenKind::Lt)
                        .unwrap_or(false);
                if (name.eq_ignore_ascii_case("mapa") || name.eq_ignore_ascii_case("map"))
                    && !self.generic_fns.contains_key(&name)
                    && !self.generic_structs.contains_key(&name)
                    && (is_turbofish || self.peek().kind == TokenKind::Lt)
                {
                    if is_turbofish {
                        self.advance();
                    }
                    let targs = self.parse_type_args()?;
                    if targs.len() != 2 {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => {
                                format!("'{}' espera exactamente 2 tipos <Clave, Valor>", name)
                            }
                            Lang::English => {
                                format!("'{}' expects exactly 2 types <Key, Value>", name)
                            }
                        };
                        return Err(Diagnostic::new(tok.span, tok.lang_at_token, msg));
                    }
                    if self.peek().kind == TokenKind::LParen {
                        self.parse_call_args()?;
                    }
                    let mut it = targs.into_iter();
                    return Ok(Expr::MapLit {
                        entries: Vec::new(),
                        key_ty: Some(it.next().unwrap()),
                        val_ty: Some(it.next().unwrap()),
                        span: tok.span,
                    });
                }
                if (name.eq_ignore_ascii_case("lista") || name.eq_ignore_ascii_case("list"))
                    && !self.generic_fns.contains_key(&name)
                    && !self.generic_structs.contains_key(&name)
                    && (is_turbofish || self.peek().kind == TokenKind::Lt)
                {
                    if is_turbofish {
                        self.advance();
                    }
                    let targs = self.parse_type_args()?;
                    if targs.len() != 1 {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => {
                                format!("'{}' espera exactamente 1 tipo de elemento", name)
                            }
                            Lang::English => format!("'{}' expects exactly 1 element type", name),
                        };
                        return Err(Diagnostic::new(tok.span, tok.lang_at_token, msg));
                    }
                    if self.peek().kind == TokenKind::LParen {
                        self.parse_call_args()?;
                    }
                    return Ok(Expr::ListLit(Vec::new(), tok.span));
                }
                let is_known_generic = self.generic_fns.contains_key(&name)
                    || self.generic_structs.contains_key(&name)
                    || self.generic_enums.contains_key(&name);
                if is_turbofish || (is_known_generic && self.peek().kind == TokenKind::Lt) {
                    if is_turbofish {
                        self.advance();
                    }
                    let targs = self.parse_type_args()?;
                    if self.generic_fns.contains_key(&name) {
                        let mangled =
                            self.instantiate_fn(&name, &targs, tok.span, tok.lang_at_token)?;
                        let raw_args = self.parse_call_args()?;
                        let args = self.resolve_call_args(
                            &mangled,
                            raw_args,
                            tok.span,
                            tok.lang_at_token,
                        )?;
                        return Ok(Expr::Call {
                            callee: mangled,
                            args,
                            span: tok.span,
                            lang: tok.lang_at_token,
                        });
                    }
                    if self.generic_structs.contains_key(&name) {
                        let mangled =
                            self.instantiate_struct(&name, &targs, tok.span, tok.lang_at_token)?;
                        if self.peek().kind == TokenKind::LParen {
                            let raw_args = self.parse_call_args()?;
                            let args = self.resolve_call_args(
                                &mangled,
                                raw_args,
                                tok.span,
                                tok.lang_at_token,
                            )?;
                            return Ok(Expr::Call {
                                callee: mangled,
                                args,
                                span: tok.span,
                                lang: tok.lang_at_token,
                            });
                        }
                        return Ok(Expr::Var(mangled, tok.span));
                    }
                    if self.generic_enums.contains_key(&name) {
                        let mangled =
                            self.instantiate_enum(&name, &targs, tok.span, tok.lang_at_token)?;
                        return Ok(Expr::Var(mangled, tok.span));
                    }
                }
                if self.peek().kind == TokenKind::LParen {
                    if (name.eq_ignore_ascii_case("mapa") || name.eq_ignore_ascii_case("map"))
                        && !self.local_types.contains_key(&name)
                        && !self.fn_params.contains_key(&name)
                    {
                        let raw_args = self.parse_call_args()?;
                        if raw_args.is_empty() {
                            return Ok(Expr::MapLit {
                                entries: Vec::new(),
                                key_ty: None,
                                val_ty: None,
                                span: tok.span,
                            });
                        }
                        let pos_args: Vec<Expr> = raw_args.into_iter().map(|(_, e)| e).collect();
                        return Ok(Expr::Call {
                            callee: name,
                            args: pos_args,
                            span: tok.span,
                            lang: tok.lang_at_token,
                        });
                    }
                    if self.generic_fns.contains_key(&name) {
                        let raw_args = self.parse_call_args()?;
                        let tpl_tp = self.generic_fns.get(&name).unwrap().type_params.clone();
                        let tpl_params = self.generic_fns.get(&name).unwrap().params.clone();
                        let mut inferred: HashMap<String, ZenType> = HashMap::new();
                        for (i, (_, expr)) in raw_args.iter().enumerate() {
                            if let Some(Some(ZenType::Struct(ref tp_name))) =
                                tpl_params.get(i).map(|p| &p.ty)
                            {
                                if tpl_tp.contains(tp_name) {
                                    if let Some(aty) = self.infer_expr_ty(expr) {
                                        inferred.entry(tp_name.clone()).or_insert(aty);
                                    }
                                }
                            }
                        }
                        let mut targs = Vec::with_capacity(tpl_tp.len());
                        for tp in &tpl_tp {
                            let ty = inferred.get(tp).cloned().ok_or_else(|| {
                                let msg = match tok.lang_at_token {
                                    Lang::Spanish => format!(
                                        "No se pudo inferir el tipo genérico '{}' al llamar a '{}'",
                                        tp, name
                                    ),
                                    Lang::English => format!(
                                        "Could not infer generic type '{}' when calling '{}'",
                                        tp, name
                                    ),
                                };
                                Diagnostic::new(tok.span, tok.lang_at_token, msg)
                            })?;
                            targs.push(ty);
                        }
                        let mangled =
                            self.instantiate_fn(&name, &targs, tok.span, tok.lang_at_token)?;
                        let args = self.resolve_call_args(
                            &mangled,
                            raw_args,
                            tok.span,
                            tok.lang_at_token,
                        )?;
                        return Ok(Expr::Call {
                            callee: mangled,
                            args,
                            span: tok.span,
                            lang: tok.lang_at_token,
                        });
                    }
                    let raw_args = self.parse_call_args()?;
                    let args = if self.local_types.contains_key(&name) {
                        raw_args.into_iter().map(|(_, e)| e).collect()
                    } else {
                        self.resolve_call_args(&name, raw_args, tok.span, tok.lang_at_token)?
                    };
                    Ok(Expr::Call {
                        callee: name,
                        args,
                        span: tok.span,
                        lang: tok.lang_at_token,
                    })
                } else {
                    Ok(Expr::Var(name, tok.span))
                }
            }
            TokenKind::LParen => {
                let lp = self.advance();
                let inner = self.parse_expr()?;
                if self.peek().kind == TokenKind::Comma {
                    let mut items = vec![inner];
                    while self.peek().kind == TokenKind::Comma {
                        self.advance();
                        if self.peek().kind == TokenKind::RParen {
                            break;
                        }
                        items.push(self.parse_expr()?);
                    }
                    self.expect(
                        TokenKind::RParen,
                        "Se esperaba ')' al cerrar tupla",
                        "Expected ')' to close tuple",
                    )?;
                    if items.len() >= 2 {
                        let inferred: Option<Vec<ZenType>> = items
                            .iter()
                            .map(|item| {
                                let ty = self.infer_expr_ty(item)?;
                                if matches!(ty, ZenType::Unknown | ZenType::Void) {
                                    None
                                } else {
                                    Some(ty)
                                }
                            })
                            .collect();
                        if let Some(elem_tys) = inferred {
                            let tuple_name = self.ensure_tuple_struct(
                                &elem_tys,
                                lp.span,
                                lp.lang_at_token,
                            );
                            return Ok(Expr::Call {
                                callee: tuple_name,
                                args: items,
                                span: lp.span,
                                lang: lp.lang_at_token,
                            });
                        }
                    }
                    return Ok(Expr::ListLit(items, lp.span));
                }
                self.expect(
                    TokenKind::RParen,
                    "Se esperaba ')' de cierre",
                    "Expected closing ')'",
                )?;
                Ok(inner)
            }
            _ => {
                let msg = match tok.lang_at_token {
                    Lang::Spanish => "Expresión inválida o inesperada",
                    Lang::English => "Invalid or unexpected expression",
                };
                Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
            }
        }
    }
}
