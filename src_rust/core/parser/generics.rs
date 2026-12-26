use std::collections::HashMap;

use super::super::ast::{Expr, FunctionDecl, Param, Stmt, StructDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::subst::{mangle_ty, subst_ty, subst_ty_stmt};
use super::Parser;

pub(super) struct GenericStructTemplate {
    pub(super) name: String,
    pub(super) type_params: Vec<String>,
    pub(super) trait_bounds: Vec<(String, Vec<String>)>,
    pub(super) fields: Vec<Param>,
    pub(super) is_pub: bool,
    pub(super) private_fields: Vec<String>,
    pub(super) span: Span,
    pub(super) lang: Lang,
}

pub(super) struct GenericEnumTemplate {
    pub(super) name: String,
    pub(super) type_params: Vec<String>,
    pub(super) trait_bounds: Vec<(String, Vec<String>)>,
    pub(super) variants: Vec<(String, i64, Vec<(String, ZenType)>, Span)>,
    pub(super) is_pub: bool,
    pub(super) span: Span,
    pub(super) lang: Lang,
}

pub(super) struct GenericFnTemplate {
    pub(super) name: String,
    pub(super) type_params: Vec<String>,
    pub(super) trait_bounds: Vec<(String, Vec<String>)>,
    pub(super) params: Vec<Param>,
    pub(super) return_type: Option<ZenType>,
    pub(super) body: Vec<Stmt>,
    pub(super) is_pub: bool,
    pub(super) span: Span,
    pub(super) lang: Lang,
}

pub(super) type TraitMethod = (
    String,
    Vec<Param>,
    Option<ZenType>,
    Option<Vec<Stmt>>,
    Span,
    Lang,
);

pub(super) fn canonical_type_keys(ty: &ZenType) -> Vec<String> {
    match ty {
        ZenType::Int => vec!["i64".to_string(), "entero".to_string(), "int".to_string()],
        ZenType::Float => vec!["f64".to_string(), "decimal".to_string(), "float".to_string()],
        ZenType::Bool => vec!["bool".to_string(), "booleano".to_string()],
        ZenType::Str => vec!["str".to_string(), "texto".to_string(), "string".to_string()],
        ZenType::Ptr => vec!["ptr".to_string(), "puntero".to_string()],
        ZenType::List | ZenType::ListOf(_) => vec!["lista".to_string(), "list".to_string()],
        ZenType::Map { .. } => vec!["mapa".to_string(), "map".to_string()],
        ZenType::Struct(s) => vec![s.clone()],
        other => vec![mangle_ty(other)],
    }
}

pub(super) fn canonical_primitive_alias(name: &str) -> Option<&'static str> {
    match name.to_lowercase().as_str() {
        "int" | "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64"
        | "usize" | "char" | "byte" | "caracter" | "entero" => Some("i64"),
        "float" | "f32" | "f64" | "decimal" => Some("f64"),
        "bool" | "booleano" => Some("bool"),
        "str" | "texto" | "string" => Some("str"),
        "ptr" | "puntero" => Some("ptr"),
        "lista" | "list" => Some("list"),
        "mapa" | "map" => Some("map"),
        _ => None,
    }
}

