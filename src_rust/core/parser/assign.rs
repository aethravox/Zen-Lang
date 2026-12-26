use super::super::ast::{BinOp, Expr, Stmt, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    pub(super) fn make_place_assign(
        &self,
        lhs: Expr,
        value: Expr,
        eq_span: Span,
        lang: Lang,
    ) -> Result<Stmt, Diagnostic> {
        match lhs {
            Expr::Var(name, span) => Ok(Stmt::Assign {
                name,
                ty: None,
                value,
                span,
                lang,
            }),
            Expr::Index {
                target,
                index,
                span,
            } => Ok(Stmt::IndexAssign {
                target: *target,
                index: *index,
                value,
                span,
                lang,
            }),
            Expr::FieldAccess {
                target,
                field,
                span,
                lang: flang,
            } => Ok(Stmt::FieldAssign {
                target: *target,
                field,
                value,
                span,
                lang: flang,
            }),
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Destino de asignación inválido",
                    Lang::English => "Invalid assignment target",
                };
                Err(Diagnostic::new(eq_span, lang, msg))
            }
        }
    }

    pub(super) fn parse_expr_or_place_assign(&mut self, lang: Lang) -> Result<Stmt, Diagnostic> {
        let lhs = self.parse_expr()?;
        if matches!(
            self.peek().kind,
            TokenKind::PlusPlus | TokenKind::MinusMinus
        ) {
            let op_tok = self.advance();
            let op = if op_tok.kind == TokenKind::PlusPlus {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let value = Expr::Binary {
                op,
                left: Box::new(lhs.clone()),
                right: Box::new(Expr::Int(1, op_tok.span)),
                span: op_tok.span,
            };
            return self.make_place_assign(lhs, value, op_tok.span, lang);
        }
        let compound_op = match self.peek().kind {
            TokenKind::Eq => Some(None),
            TokenKind::PlusEq => Some(Some(BinOp::Add)),
            TokenKind::MinusEq => Some(Some(BinOp::Sub)),
            TokenKind::StarEq => Some(Some(BinOp::Mul)),
            TokenKind::SlashEq => Some(Some(BinOp::Div)),
            TokenKind::PercentEq => Some(Some(BinOp::Mod)),
            TokenKind::AmpEq => Some(Some(BinOp::BitAnd)),
            TokenKind::PipeEq => Some(Some(BinOp::BitOr)),
            TokenKind::CaretEq => Some(Some(BinOp::BitXor)),
            TokenKind::ShlEq => Some(Some(BinOp::Shl)),
            TokenKind::ShrEq => Some(Some(BinOp::Shr)),
            _ => None,
        };
        if let Some(maybe_binop) = compound_op {
            let eq_tok = self.advance();
            let rhs = self.parse_expr()?;
            let value = match maybe_binop {
                None => rhs,
                Some(op) => Expr::Binary {
                    op,
                    left: Box::new(lhs.clone()),
                    right: Box::new(rhs),
                    span: eq_tok.span,
                },
            };
            self.make_place_assign(lhs, value, eq_tok.span, lang)
        } else {
            let span = lhs.span();
            Ok(Stmt::ExprStmt { expr: lhs, span })
        }
    }

    pub(super) fn parse_assign_after_optional_let(
        &mut self,
        lang: Lang,
    ) -> Result<Stmt, Diagnostic> {
        let span = self.peek().span;
        let mut stmts = self.parse_assign_stmts(lang)?;
        if stmts.len() == 1 {
            Ok(stmts.pop().unwrap())
        } else if stmts.is_empty() {
            Ok(Stmt::If {
                cond: Expr::Bool(false, span),
                then_body: Vec::new(),
                else_body: Vec::new(),
                span,
            })
        } else {
            Ok(Stmt::If {
                cond: Expr::Bool(true, span),
                then_body: stmts,
                else_body: Vec::new(),
                span,
            })
        }
    }

    pub(super) fn parse_assign_stmts(&mut self, lang: Lang) -> Result<Vec<Stmt>, Diagnostic> {
        let name_tok = self.peek().clone();
        let name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba nombre de variable",
                    Lang::English => "Expected variable name",
                };
                return Err(Diagnostic::new(name_tok.span, lang, msg));
            }
        };
        let mut ty = None;
        let mut decl_enum = None;
        if self.peek().kind == TokenKind::Colon {
            self.advance();
            let (pty, penum) = self.parse_type_with_enum()?;
            ty = Some(pty);
            decl_enum = penum;
        }
        self.expect(
            TokenKind::Eq,
            "Se esperaba '=' en asignación",
            "Expected '=' in assignment",
        )?;
        let mut value = self.parse_expr()?;
        if let Some(ZenType::Struct(ref ts)) = ty {
            if ts.starts_with("__zen_tuple_") {
                if let Expr::ListLit(items, lspan) = value {
                    if self
                        .struct_param_order
                        .get(ts)
                        .map(|o| o.len() == items.len())
                        .unwrap_or(false)
                    {
                        value = Expr::Call {
                            callee: ts.clone(),
                            args: items,
                            span: lspan,
                            lang,
                        };
                    } else {
                        value = Expr::ListLit(items, lspan);
                    }
                }
            }
        }
        if self.peek().kind == TokenKind::Question {
            let qtok = self.advance();
            if let Some(ZenType::Struct(ename)) = self.infer_expr_ty(&value) {
                if let Some(vmap) = self.data_enums.get(&ename) {
                    let ok_entry = vmap
                        .get("Ok")
                        .or_else(|| vmap.get("Alguno"))
                        .or_else(|| vmap.get("Some"))
                        .or_else(|| vmap.values().find(|(tag, _)| *tag == 0))
                        .cloned();
                    if let Some((ok_tag, ok_fields)) = ok_entry {
                        let id = self.match_counter;
                        self.match_counter += 1;
                        let tmp = format!("__zen_try_{}", id);
                        let payload_expr = if let Some((slot_name, slot_ty)) = ok_fields.first() {
                            self.local_types.insert(name.clone(), slot_ty.clone());
                            if let ZenType::Struct(ref ps) = slot_ty {
                                if self.data_enums.contains_key(ps) {
                                    self.local_enums.insert(name.clone(), ps.clone());
                                }
                            }
                            Expr::FieldAccess {
                                target: Box::new(Expr::Var(tmp.clone(), qtok.span)),
                                field: slot_name.clone(),
                                span: qtok.span,
                                lang,
                            }
                        } else {
                            Expr::Int(0, qtok.span)
                        };
                        return Ok(vec![
                            Stmt::Assign {
                                name: tmp.clone(),
                                ty: Some(ZenType::Struct(ename)),
                                value,
                                span: name_tok.span,
                                lang,
                            },
                            Stmt::If {
                                cond: Expr::Binary {
                                    op: BinOp::Neq,
                                    left: Box::new(Expr::FieldAccess {
                                        target: Box::new(Expr::Var(tmp.clone(), qtok.span)),
                                        field: "_tag".to_string(),
                                        span: qtok.span,
                                        lang,
                                    }),
                                    right: Box::new(Expr::Int(ok_tag, qtok.span)),
                                    span: qtok.span,
                                },
                                then_body: vec![Stmt::Return {
                                    value: Some(Expr::Var(tmp, qtok.span)),
                                    span: qtok.span,
                                    lang,
                                }],
                                else_body: Vec::new(),
                                span: qtok.span,
                            },
                            Stmt::Assign {
                                name,
                                ty,
                                value: payload_expr,
                                span: name_tok.span,
                                lang,
                            },
                        ]);
                    }
                }
            }
            let msg = match lang {
                Lang::Spanish => "El operador '?' requiere una enumeración con datos (p. ej. Ok/Err o Alguno/Ninguno)",
                Lang::English => "The '?' operator requires a tagged enum value (e.g. Ok/Err or Some/None)",
            };
            return Err(Diagnostic::new(qtok.span, lang, msg));
        }
        if let Some(inferred) = ty.clone().or_else(|| self.infer_expr_ty(&value)) {
            self.local_types.insert(name.clone(), inferred);
        }
        if let Some(ename) = decl_enum.or_else(|| self.infer_expr_enum(&value)) {
            self.local_enums.insert(name.clone(), ename);
        } else if ty.is_some() {
            self.local_enums.remove(&name);
        }
        Ok(vec![Stmt::Assign {
            name,
            ty,
            value,
            span: name_tok.span,
            lang,
        }])
    }
}
