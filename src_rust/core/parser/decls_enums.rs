use std::collections::HashMap;

use super::super::ast::{Expr, FunctionDecl, Param, Stmt, StructDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::generics::GenericEnumTemplate;
use super::subst::default_expr_for_ty;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_enum(&mut self, is_pub: bool) -> Result<(), Diagnostic> {
        let enum_tok = self.advance();
        let name_tok = self.peek().clone();
        let enum_name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match enum_tok.lang_at_token {
                    Lang::Spanish => "Se esperaba el nombre de la enumeración",
                    Lang::English => "Expected enum name",
                };
                return Err(Diagnostic::new(name_tok.span, enum_tok.lang_at_token, msg));
            }
        };
        let (type_params, trait_bounds) = self.parse_type_params()?;

        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después del nombre de la enumeración",
            "Expected ':' or '{' after enum name",
        )?;
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado de variantes en la enumeración",
                "Expected indented variant block in enum",
            )?;
        }

        let mut parsed_variants: Vec<(String, i64, Vec<(String, ZenType)>, Span)> = Vec::new();
        let mut next_value: i64 = 0;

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
            let v_tok = self.peek().clone();
            let v_name = match ident_like_name(&v_tok.kind, v_tok.lang_at_token) {
                Some(n) => {
                    self.advance();
                    n
                }
                None => {
                    let msg = match v_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de variante en enumeración",
                        Lang::English => "Expected enum variant name",
                    };
                    return Err(Diagnostic::new(v_tok.span, v_tok.lang_at_token, msg));
                }
            };

            let mut payload: Vec<(String, ZenType)> = Vec::new();
            if self.peek().kind == TokenKind::LParen {
                self.advance();
                let mut p_idx = 0usize;
                while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                    let (p_name, p_ty) = if matches!(self.peek().kind, TokenKind::Ident(_))
                        && self.peek_next().kind == TokenKind::Colon
                    {
                        let ntok = self.advance();
                        self.advance();
                        let pname = match ntok.kind {
                            TokenKind::Ident(n) => n,
                            _ => format!("arg{}", p_idx),
                        };
                        let pty = self.parse_type_name()?;
                        (pname, pty)
                    } else {
                        let pty = self.parse_type_name()?;
                        (format!("arg{}", p_idx), pty)
                    };
                    payload.push((p_name, p_ty));
                    p_idx += 1;
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(
                    TokenKind::RParen,
                    "Se esperaba ')' al cerrar variante de enumeración",
                    "Expected ')' to close enum variant payload",
                )?;
            }

            let value = if self.peek().kind == TokenKind::Eq {
                self.advance();
                let negative = if self.peek().kind == TokenKind::Minus {
                    self.advance();
                    true
                } else {
                    false
                };
                let lit_tok = self.peek().clone();
                match lit_tok.kind {
                    TokenKind::IntLit(n) => {
                        self.advance();
                        if negative { -n } else { n }
                    }
                    _ => {
                        let msg = match enum_tok.lang_at_token {
                            Lang::Spanish => "El valor de la variante debe ser un entero",
                            Lang::English => "Enum variant value must be an integer",
                        };
                        return Err(Diagnostic::new(lit_tok.span, enum_tok.lang_at_token, msg));
                    }
                }
            } else {
                next_value
            };

            parsed_variants.push((v_name, value, payload, v_tok.span));
            next_value = value.wrapping_add(1);

            if self.peek().kind == TokenKind::Comma {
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
                "Se esperaba '}' al cerrar la enumeración",
                "Expected '}' to close enum",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        if !type_params.is_empty() {
            self.generic_enums.insert(
                enum_name.clone(),
                GenericEnumTemplate {
                    name: enum_name,
                    type_params,
                    trait_bounds,
                    variants: parsed_variants,
                    is_pub,
                    span: enum_tok.span,
                    lang: enum_tok.lang_at_token,
                },
            );
            return Ok(());
        }
        self.register_enum_concrete(
            enum_name,
            parsed_variants,
            is_pub,
            enum_tok.span,
            enum_tok.lang_at_token,
        );
        Ok(())
    }

    pub(super) fn register_enum_concrete(
        &mut self,
        enum_name: String,
        parsed_variants: Vec<(String, i64, Vec<(String, ZenType)>, Span)>,
        is_pub: bool,
        enum_span: Span,
        enum_lang: Lang,
    ) {
        let has_data = parsed_variants.iter().any(|(_, _, p, _)| !p.is_empty());
        if !has_data {
            let mut variants = HashMap::new();
            for (v_name, value, _, _) in parsed_variants {
                variants.insert(v_name, value);
            }
            self.enums.insert(enum_name, variants);
        } else {
            let mut struct_fields_vec = vec![Param {
                name: "_tag".to_string(),
                ty: Some(ZenType::Int),
                span: enum_span,
            }];
            let mut field_map = HashMap::new();
            field_map.insert("_tag".to_string(), ZenType::Int);
            let mut field_order = vec!["_tag".to_string()];

            let mut all_slots: Vec<(String, usize, String, ZenType)> = Vec::new();
            for (v_name, _, payload, v_span) in &parsed_variants {
                for (i, (_, p_ty)) in payload.iter().enumerate() {
                    let slot_name = format!("_{}_{}", v_name, i);
                    struct_fields_vec.push(Param {
                        name: slot_name.clone(),
                        ty: Some(p_ty.clone()),
                        span: *v_span,
                    });
                    field_map.insert(slot_name.clone(), p_ty.clone());
                    field_order.push(slot_name.clone());
                    all_slots.push((v_name.clone(), i, slot_name, p_ty.clone()));
                }
            }

            self.struct_fields.insert(enum_name.clone(), field_map);
            self.struct_param_order
                .insert(enum_name.clone(), field_order);
            self.extra_structs.push(StructDecl {
                name: enum_name.clone(),
                fields: struct_fields_vec,
                is_pub,
                private_fields: Vec::new(),
                span: enum_span,
                lang: enum_lang,
            });

            let mut variant_meta: HashMap<String, (i64, Vec<(String, ZenType)>)> = HashMap::new();
            for (v_name, tag_id, payload, v_span) in parsed_variants {
                let mut ctor_params = Vec::with_capacity(payload.len());
                let mut ctor_param_names = Vec::with_capacity(payload.len());
                for (pname, pty) in &payload {
                    ctor_params.push(Param {
                        name: pname.clone(),
                        ty: Some(pty.clone()),
                        span: v_span,
                    });
                    ctor_param_names.push(pname.clone());
                }

                let mut ctor_args = Vec::with_capacity(1 + all_slots.len());
                ctor_args.push(Expr::Int(tag_id, v_span));
                for (slot_v, slot_i, _, slot_ty) in &all_slots {
                    if slot_v == &v_name {
                        let pname = &payload[*slot_i].0;
                        ctor_args.push(Expr::Var(pname.clone(), v_span));
                    } else {
                        ctor_args.push(default_expr_for_ty(slot_ty, v_span));
                    }
                }

                let ctor_name = format!("{}__{}", enum_name, v_name);
                let ret_ty = ZenType::Struct(enum_name.clone());
                self.fn_ret_types.insert(ctor_name.clone(), ret_ty.clone());
                self.fn_params.insert(ctor_name.clone(), ctor_param_names);
                self.extra_functions.push(FunctionDecl {
                    name: ctor_name,
                    params: ctor_params,
                    return_type: Some(ret_ty),
                    body: vec![Stmt::Return {
                        value: Some(Expr::Call {
                            callee: enum_name.clone(),
                            args: ctor_args,
                            span: v_span,
                            lang: enum_lang,
                        }),
                        span: v_span,
                        lang: enum_lang,
                    }],
                    is_pub,
                    span: v_span,
                    lang: enum_lang,
                });

                let meta_fields: Vec<(String, ZenType)> = payload
                    .iter()
                    .enumerate()
                    .map(|(i, (_, pty))| (format!("_{}_{}", v_name, i), pty.clone()))
                    .collect();
                variant_meta.insert(v_name, (tag_id, meta_fields));
            }
            self.data_enums.insert(enum_name, variant_meta);
        }
    }
}