impl Parser {
    pub(super) fn expect_type_gt(
        &mut self,
        msg_es: &str,
        msg_en: &str,
    ) -> Result<(), Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Gt => {
                self.advance();
                Ok(())
            }
            TokenKind::Shr => {
                // Split `>>` into two consecutive `>` tokens for nested generics like Caja<Res<i64, texto>>
                if let Some(cur) = self.tokens.get_mut(self.pos) {
                    cur.kind = TokenKind::Gt;
                }
                Ok(())
            }
            _ => {
                let msg = match tok.lang_at_token {
                    Lang::Spanish => msg_es.to_string(),
                    Lang::English => msg_en.to_string(),
                };
                Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
            }
        }
    }

    pub(super) fn parse_type_params(
        &mut self,
    ) -> Result<(Vec<String>, Vec<(String, Vec<String>)>), Diagnostic> {
        if self.peek().kind != TokenKind::Lt {
            return Ok((Vec::new(), Vec::new()));
        }
        let ltok = self.advance();
        let lang = ltok.lang_at_token;
        let mut params = Vec::new();
        let mut bounds: Vec<(String, Vec<String>)> = Vec::new();
        while !matches!(self.peek().kind, TokenKind::Gt | TokenKind::Shr | TokenKind::Eof) {
            let ptok = self.peek().clone();
            let pname = match ptok.kind {
                TokenKind::Ident(ref n) => {
                    self.advance();
                    n.clone()
                }
                _ => {
                    let msg = match lang {
                        Lang::Spanish => "Se esperaba nombre de parámetro de tipo genérico",
                        Lang::English => "Expected generic type parameter name",
                    };
                    return Err(Diagnostic::new(ptok.span, lang, msg));
                }
            };
            // Parse and preserve trait bounds: T: Mostrable + Clonar
            let mut req_traits = Vec::new();
            if self.peek().kind == TokenKind::Colon {
                self.advance();
                loop {
                    let btok = self.peek().clone();
                    match btok.kind {
                        TokenKind::Ident(ref tname) => {
                            self.advance();
                            req_traits.push(tname.clone());
                        }
                        _ => {
                            let msg = match lang {
                                Lang::Spanish => {
                                    "Se esperaba nombre de rasgo tras ':' en restricción genérica"
                                }
                                Lang::English => {
                                    "Expected trait name after ':' in generic trait bound"
                                }
                            };
                            return Err(Diagnostic::new(btok.span, lang, msg));
                        }
                    }
                    if self.peek().kind == TokenKind::Plus {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            if !req_traits.is_empty() {
                bounds.push((pname.clone(), req_traits));
            }
            params.push(pname);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect_type_gt(
            "Se esperaba '>' al cerrar parámetros genéricos",
            "Expected '>' to close generic parameters",
        )?;
        Ok((params, bounds))
    }

    pub(super) fn parse_type_args(&mut self) -> Result<Vec<ZenType>, Diagnostic> {
        self.expect(
            TokenKind::Lt,
            "Se esperaba '<' en argumentos genéricos",
            "Expected '<' in generic type arguments",
        )?;
        let mut args = Vec::new();
        while !matches!(self.peek().kind, TokenKind::Gt | TokenKind::Shr | TokenKind::Eof) {
            args.push(self.parse_type_name()?);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect_type_gt(
            "Se esperaba '>' al cerrar argumentos genéricos",
            "Expected '>' to close generic type arguments",
        )?;
        Ok(args)
    }

    pub(super) fn type_satisfies_trait(&self, ty: &ZenType, trait_name: &str) -> bool {
        if let ZenType::Struct(ref s) = ty {
            if self.active_type_params.contains(s) {
                return true;
            }
        }
        for key in canonical_type_keys(ty) {
            if self
                .trait_impls
                .get(&key)
                .map(|set| set.contains(trait_name))
                .unwrap_or(false)
            {
                return true;
            }
        }
        false
    }

    pub(super) fn check_trait_bounds(
        &self,
        item_name: &str,
        type_params: &[String],
        trait_bounds: &[(String, Vec<String>)],
        targs: &[ZenType],
        span: Span,
        lang: Lang,
    ) -> Result<(), Diagnostic> {
        for (pname, req_traits) in trait_bounds {
            let Some(idx) = type_params.iter().position(|p| p == pname) else {
                continue;
            };
            let Some(ty) = targs.get(idx) else {
                continue;
            };
            for trait_name in req_traits {
                if !self.traits.contains_key(trait_name) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Rasgo/interfaz '{}' no definido (requerido por '{}')",
                            trait_name, item_name
                        ),
                        Lang::English => format!(
                            "Trait/interface '{}' is not defined (required by '{}')",
                            trait_name, item_name
                        ),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                if !self.type_satisfies_trait(ty, trait_name) {
                    let ty_label = mangle_ty(ty);
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "El tipo '{}' no implementa el rasgo requerido '{}' para '{}'",
                            ty_label, trait_name, item_name
                        ),
                        Lang::English => format!(
                            "Type '{}' does not implement required trait '{}' for '{}'",
                            ty_label, trait_name, item_name
                        ),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            }
        }
        Ok(())
    }

    pub(super) fn infer_generic_fn_args(
        &self,
        fn_key: &str,
        raw_args: &[(Option<String>, Expr)],
        span: Span,
        lang: Lang,
    ) -> Result<Vec<ZenType>, Diagnostic> {
        let tpl = self.generic_fns.get(fn_key).ok_or_else(|| {
            let msg = match lang {
                Lang::Spanish => format!("Función genérica '{}' no encontrada", fn_key),
                Lang::English => format!("Generic function '{}' not found", fn_key),
            };
            Diagnostic::new(span, lang, msg)
        })?;
        let tpl_tp = &tpl.type_params;
        let tpl_params = &tpl.params;
        let mut inferred: HashMap<String, ZenType> = HashMap::new();
        for (i, (_, expr)) in raw_args.iter().enumerate() {
            if let Some(Some(ZenType::Struct(ref tp_name))) = tpl_params.get(i).map(|p| &p.ty) {
                if tpl_tp.contains(tp_name) {
                    if let Some(aty) = self.infer_expr_ty(expr) {
                        inferred.entry(tp_name.clone()).or_insert(aty);
                    }
                }
            }
        }
        let mut targs = Vec::with_capacity(tpl_tp.len());
        for tp in tpl_tp {
            let ty = inferred.get(tp).cloned().ok_or_else(|| {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "No se pudo inferir el tipo genérico '{}' al llamar a '{}'",
                        tp, fn_key
                    ),
                    Lang::English => format!(
                        "Could not infer generic type '{}' when calling '{}'",
                        tp, fn_key
                    ),
                };
                Diagnostic::new(span, lang, msg)
            })?;
            targs.push(ty);
        }
        Ok(targs)
    }

    pub(super) fn instantiate_struct(
        &mut self,
        name: &str,
        targs: &[ZenType],
        span: Span,
        lang: Lang,
    ) -> Result<String, Diagnostic> {
        let (tpl_tp, tpl_bounds) = {
            let tpl = self.generic_structs.get(name).ok_or_else(|| {
                let msg = match lang {
                    Lang::Spanish => format!("Estructura genérica '{}' no encontrada", name),
                    Lang::English => format!("Generic struct '{}' not found", name),
                };
                Diagnostic::new(span, lang, msg)
            })?;
            if tpl.type_params.len() != targs.len() {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "'{}' espera {} argumento(s) de tipo, se recibieron {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                    Lang::English => format!(
                        "'{}' expects {} type argument(s), got {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            (tpl.type_params.clone(), tpl.trait_bounds.clone())
        };
        self.check_trait_bounds(name, &tpl_tp, &tpl_bounds, targs, span, lang)?;
        let suffix: Vec<String> = targs.iter().map(mangle_ty).collect();
        let mangled = format!("{}__{}", name, suffix.join("__"));
        if self.monomorphized.contains(&mangled) {
            return Ok(mangled);
        }
        let tpl = self.generic_structs.get(name).unwrap();
        let mut map = HashMap::new();
        for (tp, ta) in tpl.type_params.iter().zip(targs.iter()) {
            map.insert(tp.clone(), ta.clone());
        }
        let fields: Vec<Param> = tpl
            .fields
            .iter()
            .map(|f| Param {
                name: f.name.clone(),
                ty: f.ty.as_ref().map(|t| subst_ty(t, &map)),
                span: f.span,
            })
            .collect();
        let s_is_pub = tpl.is_pub;
        let s_priv_fields = tpl.private_fields.clone();
        let s_span = tpl.span;
        let s_lang = tpl.lang;

        let mut field_map = HashMap::new();
        let mut field_order = Vec::with_capacity(fields.len());
        for f in &fields {
            field_order.push(f.name.clone());
            if let Some(ref fty) = f.ty {
                field_map.insert(f.name.clone(), fty.clone());
            }
        }
        self.struct_fields.insert(mangled.clone(), field_map);
        self.struct_param_order.insert(mangled.clone(), field_order);
        self.extra_structs.push(StructDecl {
            name: mangled.clone(),
            fields,
            is_pub: s_is_pub,
            private_fields: s_priv_fields,
            span: s_span,
            lang: s_lang,
        });
        self.monomorphized.insert(mangled.clone());
        Ok(mangled)
    }

    pub(super) fn instantiate_enum(
        &mut self,
        name: &str,
        targs: &[ZenType],
        span: Span,
        lang: Lang,
    ) -> Result<String, Diagnostic> {
        let (tpl_tp, tpl_bounds) = {
            let tpl = self.generic_enums.get(name).ok_or_else(|| {
                let msg = match lang {
                    Lang::Spanish => format!("Enumeración genérica '{}' no encontrada", name),
                    Lang::English => format!("Generic enum '{}' not found", name),
                };
                Diagnostic::new(span, lang, msg)
            })?;
            if tpl.type_params.len() != targs.len() {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "'{}' espera {} argumento(s) de tipo, se recibieron {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                    Lang::English => format!(
                        "'{}' expects {} type argument(s), got {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            (tpl.type_params.clone(), tpl.trait_bounds.clone())
        };
        self.check_trait_bounds(name, &tpl_tp, &tpl_bounds, targs, span, lang)?;
        let suffix: Vec<String> = targs.iter().map(mangle_ty).collect();
        let mangled = format!("{}__{}", name, suffix.join("__"));
        if self.monomorphized.contains(&mangled) {
            return Ok(mangled);
        }
        let tpl = self.generic_enums.get(name).unwrap();
        let mut map = HashMap::new();
        for (tp, ta) in tpl.type_params.iter().zip(targs.iter()) {
            map.insert(tp.clone(), ta.clone());
        }
        let concrete_variants: Vec<(String, i64, Vec<(String, ZenType)>, Span)> = tpl
            .variants
            .iter()
            .map(|(vname, tag, payload, vspan)| {
                let p = payload
                    .iter()
                    .map(|(pn, pt)| (pn.clone(), subst_ty(pt, &map)))
                    .collect();
                (vname.clone(), *tag, p, *vspan)
            })
            .collect();
        let e_is_pub = tpl.is_pub;
        let e_span = tpl.span;
        let e_lang = tpl.lang;
        self.register_enum_concrete(mangled.clone(), concrete_variants, e_is_pub, e_span, e_lang);
        self.monomorphized.insert(mangled.clone());
        Ok(mangled)
    }

    pub(super) fn instantiate_fn(
        &mut self,
        name: &str,
        targs: &[ZenType],
        span: Span,
        lang: Lang,
    ) -> Result<String, Diagnostic> {
        let (tpl_tp, tpl_bounds) = {
            let tpl = self.generic_fns.get(name).ok_or_else(|| {
                let msg = match lang {
                    Lang::Spanish => format!("Función genérica '{}' no encontrada", name),
                    Lang::English => format!("Generic function '{}' not found", name),
                };
                Diagnostic::new(span, lang, msg)
            })?;
            if tpl.type_params.len() != targs.len() {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "'{}' espera {} argumento(s) de tipo, se recibieron {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                    Lang::English => format!(
                        "'{}' expects {} type argument(s), got {}",
                        name,
                        tpl.type_params.len(),
                        targs.len()
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            (tpl.type_params.clone(), tpl.trait_bounds.clone())
        };
        self.check_trait_bounds(name, &tpl_tp, &tpl_bounds, targs, span, lang)?;
        let suffix: Vec<String> = targs.iter().map(mangle_ty).collect();
        let mangled = format!("{}__{}", name, suffix.join("__"));
        if self.monomorphized.contains(&mangled) {
            return Ok(mangled);
        }
        let tpl = self.generic_fns.get(name).unwrap();
        let mut map = HashMap::new();
        for (tp, ta) in tpl.type_params.iter().zip(targs.iter()) {
            map.insert(tp.clone(), ta.clone());
        }
        let params: Vec<Param> = tpl
            .params
            .iter()
            .map(|p| Param {
                name: p.name.clone(),
                ty: p.ty.as_ref().map(|t| subst_ty(t, &map)),
                span: p.span,
            })
            .collect();
        let return_type = tpl.return_type.as_ref().map(|t| subst_ty(t, &map));
        let body: Vec<Stmt> = tpl
            .body
            .iter()
            .cloned()
            .map(|s| subst_ty_stmt(s, &map))
            .collect();
        let f_is_pub = tpl.is_pub;
        let f_span = tpl.span;
        let f_lang = tpl.lang;

        self.fn_params.insert(
            mangled.clone(),
            params.iter().map(|p| p.name.clone()).collect(),
        );
        if let Some(ref ret) = return_type {
            self.fn_ret_types.insert(mangled.clone(), ret.clone());
        }
        self.extra_functions.push(FunctionDecl {
            name: mangled.clone(),
            params,
            return_type,
            body,
            is_pub: f_is_pub,
            span: f_span,
            lang: f_lang,
        });
        self.monomorphized.insert(mangled.clone());
        Ok(mangled)
    }
}
