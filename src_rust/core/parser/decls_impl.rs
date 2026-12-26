use std::collections::HashSet;

use super::super::ast::{FunctionDecl, ZenType};
use super::super::diagnostics::{Diagnostic, Lang};
use super::super::tokens::TokenKind;
use super::generics::canonical_primitive_alias;
use super::Parser;

impl Parser {
    pub(super) fn parse_impl(&mut self, impl_is_pub: bool) -> Result<Vec<FunctionDecl>, Diagnostic> {
        let impl_tok = self.advance();
        let name_tok = self.peek().clone();
        let raw_name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match impl_tok.lang_at_token {
                    Lang::Spanish => "Se esperaba el nombre de la estructura tras 'implementar'",
                    Lang::English => "Expected struct name after 'impl'",
                };
                return Err(Diagnostic::new(name_tok.span, impl_tok.lang_at_token, msg));
            }
        };
        let mut pre_target_args: Option<Vec<ZenType>> = None;
        if (self.generic_structs.contains_key(&raw_name)
            || self.generic_enums.contains_key(&raw_name))
            && self.peek().kind == TokenKind::Lt
        {
            pre_target_args = Some(self.parse_type_args()?);
        }
        let (trait_name, raw_target, target_args) = if self.peek().kind == TokenKind::For {
            self.advance();
            let ttok = self.peek().clone();
            let target = match ttok.kind {
                TokenKind::Ident(ref n) => {
                    self.advance();
                    n.clone()
                }
                _ => {
                    let msg = match impl_tok.lang_at_token {
                        Lang::Spanish => "Se esperaba tipo objetivo tras 'para' en 'implementar'",
                        Lang::English => "Expected target type after 'for' in 'impl'",
                    };
                    return Err(Diagnostic::new(ttok.span, impl_tok.lang_at_token, msg));
                }
            };
            let targs = if (self.generic_structs.contains_key(&target)
                || self.generic_enums.contains_key(&target))
                && self.peek().kind == TokenKind::Lt
            {
                Some(self.parse_type_args()?)
            } else {
                None
            };
            (Some(raw_name), target, targs)
        } else {
            (None, raw_name, pre_target_args)
        };
        let target_name = if let Some(targs) = target_args {
            if self.generic_structs.contains_key(&raw_target) {
                self.instantiate_struct(
                    &raw_target,
                    &targs,
                    impl_tok.span,
                    impl_tok.lang_at_token,
                )?
            } else {
                self.instantiate_enum(&raw_target, &targs, impl_tok.span, impl_tok.lang_at_token)?
            }
        } else {
            match self.type_aliases.get(&raw_target) {
                Some(ZenType::Struct(s)) => s.clone(),
                _ => raw_target,
            }
        };

        let is_brace = self.expect_block_header(
            "Se esperaba ':' o '{' después del nombre en 'implementar'",
            "Expected ':' or '{' after type name in 'impl'",
        )?;
        if is_brace {
            self.skip_brace_seps();
        } else {
            self.skip_newlines();
            self.expect(
                TokenKind::Indent,
                "Se esperaba bloque indentado de métodos en 'implementar'",
                "Expected indented method block in 'impl'",
            )?;
        }

        let prev_impl = self.current_impl.replace(target_name.clone());
        let mut impl_fns = Vec::new();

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
            let method_is_pub = self.take_visibility_if_decl().unwrap_or(impl_is_pub);
            if self.peek().kind != TokenKind::Fn {
                let bad_tok = self.peek().clone();
                let msg = match bad_tok.lang_at_token {
                    Lang::Spanish => "Solo se permiten funciones/métodos dentro de 'implementar'",
                    Lang::English => "Only functions/methods are allowed inside 'impl'",
                };
                self.current_impl = prev_impl;
                return Err(Diagnostic::new(bad_tok.span, bad_tok.lang_at_token, msg));
            }
            let Some(mut func) = self.parse_function(method_is_pub)? else {
                continue;
            };
            let orig_name = func.name.clone();
            let mangled = format!("{}__{}", target_name, orig_name);
            func.name = mangled.clone();
            if orig_name == "drop" || orig_name == "destruir" {
                self.drop_types.insert(target_name.clone(), mangled.clone());
            }
            if let Some(ref ret) = func.return_type {
                self.fn_ret_types.insert(mangled, ret.clone());
            }
            self.methods
                .entry(target_name.clone())
                .or_default()
                .insert(orig_name, func.return_type.clone());
            impl_fns.push(func);
            if is_brace {
                self.skip_brace_seps();
            } else {
                self.skip_newlines();
            }
        }
        if is_brace {
            self.expect(
                TokenKind::RBrace,
                "Se esperaba '}' al cerrar 'implementar'",
                "Expected '}' to close 'impl'",
            )?;
        } else if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        if let Some(tname) = trait_name {
            let trait_methods = self.traits.get(&tname).cloned().ok_or_else(|| {
                let msg = match impl_tok.lang_at_token {
                    Lang::Spanish => format!("Rasgo/interfaz '{}' no definido", tname),
                    Lang::English => format!("Trait/interface '{}' is not defined", tname),
                };
                self.current_impl = prev_impl.clone();
                Diagnostic::new(impl_tok.span, impl_tok.lang_at_token, msg)
            })?;
            let implemented: HashSet<String> = self
                .methods
                .get(&target_name)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            for (mname, mparams, mret, mdefault, mspan, mlang) in trait_methods {
                if implemented.contains(&mname) {
                    continue;
                }
                if let Some(default_body) = mdefault {
                    let mut params = mparams;
                    if let Some(first) = params.first_mut() {
                        if first.ty.is_none() && (first.name == "propio" || first.name == "self") {
                            first.ty = Some(ZenType::Struct(target_name.clone()));
                        }
                    }
                    let mangled = format!("{}__{}", target_name, mname);
                    if mname == "drop" || mname == "destruir" {
                        self.drop_types.insert(target_name.clone(), mangled.clone());
                    }
                    self.fn_params.insert(
                        mangled.clone(),
                        params.iter().map(|p| p.name.clone()).collect(),
                    );
                    if let Some(ref ret) = mret {
                        self.fn_ret_types.insert(mangled.clone(), ret.clone());
                    }
                    self.methods
                        .entry(target_name.clone())
                        .or_default()
                        .insert(mname, mret.clone());
                    impl_fns.push(FunctionDecl {
                        name: mangled,
                        params,
                        return_type: mret,
                        body: default_body,
                        is_pub: impl_is_pub,
                        span: mspan,
                        lang: mlang,
                    });
                } else {
                    let msg = match impl_tok.lang_at_token {
                        Lang::Spanish => format!(
                            "Falta implementar el método '{}' del rasgo '{}' para '{}'",
                            mname, tname, target_name
                        ),
                        Lang::English => format!(
                            "Missing trait method '{}' from '{}' for '{}'",
                            mname, tname, target_name
                        ),
                    };
                    self.current_impl = prev_impl;
                    return Err(Diagnostic::new(impl_tok.span, impl_tok.lang_at_token, msg));
                }
            }
            self.trait_impls
                .entry(target_name.clone())
                .or_default()
                .insert(tname.clone());
            if let Some(canon) = canonical_primitive_alias(&target_name) {
                self.trait_impls
                    .entry(canon.to_string())
                    .or_default()
                    .insert(tname);
            }
        }

        self.current_impl = prev_impl;
        Ok(impl_fns)
    }
}
