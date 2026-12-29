use super::super::ast::Expr;
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::super::tokens::TokenKind;
use super::{ident_like_name, Parser};

impl Parser {
    pub(super) fn parse_call_args(&mut self) -> Result<Vec<(Option<String>, Expr)>, Diagnostic> {
        self.expect(
            TokenKind::LParen,
            "Se esperaba '(' en llamada",
            "Expected '(' in call",
        )?;
        let mut args = Vec::new();
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let named = if self.peek_next().kind == TokenKind::Colon {
                if let Some(name) = ident_like_name(&self.peek().kind, self.peek().lang_at_token) {
                    self.advance();
                    self.advance();
                    Some(name)
                } else {
                    None
                }
            } else {
                None
            };
            let expr = self.parse_expr()?;
            args.push((named, expr));
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(
            TokenKind::RParen,
            "Se esperaba ')' al cerrar llamada",
            "Expected ')' after call arguments",
        )?;
        Ok(args)
    }

    pub(super) fn resolve_call_args(
        &self,
        callee: &str,
        raw_args: Vec<(Option<String>, Expr)>,
        span: Span,
        lang: Lang,
    ) -> Result<Vec<Expr>, Diagnostic> {
        if raw_args.iter().all(|(name, _)| name.is_none()) {
            let pos_args = raw_args.into_iter().map(|(_, e)| e).collect();
            return Ok(self.apply_default_args(callee, pos_args));
        }
        let param_names = self
            .fn_params
            .get(callee)
            .or_else(|| self.struct_param_order.get(callee))
            .ok_or_else(|| {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "No se pueden usar argumentos nombrados al llamar a '{}'",
                        callee
                    ),
                    Lang::English => format!(
                        "Named arguments are not supported when calling '{}'",
                        callee
                    ),
                };
                Diagnostic::new(span, lang, msg)
            })?;
        let mut slots: Vec<Option<Expr>> = vec![None; param_names.len()];
        let mut pos_idx = 0usize;
        for (maybe_name, expr) in raw_args {
            if let Some(name) = maybe_name {
                let target_idx = param_names.iter().position(|p| p == &name).ok_or_else(|| {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("Parámetro nombrado '{}' desconocido en '{}'", name, callee)
                        }
                        Lang::English => {
                            format!("Unknown named parameter '{}' in '{}'", name, callee)
                        }
                    };
                    Diagnostic::new(expr.span(), lang, msg)
                })?;
                if slots[target_idx].is_some() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Argumento duplicado para parámetro '{}' en '{}'",
                            name, callee
                        ),
                        Lang::English => {
                            format!("Duplicate argument for parameter '{}' in '{}'", name, callee)
                        }
                    };
                    return Err(Diagnostic::new(expr.span(), lang, msg));
                }
                slots[target_idx] = Some(expr);
            } else {
                while pos_idx < slots.len() && slots[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx >= slots.len() {
                    let msg = match lang {
                        Lang::Spanish => format!("Demasiados argumentos al llamar a '{}'", callee),
                        Lang::English => format!("Too many arguments when calling '{}'", callee),
                    };
                    return Err(Diagnostic::new(expr.span(), lang, msg));
                }
                slots[pos_idx] = Some(expr);
                pos_idx += 1;
            }
        }
        if let Some(defs) = self.default_args.get(callee) {
            for (idx, slot) in slots.iter_mut().enumerate() {
                if slot.is_none() {
                    if let Some(Some(ref expr)) = defs.get(idx) {
                        *slot = Some(expr.clone());
                    }
                }
            }
        }
        let mut resolved = Vec::with_capacity(slots.len());
        for (idx, slot) in slots.into_iter().enumerate() {
            match slot {
                Some(e) => resolved.push(e),
                None => {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Falta argumento requerido '{}' al llamar a '{}'",
                            param_names[idx], callee
                        ),
                        Lang::English => format!(
                            "Missing required argument '{}' when calling '{}'",
                            param_names[idx], callee
                        ),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            }
        }
        Ok(resolved)
    }

    pub(super) fn apply_default_args(&self, callee: &str, mut args: Vec<Expr>) -> Vec<Expr> {
        if let Some(defs) = self.default_args.get(callee) {
            while args.len() < defs.len() {
                if let Some(Some(ref expr)) = defs.get(args.len()) {
                    args.push(expr.clone());
                } else {
                    break;
                }
            }
        }
        args
    }
}

pub(super) fn map_collection_method(method: &str) -> Option<&'static str> {
    match method {
        "longitud" => Some("longitud"),
        "len" => Some("len"),
        "agregar" | "agregar_elemento" => Some("agregar_elemento"),
        "push" | "list_push" => Some("list_push"),
        "sacar" | "sacar_elemento" => Some("sacar_elemento"),
        "pop" | "list_pop" => Some("list_pop"),
        "mapear" | "list_map" => Some("mapear"),
        "map" => Some("list_map"),
        "filtrar" | "list_filter" => Some("filtrar"),
        "filter" => Some("list_filter"),
        "reducir" | "list_reduce" => Some("reducir"),
        "reduce" => Some("list_reduce"),
        "cada_uno" => Some("cada_uno"),
        "for_each" => Some("for_each"),
        "contiene" | "tiene" | "map_has" => Some("contiene"),
        "contains" | "has" => Some("contains"),
        "claves" => Some("claves"),
        "keys" => Some("keys"),
        "valores" => Some("valores"),
        "values" => Some("values"),
        "eliminar" => Some("eliminar"),
        "remove" => Some("remove"),
        "obtener_o" => Some("obtener_o"),
        "get_or" => Some("get_or"),
        _ => None,
    }
}
