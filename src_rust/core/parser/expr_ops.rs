use super::super::ast::{BinOp, Expr, UnaryOp};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<Expr, Diagnostic> {
        let cond = self.parse_or()?;
        if self.peek().kind == TokenKind::Question
            && !matches!(
                self.peek_next().kind,
                TokenKind::Newline
                    | TokenKind::Semicolon
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::Comma
                    | TokenKind::Dedent
                    | TokenKind::Eof
            )
        {
            let qtok = self.advance();
            let then_expr = self.parse_expr()?;
            self.expect(
                TokenKind::Colon,
                "Se esperaba ':' en operador ternario '?:'",
                "Expected ':' in ternary operator '?:'",
            )?;
            let else_expr = self.parse_ternary()?;
            let span = cond.span();
            return Ok(Expr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
                span: Span {
                    file_id: span.file_id,
                    line: span.line,
                    col: span.col,
                    len: qtok.span.len,
                },
            });
        }
        Ok(cond)
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and()?;
        while self.peek().kind == TokenKind::Or {
            let tok = self.advance();
            let right = self.parse_and()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                span: Span {
                    file_id: span.file_id,
                    line: span.line,
                    col: span.col,
                    len: tok.span.len,
                },
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_equality()?;
        while self.peek().kind == TokenKind::And {
            let tok = self.advance();
            let right = self.parse_equality()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span: Span {
                    file_id: span.file_id,
                    line: span.line,
                    col: span.col,
                    len: tok.span.len,
                },
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_comparison()?;
        while matches!(self.peek().kind, TokenKind::EqEq | TokenKind::NotEq) {
            let tok = self.advance();
            let op = if tok.kind == TokenKind::EqEq {
                BinOp::Eq
            } else {
                BinOp::Neq
            };
            let right = self.parse_comparison()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitor()?;
        while matches!(
            self.peek().kind,
            TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
        ) {
            let tok = self.advance();
            let op = match tok.kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => unreachable!(),
            };
            let right = self.parse_bitor()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_bitor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitxor()?;
        while self.peek().kind == TokenKind::Pipe {
            self.advance();
            let right = self.parse_bitxor()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::BitOr,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitand()?;
        while self.peek().kind == TokenKind::Caret {
            self.advance();
            let right = self.parse_bitand()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::BitXor,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_bitand(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_shift()?;
        while self.peek().kind == TokenKind::Amp {
            self.advance();
            let right = self.parse_shift()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::BitAnd,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_shift(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_term()?;
        while matches!(self.peek().kind, TokenKind::Shl | TokenKind::Shr) {
            let tok = self.advance();
            let op = if tok.kind == TokenKind::Shl {
                BinOp::Shl
            } else {
                BinOp::Shr
            };
            let right = self.parse_term()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_factor()?;
        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let tok = self.advance();
            let op = if tok.kind == TokenKind::Plus {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let right = self.parse_factor()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        while matches!(
            self.peek().kind,
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent
        ) {
            let tok = self.advance();
            let op = match tok.kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Mod,
                _ => unreachable!(),
            };
            let right = self.parse_unary()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        if tok.kind == TokenKind::Minus {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(expr),
                span: tok.span,
            });
        }
        if tok.kind == TokenKind::Not {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(expr),
                span: tok.span,
            });
        }
        if tok.kind == TokenKind::Tilde {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::BitNot,
                expr: Box::new(expr),
                span: tok.span,
            });
        }
        if tok.kind == TokenKind::Amp {
            self.advance();
            let mutable = matches!(
                self.peek().kind,
                TokenKind::Ident(ref kw) if kw == "mut" || kw == "mutable"
            );
            if mutable {
                self.advance();
            }
            let expr = self.parse_unary()?;
            return Ok(Expr::Borrow {
                mutable,
                expr: Box::new(expr),
                span: tok.span,
                lang: tok.lang_at_token,
            });
        }
        self.parse_postfix()
    }
}
