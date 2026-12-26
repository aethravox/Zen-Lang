use super::super::ast::{Expr, Stmt, ZenType};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn is_tuple_destructure_at(&self, offset: usize) -> bool {
        let mut idx = self.pos + offset;
        if !matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::LParen)
        ) {
            return false;
        }
        idx += 1;
        let mut count = 0usize;
        let mut saw_comma = false;
        loop {
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::Ident(_)) => {
                    count += 1;
                    idx += 1;
                }
                _ => return false,
            }
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::Comma) => {
                    saw_comma = true;
                    idx += 1;
                    if matches!(
                        self.tokens.get(idx).map(|t| &t.kind),
                        Some(TokenKind::RParen)
                    ) {
                        idx += 1;
                        break;
                    }
                }
                Some(TokenKind::RParen) => {
                    idx += 1;
                    break;
                }
                _ => return false,
            }
        }
        (count >= 2 || saw_comma)
            && matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Eq))
    }

    pub(super) fn parse_destructure_stmts(&mut self, lang: Lang) -> Result<Vec<Stmt>, Diagnostic> {
        let lparen = self.expect(
            TokenKind::LParen,
            "Se esperaba '(' en desestructuración",
            "Expected '(' in destructuring assignment",
        )?;
        let span = lparen.span;
        let mut names = Vec::new();
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let name_tok = self.peek().clone();
            match name_tok.kind {
                TokenKind::Ident(ref n) => {
                    self.advance();
                    names.push((n.clone(), name_tok.span));
                }
                _ => {
                    let msg = match lang {
                        Lang::Spanish => "Se esperaba identificador en desestructuración",
                        Lang::English => "Expected identifier in destructuring assignment",
                    };
                    return Err(Diagnostic::new(name_tok.span, lang, msg));
                }
            }
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(
            TokenKind::RParen,
            "Se esperaba ')' en desestructuración",
            "Expected ')' in destructuring assignment",
        )?;
        self.expect(
            TokenKind::Eq,
            "Se esperaba '=' en desestructuración",
            "Expected '=' in destructuring assignment",
        )?;

        let id = self.match_counter;
        self.match_counter += 1;
        let mut stmts = Vec::new();

        if self.peek().kind == TokenKind::LParen {
            self.advance();
            let mut values = Vec::new();
            while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                values.push(self.parse_expr()?);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(
                TokenKind::RParen,
                "Se esperaba ')' en tupla derecha",
                "Expected ')' in right-hand tuple",
            )?;
            if values.len() != names.len() {
                let msg = match lang {
                    Lang::Spanish => "La cantidad de valores no coincide en la desestructuración",
                    Lang::English => "Number of values does not match destructuring pattern",
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            let mut temps = Vec::with_capacity(values.len());
            for (idx, val) in values.into_iter().enumerate() {
                let tmp = format!("__zen_dt_{}_{}", id, idx);
                let inferred = self.infer_expr_ty(&val);
                temps.push((tmp.clone(), inferred.clone()));
                stmts.push(Stmt::Assign {
                    name: tmp,
                    ty: None,
                    value: val,
                    span,
                    lang,
                });
            }
            for ((name, name_span), (tmp, inferred)) in names.into_iter().zip(temps.into_iter()) {
                if name == "_" {
                    continue;
                }
                if let Some(ty) = inferred {
                    self.local_types.insert(name.clone(), ty);
                }
                stmts.push(Stmt::Assign {
                    name,
                    ty: None,
                    value: Expr::Var(tmp, name_span),
                    span: name_span,
                    lang,
                });
            }
        } else {
            let rhs = self.parse_expr()?;
            let rhs_ty = self.infer_expr_ty(&rhs);
            let tuple_sname = match rhs_ty {
                Some(ZenType::Struct(ref s)) if s.starts_with("__zen_tuple_") => Some(s.clone()),
                _ => None,
            };
            if let Some(ref ts) = tuple_sname {
                if let Some(order) = self.struct_param_order.get(ts) {
                    if order.len() != names.len() {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "La tupla tiene {} elementos, pero se intentan desestructurar {}",
                                order.len(),
                                names.len()
                            ),
                            Lang::English => format!(
                                "Tuple has {} elements, but destructuring pattern binds {}",
                                order.len(),
                                names.len()
                            ),
                        };
                        return Err(Diagnostic::new(span, lang, msg));
                    }
                }
            }
            let tmp = format!("__zen_dt_{}", id);
            if let Some(ref ty) = rhs_ty {
                self.local_types.insert(tmp.clone(), ty.clone());
            }
            stmts.push(Stmt::Assign {
                name: tmp.clone(),
                ty: rhs_ty,
                value: rhs,
                span,
                lang,
            });
            for (idx, (name, name_span)) in names.into_iter().enumerate() {
                if name == "_" {
                    continue;
                }
                if let Some(ref ts) = tuple_sname {
                    let field_name = format!("_{}", idx);
                    let field_ty = self
                        .struct_fields
                        .get(ts)
                        .and_then(|f| f.get(&field_name))
                        .cloned();
                    if let Some(ref fty) = field_ty {
                        self.local_types.insert(name.clone(), fty.clone());
                    }
                    stmts.push(Stmt::Assign {
                        name,
                        ty: field_ty,
                        value: Expr::FieldAccess {
                            target: Box::new(Expr::Var(tmp.clone(), name_span)),
                            field: field_name,
                            span: name_span,
                            lang,
                        },
                        span: name_span,
                        lang,
                    });
                } else {
                    stmts.push(Stmt::Assign {
                        name,
                        ty: None,
                        value: Expr::Index {
                            target: Box::new(Expr::Var(tmp.clone(), name_span)),
                            index: Box::new(Expr::Int(idx as i64, name_span)),
                            span: name_span,
                        },
                        span: name_span,
                        lang,
                    });
                }
            }
        }

        Ok(stmts)
    }
}
