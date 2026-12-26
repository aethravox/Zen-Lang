use std::collections::HashMap;

use super::super::ast::{Param, StructDecl};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::generics::{GenericStructTemplate, TraitMethod};
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_trait(&mut self) -> Result<(), Diagnostic> {
        let tr_tok = self.advance();
        let lang = tr_tok.lang_at_token;
        let name_tok = self.peek().clone();
        let trait_name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba el nombre del rasgo/interfaz",
                    Lang::English => "Expected trait/interface name",
                };
                return Err(Diagnostic::new(name_tok.span, lang, msg));
            }
        };
        let (_ignored_tp, _ignored_bounds) = self.parse_type_params()?;
        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después del nombre del rasgo",
            "Expected ':' or '{' after trait name",
        )?;
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado de métodos en el rasgo",
                "Expected indented method block in trait",
            )?;
        }

        let mut methods: Vec<TraitMethod> = Vec::new();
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
            let _ = self.take_visibility_if_decl();
            if self.peek().kind != TokenKind::Fn {
                let bad = self.peek().clone();
                let msg = match lang {
                    Lang::Spanish => "Solo se permiten funciones dentro de 'rasgo'/'interfaz'",
                    Lang::English => "Only functions are allowed inside 'trait'/'interface'",
                };
                return Err(Diagnostic::new(bad.span, lang, msg));
            }
            let fn_tok = self.advance();
            let mtok = self.peek().clone();
            let mname = match mtok.kind {
                TokenKind::Ident(ref n) => {
                    self.advance();
                    n.clone()
                }
                _ => {
                    let msg = match lang {
                        Lang::Spanish => "Se esperaba nombre de método en rasgo",
                        Lang::English => "Expected method name in trait",
                    };
                    return Err(Diagnostic::new(mtok.span, lang, msg));
                }
            };
            self.expect(
                TokenKind::LParen,
                "Se esperaba '(' en método de rasgo",
                "Expected '(' in trait method",
            )?;
            let mut params = Vec::new();
            while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                let ptok = self.peek().clone();
                let pname = ident_like_name(&ptok.kind, ptok.lang_at_token).ok_or_else(|| {
                    Diagnostic::new(
                        ptok.span,
                        lang,
                        match lang {
                            Lang::Spanish => "Se esperaba nombre de parámetro",
                            Lang::English => "Expected parameter name",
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
                TokenKind::RParen,
                "Se esperaba ')' al cerrar parámetros de método de rasgo",
                "Expected ')' to close trait method parameters",
            )?;
            let ret_ty = if self.peek().kind == TokenKind::Arrow {
                self.advance();
                Some(self.parse_type_name()?)
            } else {
                None
            };
            let default_body = if self.peek().kind == TokenKind::LBrace {
                self.advance();
                Some(self.parse_block_body(true)?)
            } else if self.peek().kind == TokenKind::Colon {
                self.advance();
                Some(self.parse_block_body(false)?)
            } else {
                None
            };
            methods.push((
                mname,
                params,
                ret_ty,
                default_body,
                fn_tok.span,
                fn_tok.lang_at_token,
            ));
            if is_brace {
                self.skip_brace_seps();
            } else {
                self.skip_stmt_seps();
            }
        }
        if is_brace {
            self.expect(
                TokenKind::RBrace,
                "Se esperaba '}' al cerrar 'rasgo'",
                "Expected '}' to close 'trait'",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }
        self.traits.insert(trait_name, methods);
        Ok(())
    }

    pub(super) fn parse_struct(&mut self, is_pub: bool) -> Result<Option<StructDecl>, Diagnostic> {
        let st_tok = self.advance();
        let name_tok = self.peek().clone();
        let name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match st_tok.lang_at_token {
                    Lang::Spanish => "Se esperaba el nombre de la estructura",
                    Lang::English => "Expected struct name",
                };
                return Err(Diagnostic::new(name_tok.span, st_tok.lang_at_token, msg));
            }
        };
        let (type_params, trait_bounds) = self.parse_type_params()?;

        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después del nombre de la estructura",
            "Expected ':' or '{' after struct name",
        )?;
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado de campos en la estructura",
                "Expected indented field block in struct",
            )?;
        }

        let mut fields = Vec::new();
        let mut private_fields = Vec::new();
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
            let field_is_pub = self.take_visibility_in_struct().unwrap_or(true);
            let f_tok = self.peek().clone();
            let f_name = match ident_like_name(&f_tok.kind, f_tok.lang_at_token) {
                Some(n) => {
                    self.advance();
                    n
                }
                None => {
                    let msg = match f_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de campo",
                        Lang::English => "Expected field name",
                    };
                    return Err(Diagnostic::new(f_tok.span, f_tok.lang_at_token, msg));
                }
            };
            let mut f_ty = None;
            if self.peek().kind == TokenKind::Colon {
                self.advance();
                f_ty = Some(self.parse_type_name()?);
            }
            if !field_is_pub {
                private_fields.push(f_name.clone());
            }
            fields.push(Param {
                name: f_name,
                ty: f_ty,
                span: f_tok.span,
            });
            if is_brace && self.peek().kind == TokenKind::Comma {
                self.advance();
            }
            if is_brace {
                self.skip_brace_seps();
            } else {
                self.skip_newlines();
            }
        }
        if is_brace {
            self.expect(
                TokenKind::RBrace,
                "Se esperaba '}' al cerrar la estructura",
                "Expected '}' to close struct",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        if !type_params.is_empty() {
            self.generic_structs.insert(
                name.clone(),
                GenericStructTemplate {
                    name,
                    type_params,
                    trait_bounds,
                    fields,
                    is_pub,
                    private_fields,
                    span: st_tok.span,
                    lang: st_tok.lang_at_token,
                },
            );
            return Ok(None);
        }

        let mut field_map = HashMap::new();
        let mut field_order = Vec::with_capacity(fields.len());
        for f in &fields {
            field_order.push(f.name.clone());
            if let Some(ref fty) = f.ty {
                field_map.insert(f.name.clone(), fty.clone());
            }
        }
        self.struct_fields.insert(name.clone(), field_map);
        self.struct_param_order.insert(name.clone(), field_order);

        Ok(Some(StructDecl {
            name,
            fields,
            is_pub,
            private_fields,
            span: st_tok.span,
            lang: st_tok.lang_at_token,
        }))
    }
}
