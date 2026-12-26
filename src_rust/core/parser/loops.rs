use super::super::ast::{BinOp, Expr, Stmt, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn parse_for_stmts(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let tok = self.advance();
        let lang = tok.lang_at_token;
        if self.peek().kind == TokenKind::LParen {
            self.advance();
            let init_stmt = if self.peek().kind == TokenKind::Semicolon {
                None
            } else {
                Some(self.parse_stmt()?)
            };
            self.expect(
                TokenKind::Semicolon,
                "Se esperaba ';' tras inicialización de 'para'",
                "Expected ';' after 'for' initializer",
            )?;
            let cond = if self.peek().kind == TokenKind::Semicolon {
                Expr::Bool(true, tok.span)
            } else {
                self.parse_expr()?
            };
            self.expect(
                TokenKind::Semicolon,
                "Se esperaba ';' tras condición de 'para'",
                "Expected ';' after 'for' condition",
            )?;
            let step_stmt = if self.peek().kind == TokenKind::RParen {
                None
            } else {
                Some(self.parse_stmt()?)
            };
            self.expect(
                TokenKind::RParen,
                "Se esperaba ')' al cerrar 'para(...)'",
                "Expected ')' to close 'for(...)'",
            )?;
            let is_brace = self.expect_block_header(
                "Se esperaba ':' o '{' tras 'para(...)'",
                "Expected ':' or '{' after 'for(...)'",
            )?;
            let user_body = self.parse_block_body(is_brace)?;
            let id = self.match_counter;
            self.match_counter += 1;
            let first_name = format!("__zen_cfor_{}", id);
            let span = tok.span;

            let mut loop_body = Vec::with_capacity(user_body.len() + 2);
            if let Some(step) = step_stmt {
                loop_body.push(Stmt::If {
                    cond: Expr::Var(first_name.clone(), span),
                    then_body: vec![Stmt::Assign {
                        name: first_name.clone(),
                        ty: Some(ZenType::Bool),
                        value: Expr::Bool(false, span),
                        span,
                        lang,
                    }],
                    else_body: vec![step],
                    span,
                });
            }
            loop_body.push(Stmt::If {
                cond: Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(cond),
                    span,
                },
                then_body: vec![Stmt::Break { span, lang }],
                else_body: Vec::new(),
                span,
            });
            loop_body.extend(user_body);

            let mut out = Vec::new();
            if let Some(init) = init_stmt {
                out.push(init);
            }
            out.push(Stmt::Assign {
                name: first_name,
                ty: Some(ZenType::Bool),
                value: Expr::Bool(true, span),
                span,
                lang,
            });
            out.push(Stmt::While {
                cond: Expr::Bool(true, span),
                body: loop_body,
                span,
            });
            return Ok(out);
        }
        let v_tok = self.peek().clone();
        let var = match v_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba variable en bucle 'para'",
                    Lang::English => "Expected loop variable in 'for'",
                };
                return Err(Diagnostic::new(v_tok.span, lang, msg));
            }
        };
        self.expect(
            TokenKind::In,
            "Se esperaba 'en' tras la variable de 'para'",
            "Expected 'in' after 'for' variable",
        )?;
        let start_or_iter = self.parse_expr()?;
        match self.peek().kind {
            TokenKind::DotDot | TokenKind::DotDotEq => {
                let inclusive = self.advance().kind == TokenKind::DotDotEq;
                let end_raw = self.parse_expr()?;
                let end = if inclusive {
                    Expr::Binary {
                        op: BinOp::Add,
                        left: Box::new(end_raw),
                        right: Box::new(Expr::Int(1, tok.span)),
                        span: tok.span,
                    }
                } else {
                    end_raw
                };
                let is_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' tras rango 'para'",
                    "Expected ':' or '{' after 'for' range",
                )?;
                let body = self.parse_block_body(is_brace)?;
                Ok(vec![Stmt::ForRange {
                    var,
                    start: start_or_iter,
                    end,
                    body,
                    span: tok.span,
                }])
            }
            TokenKind::Colon | TokenKind::LBrace => {
                let is_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' tras colección 'para'",
                    "Expected ':' or '{' after 'for' iterable",
                )?;
                let user_body = self.parse_block_body(is_brace)?;
                let id = self.match_counter;
                self.match_counter += 1;
                let iter_name = format!("__zen_iter_{}", id);
                let idx_name = format!("__zen_idx_{}", id);
                let span = tok.span;

                let mut loop_body = Vec::with_capacity(user_body.len() + 2);
                loop_body.push(Stmt::Assign {
                    name: var,
                    ty: None,
                    value: Expr::Index {
                        target: Box::new(Expr::Var(iter_name.clone(), span)),
                        index: Box::new(Expr::Var(idx_name.clone(), span)),
                        span,
                    },
                    span,
                    lang,
                });
                loop_body.push(Stmt::Assign {
                    name: idx_name.clone(),
                    ty: None,
                    value: Expr::Binary {
                        op: BinOp::Add,
                        left: Box::new(Expr::Var(idx_name.clone(), span)),
                        right: Box::new(Expr::Int(1, span)),
                        span,
                    },
                    span,
                    lang,
                });
                loop_body.extend(user_body);

                let cond = Expr::Binary {
                    op: BinOp::Lt,
                    left: Box::new(Expr::Var(idx_name.clone(), span)),
                    right: Box::new(Expr::Call {
                        callee: "longitud".to_string(),
                        args: vec![Expr::Var(iter_name.clone(), span)],
                        span,
                        lang,
                    }),
                    span,
                };

                Ok(vec![
                    Stmt::Assign {
                        name: iter_name,
                        ty: None,
                        value: start_or_iter,
                        span,
                        lang,
                    },
                    Stmt::Assign {
                        name: idx_name,
                        ty: Some(ZenType::Int),
                        value: Expr::Int(0, span),
                        span,
                        lang,
                    },
                    Stmt::While {
                        cond,
                        body: loop_body,
                        span,
                    },
                ])
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba '..', '..=' o ':' en bucle 'para'",
                    Lang::English => "Expected '..', '..=' or ':' in 'for' loop",
                };
                Err(Diagnostic::new(self.peek().span, lang, msg))
            }
        }
    }

    pub(super) fn parse_do_while_stmts(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let do_tok = self.advance();
        let lang = do_tok.lang_at_token;
        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después de 'hacer'",
            "Expected ':' or '{' after 'do'",
        )?;
        let user_body = self.parse_block_body(is_brace)?;
        self.skip_newlines();
        self.expect(
            TokenKind::While,
            "Se esperaba 'mientras' después del bloque 'hacer'",
            "Expected 'while' after 'do' block",
        )?;
        let cond = self.parse_expr()?;

        let id = self.match_counter;
        self.match_counter += 1;
        let first_name = format!("__zen_do_{}", id);
        let span = do_tok.span;

        let mut loop_body = Vec::with_capacity(user_body.len() + 1);
        loop_body.push(Stmt::Assign {
            name: first_name.clone(),
            ty: Some(ZenType::Bool),
            value: Expr::Bool(false, span),
            span,
            lang,
        });
        loop_body.extend(user_body);

        let while_cond = Expr::Binary {
            op: BinOp::Or,
            left: Box::new(Expr::Var(first_name.clone(), span)),
            right: Box::new(cond),
            span,
        };

        Ok(vec![
            Stmt::Assign {
                name: first_name,
                ty: Some(ZenType::Bool),
                value: Expr::Bool(true, span),
                span,
                lang,
            },
            Stmt::While {
                cond: while_cond,
                body: loop_body,
                span,
            },
        ])
    }
}
