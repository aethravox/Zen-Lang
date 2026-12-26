use super::super::ast::{BinOp, Expr, Stmt};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn parse_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        self.parse_block_body(false)
    }

    pub(super) fn parse_block_body(&mut self, is_brace: bool) -> Result<Vec<Stmt>, Diagnostic> {
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado",
                "Expected indented block",
            )?;
        }
        let mut stmts = Vec::new();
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
            if self.peek().kind == TokenKind::Match {
                stmts.extend(self.parse_match_stmts()?);
            } else if self.peek().kind == TokenKind::For {
                stmts.extend(self.parse_for_stmts()?);
            } else if matches!(self.peek().kind, TokenKind::Let | TokenKind::Const)
                && self.is_tuple_destructure_at(1)
            {
                let kw_tok = self.advance();
                stmts.extend(self.parse_destructure_stmts(kw_tok.lang_at_token)?);
            } else if matches!(self.peek().kind, TokenKind::Let | TokenKind::Const) {
                let kw_tok = self.advance();
                stmts.extend(self.parse_assign_stmts(kw_tok.lang_at_token)?);
            } else if self.peek().kind == TokenKind::LParen && self.is_tuple_destructure_at(0) {
                let lang = self.peek().lang_at_token;
                stmts.extend(self.parse_destructure_stmts(lang)?);
            } else if matches!(
                self.peek().kind,
                TokenKind::Ident(ref kw) if kw == "hacer" || kw == "do"
            ) && matches!(self.peek_next().kind, TokenKind::Colon | TokenKind::LBrace)
            {
                stmts.extend(self.parse_do_while_stmts()?);
            } else if matches!(
                self.peek().kind,
                TokenKind::Ident(ref kw)
                    if kw != "bucle" && kw != "loop"
            ) && matches!(self.peek_next().kind, TokenKind::Eq | TokenKind::Colon)
            {
                let lang = self.peek().lang_at_token;
                stmts.extend(self.parse_assign_stmts(lang)?);
            } else {
                stmts.push(self.parse_stmt()?);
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
                "Se esperaba '}' de cierre",
                "Expected closing '}'",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }
        Ok(stmts)
    }

    pub(super) fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::DirLang => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let lang = Lang::from_directive(s).ok_or_else(|| {
                        Diagnostic::new(arg.span, tok.lang_at_token, "Idioma inválido")
                    })?;
                    Ok(Stmt::LanguageSwitch {
                        lang,
                        span: tok.span,
                    })
                } else {
                    Err(Diagnostic::new(
                        arg.span,
                        tok.lang_at_token,
                        "Se esperaba \"español\" o \"english\"",
                    ))
                }
            }
            TokenKind::DirPlatform => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let platforms = s
                        .split(',')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    Ok(Stmt::PlatformDirective {
                        platforms,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba lista de plataformas entre comillas, ej: \"Linux, Windows, Android\"",
                        Lang::English => "Expected quoted platform list, e.g.: \"Linux, Windows, Android\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::DirRegister => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let trimmed = s.trim().to_string();
                    if trimmed.is_empty() {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => "El nombre registrado no puede estar vacío",
                            Lang::English => "Registered module name cannot be empty",
                        };
                        return Err(Diagnostic::new(arg.span, tok.lang_at_token, msg));
                    }
                    Ok(Stmt::RegisterDirective {
                        name: trimmed,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de módulo entre comillas tras 'Registrar', ej: \"db/postgres\"",
                        Lang::English => "Expected quoted module name after 'Register', e.g.: \"db/postgres\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::DirMemory => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let mode = MemoryMode::from_directive(s).ok_or_else(|| {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => "Modo de memoria inválido (usa \"auto\" o \"manual\")",
                            Lang::English => "Invalid memory mode (use \"auto\" or \"manual\")",
                        };
                        Diagnostic::new(arg.span, tok.lang_at_token, msg)
                    })?;
                    Ok(Stmt::MemorySwitch {
                        mode,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba \"auto\" o \"manual\"",
                        Lang::English => "Expected \"auto\" or \"manual\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::Manual => {
                self.advance();
                let is_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' después de 'manual'",
                    "Expected ':' or '{' after 'manual'",
                )?;
                let body = self.parse_block_body(is_brace)?;
                Ok(Stmt::ManualBlock {
                    body,
                    span: tok.span,
                })
            }
            TokenKind::Print => {
                self.advance();
                let value = self.parse_expr()?;
                Ok(Stmt::Print {
                    value,
                    span: tok.span,
                })
            }
            TokenKind::Return => {
                self.advance();
                let value = if matches!(
                    self.peek().kind,
                    TokenKind::Newline | TokenKind::Semicolon | TokenKind::Dedent | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                Ok(Stmt::Return {
                    value,
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Free => {
                self.advance();
                let has_paren = self.peek().kind == TokenKind::LParen;
                if has_paren {
                    self.advance();
                }
                let target = self.parse_expr()?;
                if has_paren {
                    self.expect(TokenKind::RParen, "Se esperaba ')'", "Expected ')'")?;
                }
                Ok(Stmt::Free {
                    target,
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Break => {
                self.advance();
                Ok(Stmt::Break {
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Continue => {
                self.advance();
                Ok(Stmt::Continue {
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let is_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' tras condición 'mientras'",
                    "Expected ':' or '{' after 'while' condition",
                )?;
                let body = self.parse_block_body(is_brace)?;
                Ok(Stmt::While {
                    cond,
                    body,
                    span: tok.span,
                })
            }
            TokenKind::For => {
                let mut stmts = self.parse_for_stmts()?;
                if stmts.len() == 1 {
                    Ok(stmts.pop().unwrap())
                } else {
                    Ok(Stmt::If {
                        cond: Expr::Bool(true, tok.span),
                        then_body: stmts,
                        else_body: Vec::new(),
                        span: tok.span,
                    })
                }
            }
            TokenKind::Let | TokenKind::Const => {
                self.advance();
                if self.is_tuple_destructure_at(0) {
                    let stmts = self.parse_destructure_stmts(tok.lang_at_token)?;
                    Ok(Stmt::If {
                        cond: Expr::Bool(true, tok.span),
                        then_body: stmts,
                        else_body: Vec::new(),
                        span: tok.span,
                    })
                } else {
                    self.parse_assign_after_optional_let(tok.lang_at_token)
                }
            }
            TokenKind::LParen if self.is_tuple_destructure_at(0) => {
                let stmts = self.parse_destructure_stmts(tok.lang_at_token)?;
                Ok(Stmt::If {
                    cond: Expr::Bool(true, tok.span),
                    then_body: stmts,
                    else_body: Vec::new(),
                    span: tok.span,
                })
            }
            TokenKind::PlusPlus | TokenKind::MinusMinus => {
                let op_tok = self.advance();
                let op = if op_tok.kind == TokenKind::PlusPlus {
                    BinOp::Add
                } else {
                    BinOp::Sub
                };
                let lhs = self.parse_postfix()?;
                let value = Expr::Binary {
                    op,
                    left: Box::new(lhs.clone()),
                    right: Box::new(Expr::Int(1, op_tok.span)),
                    span: op_tok.span,
                };
                self.make_place_assign(lhs, value, op_tok.span, op_tok.lang_at_token)
            }
            TokenKind::Ident(ref kw)
                if (kw == "hacer" || kw == "do")
                    && matches!(self.peek_next().kind, TokenKind::Colon | TokenKind::LBrace) =>
            {
                let stmts = self.parse_do_while_stmts()?;
                Ok(Stmt::If {
                    cond: Expr::Bool(true, tok.span),
                    then_body: stmts,
                    else_body: Vec::new(),
                    span: tok.span,
                })
            }
            TokenKind::Ident(ref kw)
                if (kw == "bucle" || kw == "loop")
                    && matches!(self.peek_next().kind, TokenKind::Colon | TokenKind::LBrace) =>
            {
                self.advance();
                let is_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' tras 'bucle'",
                    "Expected ':' or '{' after 'loop'",
                )?;
                let body = self.parse_block_body(is_brace)?;
                Ok(Stmt::While {
                    cond: Expr::Bool(true, tok.span),
                    body,
                    span: tok.span,
                })
            }
            TokenKind::Ident(_) => {
                let next_kind = self.peek_next().kind.clone();
                if next_kind == TokenKind::Eq || next_kind == TokenKind::Colon {
                    self.parse_assign_after_optional_let(tok.lang_at_token)
                } else {
                    self.parse_expr_or_place_assign(tok.lang_at_token)
                }
            }
            _ => self.parse_expr_or_place_assign(tok.lang_at_token),
        }
    }

    pub(super) fn parse_if_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.advance();
        let cond = self.parse_expr()?;
        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' tras condición 'si'",
            "Expected ':' or '{' after 'if' condition",
        )?;
        let then_body = self.parse_block_body(is_brace)?;
        self.skip_newlines();
        let else_body = if self.peek().kind == TokenKind::Else {
            self.advance();
            if self.peek().kind == TokenKind::If {
                vec![self.parse_if_stmt()?]
            } else {
                let else_brace = self.expect_block_header(
                    "Se esperaba ':' o '{' tras 'sino'",
                    "Expected ':' or '{' after 'else'",
                )?;
                self.parse_block_body(else_brace)?
            }
        } else {
            Vec::new()
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
            span: tok.span,
        })
    }
}
