use std::collections::HashMap;

use super::super::ast::{Expr, ExternFnDecl, FunctionDecl, Param, StructDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::generics::GenericFnTemplate;
use super::subst::mangle_ty;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_function(&mut self, is_pub: bool) -> Result<Option<FunctionDecl>, Diagnostic> {
        let fn_tok = self.advance();
        let name_tok = self.peek().clone();
        let name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match fn_tok.lang_at_token {
                    Lang::Spanish => "Se esperaba el nombre de la función",
                    Lang::English => "Expected function name",
                };
                return Err(Diagnostic::new(name_tok.span, fn_tok.lang_at_token, msg));
            }
        };
        let (type_params, trait_bounds) = self.parse_type_params()?;
        let saved_active_tp = self.active_type_params.clone();
        for tp in &type_params {
            self.active_type_params.insert(tp.clone());
        }

        self.expect(
            TokenKind::LParen,
            "Se esperaba '(' después del nombre de la función",
            "Expected '(' after function name",
        )?;

        let mut params = Vec::new();
        let mut param_enums: Vec<(String, Option<String>)> = Vec::new();
        let mut defaults: Vec<Option<Expr>> = Vec::new();
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let p_tok = self.peek().clone();
            let p_name = match ident_like_name(&p_tok.kind, p_tok.lang_at_token) {
                Some(n) => {
                    self.advance();
                    n
                }
                None => {
                    let msg = match p_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de parámetro",
                        Lang::English => "Expected parameter name",
                    };
                    return Err(Diagnostic::new(p_tok.span, p_tok.lang_at_token, msg));
                }
            };
            let mut p_ty = None;
            let mut p_enum = None;
            if self.peek().kind == TokenKind::Colon {
                self.advance();
                let (pty, penum) = self.parse_type_with_enum()?;
                p_ty = Some(pty);
                p_enum = penum;
            } else if params.is_empty() && (p_name == "propio" || p_name == "self") {
                if let Some(ref target) = self.current_impl {
                    p_ty = Some(ZenType::Struct(target.clone()));
                }
            }
            let def_expr = if self.peek().kind == TokenKind::Eq {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };
            defaults.push(def_expr);
            param_enums.push((p_name.clone(), p_enum));
            params.push(Param {
                name: p_name,
                ty: p_ty,
                span: p_tok.span,
            });
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(
            TokenKind::RParen,
            "Se esperaba ')' al cerrar parámetros",
            "Expected ')' after parameters",
        )?;

        if type_params.is_empty() {
            let fn_key = match self.current_impl {
                Some(ref target) => format!("{}__{}", target, name),
                None => name.clone(),
            };
            self.fn_params.insert(
                fn_key.clone(),
                params.iter().map(|p| p.name.clone()).collect(),
            );
            if defaults.iter().any(|d| d.is_some()) {
                self.default_args.insert(fn_key, defaults);
            }
        }

        let mut return_type = None;
        let mut return_enum = None;
        if self.peek().kind == TokenKind::Arrow {
            self.advance();
            let (rty, renum) = self.parse_type_with_enum()?;
            return_type = Some(rty);
            return_enum = renum;
        }

        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' antes del cuerpo de la función",
            "Expected ':' or '{' before function body",
        )?;

        let saved_types = self.local_types.clone();
        let saved_enums = self.local_enums.clone();
        self.local_types.clear();
        self.local_enums.clear();
        for (p, (_, maybe_enum)) in params.iter().zip(param_enums.iter()) {
            if let Some(ref ty) = p.ty {
                self.local_types.insert(p.name.clone(), ty.clone());
            }
            if let Some(ref ename) = maybe_enum {
                self.local_enums.insert(p.name.clone(), ename.clone());
            }
        }
        if type_params.is_empty() {
            let fn_key = match self.current_impl {
                Some(ref target) => format!("{}__{}", target, name),
                None => name.clone(),
            };
            if let Some(ref ret) = return_type {
                self.fn_ret_types.insert(fn_key.clone(), ret.clone());
                if let Some(ref target) = self.current_impl {
                    self.methods
                        .entry(target.clone())
                        .or_default()
                        .insert(name.clone(), return_type.clone());
                }
            }
            if let Some(ref re) = return_enum {
                self.fn_ret_enums.insert(fn_key, re.clone());
            }
        }

        let body_res = self.parse_block_body(is_brace);
        self.local_types = saved_types;
        self.local_enums = saved_enums;
        self.active_type_params = saved_active_tp;
        let body = body_res?;
        if !type_params.is_empty() {
            let fn_key = match self.current_impl {
                Some(ref target) => {
                    self.generic_methods
                        .entry(target.clone())
                        .or_default()
                        .insert(name.clone());
                    format!("{}__{}", target, name)
                }
                None => name.clone(),
            };
            self.generic_fns.insert(
                fn_key,
                GenericFnTemplate {
                    type_params,
                    trait_bounds,
                    params,
                    return_type,
                    body,
                    is_pub,
                    span: fn_tok.span,
                    lang: fn_tok.lang_at_token,
                },
            );
            return Ok(None);
        }
        Ok(Some(FunctionDecl {
            name,
            params,
            return_type,
            body,
            is_pub,
            span: fn_tok.span,
            lang: fn_tok.lang_at_token,
        }))
    }

    fn parse_c_abi_type(&mut self) -> Result<(ZenType, String, bool), Diagnostic> {
        let tok = self.peek().clone();
        if tok.kind == TokenKind::Amp {
            let (ty, _) = self.parse_type_with_enum()?;
            return Ok((ty, "ptr".to_string(), false));
        }
        if let TokenKind::Ident(ref raw_name) = tok.kind {
            let lower = raw_name.to_lowercase();
            let (c_ty, unsigned) = match lower.as_str() {
                "i8" | "char" => ("i8", false),
                "u8" | "byte" => ("i8", true),
                "i16" => ("i16", false),
                "u16" => ("i16", true),
                "i32" => ("i32", false),
                "u32" => ("i32", true),
                "bool" | "booleano" => ("i8", true),
                "f32" => ("float", false),
                "f64" | "float" | "decimal" => ("double", false),
                "str" | "texto" | "string" | "ptr" | "puntero" => ("ptr", false),
                "void" | "vacio" | "vacío" => ("void", false),
                "i64" | "u64" | "isize" | "usize" | "int" | "entero" => ("i64", false),
                _ => ("i64", false),
            };
            let (ty, _) = self.parse_type_with_enum()?;
            let final_c = if c_ty == "i64" && matches!(ty, ZenType::Ptr | ZenType::Str) {
                "ptr"
            } else if c_ty == "i64" && matches!(ty, ZenType::Float) {
                "double"
            } else if c_ty == "i64" && matches!(ty, ZenType::Void) {
                "void"
            } else {
                c_ty
            };
            return Ok((ty, final_c.to_string(), unsigned));
        }
        let (ty, _) = self.parse_type_with_enum()?;
        let c_ty = match ty {
            ZenType::Float => "double",
            ZenType::Ptr | ZenType::Str => "ptr",
            ZenType::Void => "void",
            _ => "i64",
        };
        Ok((ty, c_ty.to_string(), false))
    }

    pub(super) fn parse_extern_fn(&mut self, is_pub: bool) -> Result<ExternFnDecl, Diagnostic> {
        let ext_tok = self.advance();
        let lib = match self.peek().kind.clone() {
            TokenKind::StrLit(s) => {
                self.advance();
                Some(s)
            }
            _ => None,
        };
        let fn_tok = self.peek().clone();
        let is_fn_kw = fn_tok.kind == TokenKind::Fn
            || matches!(
                &fn_tok.kind,
                TokenKind::Ident(n) if n == "fn" || n == "funcion" || n == "función"
            );
        if !is_fn_kw {
            let msg = match ext_tok.lang_at_token {
                Lang::Spanish => "Se esperaba 'funcion' o 'fn' tras 'externo'",
                Lang::English => "Expected 'fn' or 'funcion' after 'extern'",
            };
            return Err(Diagnostic::new(fn_tok.span, ext_tok.lang_at_token, msg));
        }
        self.advance();

        let name_tok = self.peek().clone();
        let name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match ext_tok.lang_at_token {
                    Lang::Spanish => "Se esperaba el nombre de la función externa",
                    Lang::English => "Expected external function name",
                };
                return Err(Diagnostic::new(name_tok.span, ext_tok.lang_at_token, msg));
            }
        };

        self.expect(
            TokenKind::LParen,
            "Se esperaba '(' después del nombre de la función externa",
            "Expected '(' after external function name",
        )?;

        let mut params = Vec::new();
        let mut c_params = Vec::new();
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let p_tok = self.peek().clone();
            let p_name = match ident_like_name(&p_tok.kind, p_tok.lang_at_token) {
                Some(n) => {
                    self.advance();
                    n
                }
                None => {
                    let msg = match p_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de parámetro en función externa",
                        Lang::English => "Expected parameter name in external function",
                    };
                    return Err(Diagnostic::new(p_tok.span, p_tok.lang_at_token, msg));
                }
            };
            let (p_ty, c_ty) = if self.peek().kind == TokenKind::Colon {
                self.advance();
                let (ty, c_abi, _) = self.parse_c_abi_type()?;
                (ty, c_abi)
            } else {
                (ZenType::Int, "i64".to_string())
            };
            params.push(Param {
                name: p_name,
                ty: Some(p_ty),
                span: p_tok.span,
            });
            c_params.push(c_ty);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(
            TokenKind::RParen,
            "Se esperaba ')' al cerrar parámetros de función externa",
            "Expected ')' after external function parameters",
        )?;

        let (return_type, c_ret, c_ret_unsigned) = if self.peek().kind == TokenKind::Arrow {
            self.advance();
            self.parse_c_abi_type()?
        } else {
            (ZenType::Void, "void".to_string(), false)
        };

        if self.peek().kind == TokenKind::Semicolon {
            self.advance();
        }

        self.fn_params.insert(
            name.clone(),
            params.iter().map(|p| p.name.clone()).collect(),
        );
        self.fn_ret_types.insert(name.clone(), return_type.clone());

        Ok(ExternFnDecl {
            name,
            lib,
            params,
            c_params,
            return_type,
            c_ret,
            c_ret_unsigned,
            is_pub,
            span: ext_tok.span,
            lang: ext_tok.lang_at_token,
        })
    }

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
