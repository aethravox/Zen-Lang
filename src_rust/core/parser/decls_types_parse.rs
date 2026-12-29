use std::collections::HashMap;

use super::super::ast::{Param, StructDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::subst::mangle_ty;
use super::Parser;

impl Parser {
    pub(super) fn ensure_tuple_struct(
        &mut self,
        elem_tys: &[ZenType],
        span: Span,
        lang: Lang,
    ) -> String {
        let suffix: Vec<String> = elem_tys.iter().map(mangle_ty).collect();
        let name = format!("__zen_tuple_{}", suffix.join("__"));
        if self.struct_fields.contains_key(&name) {
            return name;
        }
        let mut fields = Vec::with_capacity(elem_tys.len());
        let mut field_map = HashMap::new();
        let mut field_order = Vec::with_capacity(elem_tys.len());
        for (i, ty) in elem_tys.iter().enumerate() {
            let fname = format!("_{}", i);
            field_order.push(fname.clone());
            field_map.insert(fname.clone(), ty.clone());
            fields.push(Param {
                name: fname,
                ty: Some(ty.clone()),
                span,
            });
        }
        self.struct_fields.insert(name.clone(), field_map);
        self.struct_param_order.insert(name.clone(), field_order);
        self.extra_structs.push(StructDecl {
            name: name.clone(),
            fields,
            is_pub: true,
            private_fields: Vec::new(),
            span,
            lang,
        });
        self.monomorphized.insert(name.clone());
        name
    }

    pub(super) fn parse_type_with_enum(&mut self) -> Result<(ZenType, Option<String>), Diagnostic> {
        let tok = self.peek().clone();
        if tok.kind == TokenKind::Amp {
            self.advance();
            let mutable = matches!(
                self.peek().kind,
                TokenKind::Ident(ref kw) if kw == "mut" || kw == "mutable"
            );
            if mutable {
                self.advance();
            }
            let (inner, inner_enum) = self.parse_type_with_enum()?;
            return Ok((
                ZenType::Ref {
                    mutable,
                    inner: Box::new(inner),
                },
                inner_enum,
            ));
        }
        if tok.kind == TokenKind::LParen {
            self.advance();
            let mut elem_tys = Vec::new();
            while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                elem_tys.push(self.parse_type_name()?);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(
                TokenKind::RParen,
                "Se esperaba ')' al cerrar tipo tupla",
                "Expected ')' to close tuple type",
            )?;
            let ty = if elem_tys.is_empty() {
                ZenType::Void
            } else if elem_tys.len() == 1 {
                elem_tys.into_iter().next().unwrap()
            } else {
                let sname = self.ensure_tuple_struct(&elem_tys, tok.span, tok.lang_at_token);
                ZenType::Struct(sname)
            };
            return Ok((ty, None));
        }
        let is_fn_type = tok.kind == TokenKind::Fn
            || (matches!(
                &tok.kind,
                TokenKind::Ident(n) if n == "fn" || n == "funcion" || n == "función"
            ) && self.peek_next().kind == TokenKind::LParen);
        if is_fn_type {
            self.advance();
            self.expect(
                TokenKind::LParen,
                "Se esperaba '(' tras 'fn'/'funcion' en tipo de función",
                "Expected '(' after 'fn' in function type",
            )?;
            let mut param_tys = Vec::new();
            while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                param_tys.push(self.parse_type_name()?);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(
                TokenKind::RParen,
                "Se esperaba ')' al cerrar tipos de función",
                "Expected ')' after function parameter types",
            )?;
            let ret_ty = if self.peek().kind == TokenKind::Arrow {
                self.advance();
                self.parse_type_name()?
            } else {
                ZenType::Void
            };
            return Ok((
                ZenType::Fn {
                    params: param_tys,
                    ret: Box::new(ret_ty),
                },
                None,
            ));
        }
        if let TokenKind::Ident(ref n) = tok.kind {
            let name = n.clone();
            if (name.eq_ignore_ascii_case("lista") || name.eq_ignore_ascii_case("list"))
                && self.peek_next().kind == TokenKind::Lt
            {
                self.advance();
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
                return Ok((ZenType::ListOf(Box::new(targs.into_iter().next().unwrap())), None));
            }
            if (name.eq_ignore_ascii_case("mapa") || name.eq_ignore_ascii_case("map"))
                && self.peek_next().kind == TokenKind::Lt
            {
                self.advance();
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
                let mut it = targs.into_iter();
                let k = it.next().unwrap();
                let v = it.next().unwrap();
                return Ok((
                    ZenType::Map {
                        key: Box::new(k),
                        val: Box::new(v),
                    },
                    None,
                ));
            }
            if self.generic_structs.contains_key(&name) && self.peek_next().kind == TokenKind::Lt {
                self.advance();
                let targs = self.parse_type_args()?;
                let mangled =
                    self.instantiate_struct(&name, &targs, tok.span, tok.lang_at_token)?;
                return Ok((ZenType::Struct(mangled), None));
            }
            if self.generic_enums.contains_key(&name) && self.peek_next().kind == TokenKind::Lt {
                self.advance();
                let targs = self.parse_type_args()?;
                let mangled = self.instantiate_enum(&name, &targs, tok.span, tok.lang_at_token)?;
                return Ok((ZenType::Struct(mangled.clone()), Some(mangled)));
            }
            let aliased_opt = self.type_aliases.get(&name).cloned();
            if let Some(aliased) = aliased_opt {
                self.advance();
                let enum_ref = if let ZenType::Struct(ref s) = aliased {
                    if self.data_enums.contains_key(s) {
                        Some(s.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                return Ok((aliased, enum_ref));
            }
            if self.enums.contains_key(&name) {
                self.advance();
                return Ok((ZenType::Int, Some(name)));
            }
            if self.data_enums.contains_key(&name) {
                self.advance();
                return Ok((ZenType::Struct(name.clone()), Some(name)));
            }
            if let Some(ty) = ZenType::from_name(&name) {
                self.advance();
                return Ok((ty, None));
            }
            self.advance();
            return Ok((ZenType::Struct(name), None));
        }
        let msg = match tok.lang_at_token {
            Lang::Spanish => {
                "Tipo de dato no válido (usa entero, decimal, booleano, texto, lista, puntero)"
            }
            Lang::English => "Invalid type name (use int, float, bool, str, list, ptr)",
        };
        Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
    }

    pub(super) fn parse_type_name(&mut self) -> Result<ZenType, Diagnostic> {
        self.parse_type_with_enum().map(|(ty, _)| ty)
    }
}
