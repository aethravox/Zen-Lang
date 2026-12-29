use super::super::diagnostics::Lang;
use super::super::tokens::TokenKind;
use super::Parser;

impl Parser {
    fn visibility_value(kw: &str) -> Option<bool> {
        match kw {
            "pub" | "publico" | "public" => Some(true),
            "priv" | "privado" | "private" => Some(false),
            _ => None,
        }
    }

    pub(super) fn take_visibility_if_decl(&mut self) -> Option<bool> {
        let vis = match self.peek().kind {
            TokenKind::Ident(ref kw) => Self::visibility_value(kw)?,
            _ => return None,
        };
        let next = &self.peek_next().kind;
        let is_decl = matches!(
            next,
            TokenKind::Fn
                | TokenKind::Struct
                | TokenKind::Enum
                | TokenKind::Impl
                | TokenKind::Const
        ) || matches!(
            next,
            TokenKind::Ident(ref nkw)
                if matches!(
                    nkw.as_str(),
                    "rasgo" | "interfaz" | "trait" | "tipo" | "type" | "externo" | "extern"
                )
        );
        if is_decl {
            self.advance();
            Some(vis)
        } else {
            None
        }
    }

    pub(super) fn take_visibility_in_struct(&mut self) -> Option<bool> {
        let vis = match self.peek().kind {
            TokenKind::Ident(ref kw) => Self::visibility_value(kw)?,
            _ => return None,
        };
        if matches!(self.peek_next().kind, TokenKind::Ident(_)) {
            self.advance();
            Some(vis)
        } else {
            None
        }
    }
}

pub(super) fn ident_like_name(kind: &TokenKind, lang: Lang) -> Option<String> {
    match kind {
        TokenKind::Ident(n) => Some(n.clone()),
        TokenKind::And if lang == Lang::Spanish => Some("y".to_string()),
        TokenKind::Or if lang == Lang::Spanish => Some("o".to_string()),
        TokenKind::In => Some(if lang == Lang::Spanish { "en" } else { "in" }.to_string()),
        TokenKind::DirPlatform => {
            Some(if lang == Lang::Spanish { "plataforma" } else { "platform" }.to_string())
        }
        TokenKind::DirMemory => {
            Some(if lang == Lang::Spanish { "memoria" } else { "memory" }.to_string())
        }
        TokenKind::DirLang => {
            Some(if lang == Lang::Spanish { "lenguaje" } else { "language" }.to_string())
        }
        TokenKind::DirRegister => {
            Some(if lang == Lang::Spanish { "registrar" } else { "register" }.to_string())
        }
        _ => None,
    }
}
