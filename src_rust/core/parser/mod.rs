use std::collections::{HashMap, HashSet};

use super::ast::{Expr, ExternFnDecl, FunctionDecl, ImportStmt, Program, Stmt, StructDecl, ZenType};
use super::diagnostics::{Diagnostic, FileId, Lang, MemoryMode};
use super::tokens::{Token, TokenKind};

mod assign;
mod calls;
mod closure;
mod decls_enums;
mod decls_fns;
mod decls_impl;
mod decls_types;
mod destructure;
mod expr_ops;
mod generics;
mod infer;
mod loops;
mod match_expr;
mod match_stmt;
mod primary;
mod raii;
mod stmts;
mod subst;
mod subst_vars;

use generics::{GenericEnumTemplate, GenericFnTemplate, GenericStructTemplate, TraitMethod};

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) pos: usize,
    pub(super) enums: HashMap<String, HashMap<String, i64>>,
    pub(super) data_enums: HashMap<String, HashMap<String, (i64, Vec<(String, ZenType)>)>>,
    pub(super) type_aliases: HashMap<String, ZenType>,
    pub(super) struct_fields: HashMap<String, HashMap<String, ZenType>>,
    pub(super) struct_param_order: HashMap<String, Vec<String>>,
    pub(super) methods: HashMap<String, HashMap<String, Option<ZenType>>>,
    pub(super) generic_methods: HashMap<String, HashSet<String>>,
    pub(super) traits: HashMap<String, Vec<TraitMethod>>,
    pub(super) trait_impls: HashMap<String, HashSet<String>>,
    pub(super) drop_types: HashMap<String, String>,
    generic_structs: HashMap<String, GenericStructTemplate>,
    generic_enums: HashMap<String, GenericEnumTemplate>,
    generic_fns: HashMap<String, GenericFnTemplate>,
    pub(super) active_type_params: HashSet<String>,
    pub(super) monomorphized: HashSet<String>,
    pub(super) fn_ret_types: HashMap<String, ZenType>,
    pub(super) fn_ret_enums: HashMap<String, String>,
    pub(super) fn_params: HashMap<String, Vec<String>>,
    pub(super) default_args: HashMap<String, Vec<Option<Expr>>>,
    pub(super) local_types: HashMap<String, ZenType>,
    pub(super) local_enums: HashMap<String, String>,
    pub(super) extra_structs: Vec<StructDecl>,
    pub(super) extra_functions: Vec<FunctionDecl>,
    pub(super) current_impl: Option<String>,
    pub(super) match_counter: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            enums: HashMap::new(),
            data_enums: HashMap::new(),
            type_aliases: HashMap::new(),
            struct_fields: HashMap::new(),
            struct_param_order: HashMap::new(),
            methods: HashMap::new(),
            generic_methods: HashMap::new(),
            traits: HashMap::new(),
            trait_impls: HashMap::new(),
            drop_types: HashMap::new(),
            generic_structs: HashMap::new(),
            generic_enums: HashMap::new(),
            generic_fns: HashMap::new(),
            active_type_params: HashSet::new(),
            monomorphized: HashSet::new(),
            fn_ret_types: HashMap::new(),
            fn_ret_enums: HashMap::new(),
            fn_params: HashMap::new(),
            default_args: HashMap::new(),
            local_types: HashMap::new(),
            local_enums: HashMap::new(),
            extra_structs: Vec::new(),
            extra_functions: Vec::new(),
            current_impl: None,
            match_counter: 0,
        }
    }

    pub(super) fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    pub(super) fn peek_next(&self) -> &Token {
        self.tokens
            .get(self.pos + 1)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    pub(super) fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    pub(super) fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Eof {
            self.pos += 1;
        }
        tok
    }

    pub(super) fn skip_newlines(&mut self) {
        while self.peek().kind == TokenKind::Newline {
            self.advance();
        }
    }

    pub(super) fn skip_stmt_seps(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semicolon) {
            self.advance();
        }
    }

    pub(super) fn skip_brace_seps(&mut self) {
        while matches!(
            self.peek().kind,
            TokenKind::Newline | TokenKind::Semicolon | TokenKind::Indent | TokenKind::Dedent
        ) {
            self.advance();
        }
    }

    pub(super) fn expect_block_header(
        &mut self,
        msg_es: &str,
        msg_en: &str,
    ) -> Result<bool, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::LBrace => {
                self.advance();
                Ok(true)
            }
            TokenKind::Colon => {
                self.advance();
                if self.peek().kind == TokenKind::LBrace {
                    self.advance();
                    Ok(true)
                } else {
                    Ok(false)
                }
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

    pub(super) fn expect(
        &mut self,
        expected: TokenKind,
        msg_es: &str,
        msg_en: &str,
    ) -> Result<Token, Diagnostic> {
        let tok = self.peek().clone();
        if tok.kind == expected {
            Ok(self.advance())
        } else {
            let msg = match tok.lang_at_token {
                Lang::Spanish => msg_es.to_string(),
                Lang::English => msg_en.to_string(),
            };
            Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
        }
    }

    fn parse_program(&mut self, file_id: FileId, path: String) -> Result<Program, Diagnostic> {
        let mut module_name = None;
        let mut platforms = Vec::new();
        let mut imports = Vec::new();
        let mut structs = Vec::new();
        let mut functions = Vec::new();
        let mut extern_fns: Vec<ExternFnDecl> = Vec::new();
        let mut top_stmts = Vec::new();
        let mut initial_memory = MemoryMode::Auto;

        self.skip_stmt_seps();
        while self.peek().kind != TokenKind::Eof {
            self.skip_stmt_seps();
            if self.peek().kind == TokenKind::Eof {
                break;
            }
            let vis = self.take_visibility_if_decl();
            let is_pub = vis.unwrap_or(true);
            match self.peek().kind.clone() {
                TokenKind::Fn => {
                    if let Some(f) = self.parse_function(is_pub)? {
                        functions.push(f);
                    }
                }
                TokenKind::Struct => {
                    if let Some(s) = self.parse_struct(is_pub)? {
                        structs.push(s);
                    }
                }
                TokenKind::Enum => {
                    self.parse_enum(is_pub)?;
                }
                TokenKind::Impl => {
                    functions.extend(self.parse_impl(is_pub)?);
                }
                TokenKind::Ident(ref kw)
                    if (kw == "rasgo" || kw == "interfaz" || kw == "trait")
                        && matches!(self.peek_next().kind, TokenKind::Ident(_)) =>
                {
                    self.parse_trait()?;
                }
                TokenKind::Ident(ref kw)
                    if (kw == "usar" || kw == "use")
                        && matches!(
                            self.peek_next().kind,
                            TokenKind::Ident(_) | TokenKind::StrLit(_)
                        ) =>
                {
                    let use_tok = self.advance();
                    let first_tok = self.advance();
                    let mut segments = match first_tok.kind {
                        TokenKind::Ident(s) | TokenKind::StrLit(s) => vec![s],
                        _ => unreachable!(),
                    };
                    while self.peek().kind == TokenKind::ColonColon {
                        self.advance();
                        let seg_tok = self.peek().clone();
                        match seg_tok.kind {
                            TokenKind::Ident(s) => {
                                self.advance();
                                segments.push(s);
                            }
                            TokenKind::Star => {
                                self.advance();
                                segments.push("*".to_string());
                                break;
                            }
                            _ => {
                                let msg = match use_tok.lang_at_token {
                                    Lang::Spanish => "Se esperaba nombre o '*' tras '::' en 'usar'",
                                    Lang::English => "Expected name or '*' after '::' in 'use'",
                                };
                                return Err(Diagnostic::new(
                                    seg_tok.span,
                                    use_tok.lang_at_token,
                                    msg,
                                ));
                            }
                        }
                    }
                    let module_name = segments[0].clone();
                    imports.push(ImportStmt {
                        module_or_path: module_name,
                        span: first_tok.span,
                    });
                }
                TokenKind::Ident(ref kw)
                    if (kw == "tipo" || kw == "type")
                        && matches!(self.peek_next().kind, TokenKind::Ident(_)) =>
                {
                    let kw_tok = self.advance();
                    let alias_tok = self.advance();
                    let alias_name = match alias_tok.kind {
                        TokenKind::Ident(n) => n,
                        _ => unreachable!(),
                    };
                    self.expect(
                        TokenKind::Eq,
                        "Se esperaba '=' en alias de tipo",
                        "Expected '=' in type alias",
                    )?;
                    let target_ty = self.parse_type_name()?;
                    if target_ty == ZenType::Struct(alias_name.clone()) {
                        let msg = match kw_tok.lang_at_token {
                            Lang::Spanish => "Alias de tipo autorreferencial inválido",
                            Lang::English => "Invalid self-referential type alias",
                        };
                        return Err(Diagnostic::new(alias_tok.span, kw_tok.lang_at_token, msg));
                    }
                    self.type_aliases.insert(alias_name, target_ty);
                }
                TokenKind::Import => {
                    let tok = self.advance();
                    match self.peek().kind.clone() {
                        TokenKind::StrLit(s) | TokenKind::Ident(s) => {
                            let s_tok = self.advance();
                            imports.push(ImportStmt {
                                module_or_path: s,
                                span: s_tok.span,
                            });
                        }
                        _ => {
                            let msg = match tok.lang_at_token {
                                Lang::Spanish => {
                                    "Se esperaba nombre de módulo o archivo tras 'importar'"
                                }
                                Lang::English => "Expected module or file name after 'import'",
                            };
                            return Err(Diagnostic::new(self.peek().span, tok.lang_at_token, msg));
                        }
                    }
                }
                TokenKind::Ident(ref kw)
                    if (kw == "externo" || kw == "extern")
                        && (matches!(self.peek_next().kind, TokenKind::Fn)
                            || matches!(
                                &self.peek_next().kind,
                                TokenKind::Ident(n) if n == "fn" || n == "funcion" || n == "función"
                            )
                            || (matches!(self.peek_next().kind, TokenKind::StrLit(_))
                                && (matches!(self.peek_at(2).kind, TokenKind::Fn)
                                    || matches!(
                                        &self.peek_at(2).kind,
                                        TokenKind::Ident(n)
                                            if n == "fn" || n == "funcion" || n == "función"
                                    )))) =>
                {
                    extern_fns.push(self.parse_extern_fn(is_pub)?);
                }
                TokenKind::Ident(ref kw)
                    if kw == "extern" && matches!(self.peek_next().kind, TokenKind::StrLit(_)) =>
                {
                    self.advance();
                    if let TokenKind::StrLit(s) = self.peek().kind.clone() {
                        let s_tok = self.advance();
                        imports.push(ImportStmt {
                            module_or_path: s,
                            span: s_tok.span,
                        });
                    }
                }
                TokenKind::DirRegister => {
                    let stmt = self.parse_stmt()?;
                    if let Stmt::RegisterDirective { ref name, .. } = stmt {
                        module_name = Some(name.clone());
                    }
                    top_stmts.push(stmt);
                }
                TokenKind::DirPlatform => {
                    let stmt = self.parse_stmt()?;
                    if let Stmt::PlatformDirective {
                        platforms: ref ps, ..
                    } = stmt
                    {
                        platforms.extend(ps.clone());
                    }
                    top_stmts.push(stmt);
                }
                TokenKind::DirMemory => {
                    let stmt = self.parse_stmt()?;
                    if let Stmt::MemorySwitch { mode, .. } = stmt {
                        if top_stmts.is_empty() {
                            initial_memory = mode;
                        }
                    }
                    top_stmts.push(stmt);
                }
                TokenKind::Match => {
                    top_stmts.extend(self.parse_match_stmts()?);
                }
                TokenKind::For => {
                    top_stmts.extend(self.parse_for_stmts()?);
                }
                TokenKind::Let | TokenKind::Const if self.is_tuple_destructure_at(1) => {
                    let kw_tok = self.advance();
                    top_stmts.extend(self.parse_destructure_stmts(kw_tok.lang_at_token)?);
                }
                TokenKind::LParen if self.is_tuple_destructure_at(0) => {
                    let lang = self.peek().lang_at_token;
                    top_stmts.extend(self.parse_destructure_stmts(lang)?);
                }
                TokenKind::Ident(ref kw)
                    if (kw == "hacer" || kw == "do")
                        && matches!(
                            self.peek_next().kind,
                            TokenKind::Colon | TokenKind::LBrace
                        ) =>
                {
                    top_stmts.extend(self.parse_do_while_stmts()?);
                }
                _ => {
                    top_stmts.push(self.parse_stmt()?);
                }
            }
            self.skip_stmt_seps();
        }

        structs.extend(std::mem::take(&mut self.extra_structs));
        functions.extend(std::mem::take(&mut self.extra_functions));
        raii::insert_drop_calls(&mut functions, &self.drop_types);

        Ok(Program {
            file_id,
            path,
            module_name,
            platforms,
            imports,
            structs,
            functions,
            extern_fns,
            top_stmts,
            initial_memory,
        })
    }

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

pub fn parse(file_id: FileId, path: String, tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    let mut parser = Parser::new(tokens);
    parser.parse_program(file_id, path)
}
