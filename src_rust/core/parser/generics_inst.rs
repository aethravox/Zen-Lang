use std::collections::HashMap;

use super::super::ast::{FunctionDecl, Param, Stmt, StructDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::subst::{mangle_ty, subst_ty, subst_ty_stmt};
use super::Parser;

impl Parser {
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
