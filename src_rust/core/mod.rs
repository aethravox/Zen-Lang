use std::collections::{HashMap, HashSet};
use std::fmt;

pub mod translate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Spanish,
    English,
}

impl Lang {
    pub fn from_directive(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "español" | "espanol" | "es" | "spanish" => Some(Lang::Spanish),
            "inglés" | "ingles" | "en" | "english" => Some(Lang::English),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Lang::Spanish => "español",
            Lang::English => "english",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryMode {
    Auto,
    Manual,
}

impl MemoryMode {
    pub fn from_directive(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "auto" | "automatica" | "automática" | "automatic" => Some(MemoryMode::Auto),
            "manual" => Some(MemoryMode::Manual),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub file_id: FileId,
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

impl Span {
    pub fn dummy() -> Self {
        Self {
            file_id: FileId(0),
            line: 1,
            col: 1,
            len: 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub id: FileId,
    pub path: String,
    pub source: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self { files: Vec::new() }
    }

    pub fn add_file(&mut self, path: impl Into<String>, source: impl Into<String>) -> FileId {
        let id = FileId(self.files.len());
        let src = source.into();
        let lines = src.lines().map(|l| l.to_string()).collect();
        self.files.push(SourceFile {
            id,
            path: path.into(),
            source: src,
            lines,
        });
        id
    }

    pub fn get(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.0)
    }

    pub fn format_diagnostic(&self, diag: &Diagnostic) -> String {
        let file = match self.get(diag.span.file_id) {
            Some(f) => f,
            None => {
                return format!("[Error] {}", diag.message);
            }
        };
        let header = match diag.lang {
            Lang::Spanish => format!(
                "Error en {}:{}:{}: {}",
                file.path, diag.span.line, diag.span.col, diag.message
            ),
            Lang::English => format!(
                "Error in {}:{}:{}: {}",
                file.path, diag.span.line, diag.span.col, diag.message
            ),
        };
        let line_text = file
            .lines
            .get(diag.span.line.saturating_sub(1))
            .map(|s| s.as_str())
            .unwrap_or("");
        let line_num_str = diag.span.line.to_string();
        let pad = " ".repeat(line_num_str.len());
        let caret_offset = diag.span.col.saturating_sub(1);
        let carets = "^".repeat(diag.span.len.max(1));
        format!(
            "{}\n {} |\n {} | {}\n {} | {}{}",
            header,
            pad,
            line_num_str,
            line_text,
            pad,
            " ".repeat(caret_offset),
            carets
        )
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub span: Span,
    pub lang: Lang,
    pub message: String,
}

impl Diagnostic {
    pub fn new(span: Span, lang: Lang, message: impl Into<String>) -> Self {
        Self {
            span,
            lang,
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "file#{} {}:{}: {}",
            self.span.file_id.0, self.span.line, self.span.col, self.message
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Directives (always recognized regardless of active language)
    DirLang,     // Lenguaje | Language
    DirPlatform, // Plataforma | Platform
    DirMemory,   // Memoria | Memory
    DirRegister, // Registrar | Register

    // Keywords (language-normalized)
    Fn,       // funcion | fn | function
    Struct,   // estructura | struct
    If,       // si | if
    Else,     // sino | else
    While,    // mientras | while
    For,      // para | for
    In,       // en | in
    Return,   // retornar | return
    Print,    // mostrar | print
    Import,   // importar | import
    True,     // verdadero | true
    False,    // falso | false
    And,      // y | and
    Or,       // o | or
    Not,      // no | not
    Let,      // sea | let
    Manual,   // manual
    Alloc,    // reservar | alloc
    Free,     // liberar | free
    Break,    // romper | detener | break
    Continue, // continuar | seguir | continue
    End,      // fin | end

    // Literals & Identifiers
    Ident(String),
    IntLit(i64),
    FloatLit(f64),
    StrLit(String),

    // Punctuation & Operators
    Colon,
    Comma,
    Dot,
    DotDot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Arrow,

    // Layout
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub lang_at_token: Lang,
}

#[derive(Debug, Clone, Default)]
pub struct LexStats {
    pub spanish_tokens: usize,
    pub english_tokens: usize,
    pub language_switches: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub code_lines: usize,
}

pub fn lex(file_id: FileId, source: &str) -> Result<(Vec<Token>, LexStats), Diagnostic> {
    let mut tokens = Vec::new();
    let mut stats = LexStats::default();
    let mut active_lang = Lang::Spanish;
    let mut indent_stack: Vec<usize> = vec![0];

    let raw_lines: Vec<&str> = source.split('\n').collect();
    for (idx, raw_line) in raw_lines.iter().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim_end_matches('\r');

        let mut indent = 0usize;
        let mut byte_idx = 0usize;
        for ch in line.chars() {
            match ch {
                ' ' => {
                    indent += 1;
                    byte_idx += 1;
                }
                '\t' => {
                    indent += 4;
                    byte_idx += 1;
                }
                _ => break,
            }
        }

        let trimmed = line[byte_idx..].trim();
        if trimmed.is_empty() {
            stats.blank_lines += 1;
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with("//") {
            stats.comment_lines += 1;
            continue;
        }

        stats.code_lines += 1;

        let top_indent = *indent_stack.last().unwrap_or(&0);
        if indent > top_indent {
            indent_stack.push(indent);
            tokens.push(Token {
                kind: TokenKind::Indent,
                span: Span {
                    file_id,
                    line: line_no,
                    col: 1,
                    len: indent.max(1),
                },
                lang_at_token: active_lang,
            });
        } else if indent < top_indent {
            while let Some(&top) = indent_stack.last() {
                if indent < top {
                    indent_stack.pop();
                    tokens.push(Token {
                        kind: TokenKind::Dedent,
                        span: Span {
                            file_id,
                            line: line_no,
                            col: 1,
                            len: 1,
                        },
                        lang_at_token: active_lang,
                    });
                } else {
                    break;
                }
            }
            if *indent_stack.last().unwrap_or(&0) != indent {
                let msg = match active_lang {
                    Lang::Spanish => format!(
                        "Indentación inconsistente (se esperaba {} espacios, se encontraron {})",
                        indent_stack.last().unwrap_or(&0),
                        indent
                    ),
                    Lang::English => format!(
                        "Inconsistent indentation (expected {} spaces, found {})",
                        indent_stack.last().unwrap_or(&0),
                        indent
                    ),
                };
                return Err(Diagnostic::new(
                    Span {
                        file_id,
                        line: line_no,
                        col: 1,
                        len: indent.max(1),
                    },
                    active_lang,
                    msg,
                ));
            }
        }

        let chars: Vec<char> = line.chars().collect();
        let mut pos = byte_idx_to_char_idx(line, byte_idx);
        let mut line_tokens: Vec<Token> = Vec::new();

        while pos < chars.len() {
            let ch = chars[pos];
            if ch == ' ' || ch == '\t' {
                pos += 1;
                continue;
            }
            if ch == '#' || (ch == '/' && pos + 1 < chars.len() && chars[pos + 1] == '/') {
                break;
            }

            let col = pos + 1;

            if ch == '"' || ch == '\'' {
                let quote = ch;
                pos += 1;
                let mut val = String::new();
                let mut closed = false;
                while pos < chars.len() {
                    let c = chars[pos];
                    if c == '\\' && pos + 1 < chars.len() {
                        let next = chars[pos + 1];
                        match next {
                            'n' => val.push('\n'),
                            't' => val.push('\t'),
                            '\\' => val.push('\\'),
                            '"' => val.push('"'),
                            '\'' => val.push('\''),
                            other => val.push(other),
                        }
                        pos += 2;
                        continue;
                    }
                    if c == quote {
                        closed = true;
                        pos += 1;
                        break;
                    }
                    val.push(c);
                    pos += 1;
                }
                if !closed {
                    let msg = match active_lang {
                        Lang::Spanish => "Cadena de texto sin cerrar".to_string(),
                        Lang::English => "Unterminated string literal".to_string(),
                    };
                    return Err(Diagnostic::new(
                        Span {
                            file_id,
                            line: line_no,
                            col,
                            len: chars.len() - col + 1,
                        },
                        active_lang,
                        msg,
                    ));
                }
                line_tokens.push(Token {
                    kind: TokenKind::StrLit(val),
                    span: Span {
                        file_id,
                        line: line_no,
                        col,
                        len: (pos + 1).saturating_sub(col).max(1),
                    },
                    lang_at_token: active_lang,
                });
                continue;
            }

            if ch.is_ascii_digit() {
                let start = pos;
                let mut is_float = false;
                while pos < chars.len() && (chars[pos].is_ascii_digit() || chars[pos] == '_') {
                    pos += 1;
                }
                if pos + 1 < chars.len() && chars[pos] == '.' && chars[pos + 1].is_ascii_digit() {
                    is_float = true;
                    pos += 1;
                    while pos < chars.len() && (chars[pos].is_ascii_digit() || chars[pos] == '_') {
                        pos += 1;
                    }
                }
                let raw: String = chars[start..pos].iter().filter(|&&c| c != '_').collect();
                let len = pos - start;
                let kind = if is_float {
                    let num = raw.parse::<f64>().map_err(|_| {
                        Diagnostic::new(
                            Span {
                                file_id,
                                line: line_no,
                                col,
                                len,
                            },
                            active_lang,
                            "Número decimal inválido",
                        )
                    })?;
                    TokenKind::FloatLit(num)
                } else {
                    let num = raw.parse::<i64>().map_err(|_| {
                        Diagnostic::new(
                            Span {
                                file_id,
                                line: line_no,
                                col,
                                len,
                            },
                            active_lang,
                            "Número entero inválido",
                        )
                    })?;
                    TokenKind::IntLit(num)
                };
                line_tokens.push(Token {
                    kind,
                    span: Span {
                        file_id,
                        line: line_no,
                        col,
                        len,
                    },
                    lang_at_token: active_lang,
                });
                continue;
            }

            if is_ident_start(ch) {
                let start = pos;
                while pos < chars.len() && is_ident_continue(chars[pos]) {
                    pos += 1;
                }
                let word: String = chars[start..pos].iter().collect();
                let len = pos - start;
                let span = Span {
                    file_id,
                    line: line_no,
                    col,
                    len,
                };

                let kind = match word.as_str() {
                    "Lenguaje" | "lenguaje" | "Language" | "language" => TokenKind::DirLang,
                    "Plataforma" | "plataforma" | "Platform" | "platform" => TokenKind::DirPlatform,
                    "Memoria" | "memoria" | "Memory" | "memory" => TokenKind::DirMemory,
                    "Registrar" | "registrar" | "Register" | "register" => TokenKind::DirRegister,
                    _ => classify_keyword(&word, active_lang),
                };

                match active_lang {
                    Lang::Spanish => stats.spanish_tokens += 1,
                    Lang::English => stats.english_tokens += 1,
                }

                line_tokens.push(Token {
                    kind,
                    span,
                    lang_at_token: active_lang,
                });
                continue;
            }

            let next = chars.get(pos + 1).copied();
            let two_char = match (ch, next) {
                ('=', Some('=')) => Some(TokenKind::EqEq),
                ('!', Some('=')) => Some(TokenKind::NotEq),
                ('<', Some('=')) => Some(TokenKind::LtEq),
                ('>', Some('=')) => Some(TokenKind::GtEq),
                ('-', Some('>')) => Some(TokenKind::Arrow),
                ('.', Some('.')) => Some(TokenKind::DotDot),
                _ => None,
            };
            if let Some(kind) = two_char {
                line_tokens.push(Token {
                    kind,
                    span: Span {
                        file_id,
                        line: line_no,
                        col,
                        len: 2,
                    },
                    lang_at_token: active_lang,
                });
                pos += 2;
                continue;
            }

            let single = match ch {
                ':' => Some(TokenKind::Colon),
                ',' => Some(TokenKind::Comma),
                '.' => Some(TokenKind::Dot),
                '(' => Some(TokenKind::LParen),
                ')' => Some(TokenKind::RParen),
                '[' => Some(TokenKind::LBracket),
                ']' => Some(TokenKind::RBracket),
                '+' => Some(TokenKind::Plus),
                '-' => Some(TokenKind::Minus),
                '*' => Some(TokenKind::Star),
                '/' => Some(TokenKind::Slash),
                '%' => Some(TokenKind::Percent),
                '=' => Some(TokenKind::Eq),
                '<' => Some(TokenKind::Lt),
                '>' => Some(TokenKind::Gt),
                _ => None,
            };
            if let Some(kind) = single {
                line_tokens.push(Token {
                    kind,
                    span: Span {
                        file_id,
                        line: line_no,
                        col,
                        len: 1,
                    },
                    lang_at_token: active_lang,
                });
                pos += 1;
                continue;
            }

            let msg = match active_lang {
                Lang::Spanish => format!("Carácter inesperado '{}'", ch),
                Lang::English => format!("Unexpected character '{}'", ch),
            };
            return Err(Diagnostic::new(
                Span {
                    file_id,
                    line: line_no,
                    col,
                    len: 1,
                },
                active_lang,
                msg,
            ));
        }

        if line_tokens.len() >= 2 && line_tokens[0].kind == TokenKind::DirLang {
            if let TokenKind::StrLit(ref lang_str) = line_tokens[1].kind {
                if let Some(new_lang) = Lang::from_directive(lang_str) {
                    if new_lang != active_lang {
                        stats.language_switches += 1;
                    }
                    active_lang = new_lang;
                } else {
                    let msg = match active_lang {
                        Lang::Spanish => format!(
                            "Idioma '{}' no reconocido (usa \"español\" o \"english\")",
                            lang_str
                        ),
                        Lang::English => format!(
                            "Unknown language '{}' (use \"español\" or \"english\")",
                            lang_str
                        ),
                    };
                    return Err(Diagnostic::new(line_tokens[1].span, active_lang, msg));
                }
            }
        }

        if !line_tokens.is_empty() {
            tokens.extend(line_tokens);
            tokens.push(Token {
                kind: TokenKind::Newline,
                span: Span {
                    file_id,
                    line: line_no,
                    col: chars.len().max(1),
                    len: 1,
                },
                lang_at_token: active_lang,
            });
        }
    }

    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(Token {
            kind: TokenKind::Dedent,
            span: Span {
                file_id,
                line: raw_lines.len().max(1),
                col: 1,
                len: 1,
            },
            lang_at_token: active_lang,
        });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            file_id,
            line: raw_lines.len().max(1),
            col: 1,
            len: 1,
        },
        lang_at_token: active_lang,
    });

    Ok((tokens, stats))
}

fn byte_idx_to_char_idx(s: &str, byte_idx: usize) -> usize {
    s[..byte_idx].chars().count()
}

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

pub(crate) fn classify_keyword(word: &str, lang: Lang) -> TokenKind {
    match lang {
        Lang::Spanish => match word {
            "funcion" | "función" => TokenKind::Fn,
            "estructura" => TokenKind::Struct,
            "si" => TokenKind::If,
            "sino" => TokenKind::Else,
            "mientras" => TokenKind::While,
            "para" => TokenKind::For,
            "en" => TokenKind::In,
            "retornar" | "devolver" => TokenKind::Return,
            "mostrar" | "imprimir" => TokenKind::Print,
            "importar" | "incluye" | "incluir" => TokenKind::Import,
            "verdadero" => TokenKind::True,
            "falso" => TokenKind::False,
            "y" => TokenKind::And,
            "o" => TokenKind::Or,
            "no" => TokenKind::Not,
            "sea" => TokenKind::Let,
            "manual" => TokenKind::Manual,
            "reservar" => TokenKind::Alloc,
            "liberar" => TokenKind::Free,
            "romper" | "detener" => TokenKind::Break,
            "continuar" | "seguir" => TokenKind::Continue,
            "fin" => TokenKind::End,
            _ => TokenKind::Ident(word.to_string()),
        },
        Lang::English => match word {
            "fn" | "function" | "def" => TokenKind::Fn,
            "struct" => TokenKind::Struct,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "return" => TokenKind::Return,
            "print" => TokenKind::Print,
            "import" | "include" => TokenKind::Import,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "let" => TokenKind::Let,
            "manual" => TokenKind::Manual,
            "alloc" => TokenKind::Alloc,
            "free" => TokenKind::Free,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "end" => TokenKind::End,
            _ => TokenKind::Ident(word.to_string()),
        },
    }
}

// ============================================================================
// AST & Type System
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZenType {
    Int,
    Float,
    Bool,
    Str,
    Ptr,
    List,
    Struct(String),
    Void,
    Unknown,
}

impl ZenType {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "int" | "i64" | "entero" => Some(ZenType::Int),
            "float" | "f64" | "decimal" => Some(ZenType::Float),
            "bool" | "booleano" => Some(ZenType::Bool),
            "str" | "texto" | "string" => Some(ZenType::Str),
            "ptr" | "puntero" => Some(ZenType::Ptr),
            "lista" | "list" => Some(ZenType::List),
            "void" | "vacio" | "vacío" => Some(ZenType::Void),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub file_id: FileId,
    pub path: String,
    pub module_name: Option<String>,
    pub platforms: Vec<String>,
    pub imports: Vec<ImportStmt>,
    pub structs: Vec<StructDecl>,
    pub functions: Vec<FunctionDecl>,
    pub top_stmts: Vec<Stmt>,
    pub initial_memory: MemoryMode,
}

#[derive(Debug, Clone)]
pub struct ImportStmt {
    pub module_or_path: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Option<ZenType>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<Param>,
    pub span: Span,
    pub lang: Lang,
}

#[derive(Debug, Clone)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<ZenType>,
    pub body: Vec<Stmt>,
    pub span: Span,
    pub lang: Lang,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    LanguageSwitch {
        lang: Lang,
        span: Span,
    },
    MemorySwitch {
        mode: MemoryMode,
        span: Span,
    },
    PlatformDirective {
        platforms: Vec<String>,
        span: Span,
    },
    RegisterDirective {
        name: String,
        span: Span,
    },
    ManualBlock {
        body: Vec<Stmt>,
        span: Span,
    },
    Assign {
        name: String,
        ty: Option<ZenType>,
        value: Expr,
        span: Span,
        lang: Lang,
    },
    IndexAssign {
        target: Expr,
        index: Expr,
        value: Expr,
        span: Span,
        lang: Lang,
    },
    FieldAssign {
        target: Expr,
        field: String,
        value: Expr,
        span: Span,
        lang: Lang,
    },
    Print {
        value: Expr,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
        lang: Lang,
    },
    Break {
        span: Span,
        lang: Lang,
    },
    Continue {
        span: Span,
        lang: Lang,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
        span: Span,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    ForRange {
        var: String,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Free {
        target: Expr,
        span: Span,
        lang: Lang,
    },
    ExprStmt {
        expr: Expr,
        span: Span,
    },
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::LanguageSwitch { span, .. }
            | Stmt::MemorySwitch { span, .. }
            | Stmt::PlatformDirective { span, .. }
            | Stmt::RegisterDirective { span, .. }
            | Stmt::ManualBlock { span, .. }
            | Stmt::Assign { span, .. }
            | Stmt::IndexAssign { span, .. }
            | Stmt::FieldAssign { span, .. }
            | Stmt::Print { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::Break { span, .. }
            | Stmt::Continue { span, .. }
            | Stmt::If { span, .. }
            | Stmt::While { span, .. }
            | Stmt::ForRange { span, .. }
            | Stmt::Free { span, .. }
            | Stmt::ExprStmt { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, Span),
    Float(f64, Span),
    Bool(bool, Span),
    Str(String, Span),
    Var(String, Span),
    ListLit(Vec<Expr>, Span),
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    FieldAccess {
        target: Box<Expr>,
        field: String,
        span: Span,
        lang: Lang,
    },
    Alloc {
        size: Box<Expr>,
        span: Span,
        lang: Lang,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
        span: Span,
        lang: Lang,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Int(_, s)
            | Expr::Float(_, s)
            | Expr::Bool(_, s)
            | Expr::Str(_, s)
            | Expr::Var(_, s)
            | Expr::ListLit(_, s) => *s,
            Expr::Index { span, .. }
            | Expr::FieldAccess { span, .. }
            | Expr::Alloc { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Call { span, .. } => *span,
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_next(&self) -> &Token {
        self.tokens
            .get(self.pos + 1)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Eof {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while self.peek().kind == TokenKind::Newline {
            self.advance();
        }
    }

    fn expect(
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
        let mut top_stmts = Vec::new();
        let mut initial_memory = MemoryMode::Auto;

        self.skip_newlines();
        while self.peek().kind != TokenKind::Eof {
            match self.peek().kind.clone() {
                TokenKind::Fn => {
                    functions.push(self.parse_function()?);
                }
                TokenKind::Struct => {
                    structs.push(self.parse_struct()?);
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
                _ => {
                    top_stmts.push(self.parse_stmt()?);
                }
            }
            self.skip_newlines();
        }

        Ok(Program {
            file_id,
            path,
            module_name,
            platforms,
            imports,
            structs,
            functions,
            top_stmts,
            initial_memory,
        })
    }

    fn parse_struct(&mut self) -> Result<StructDecl, Diagnostic> {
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

        self.expect(
            TokenKind::Colon,
            "Se esperaba ':' después del nombre de la estructura",
            "Expected ':' after struct name",
        )?;
        self.skip_newlines();
        self.expect(
            TokenKind::Indent,
            "Se esperaba bloque indentado de campos en la estructura",
            "Expected indented field block in struct",
        )?;

        let mut fields = Vec::new();
        while self.peek().kind != TokenKind::Dedent && self.peek().kind != TokenKind::Eof {
            self.skip_newlines();
            if self.peek().kind == TokenKind::Dedent || self.peek().kind == TokenKind::Eof {
                break;
            }
            if self.peek().kind == TokenKind::End {
                self.advance();
                self.skip_newlines();
                continue;
            }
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
            fields.push(Param {
                name: f_name,
                ty: f_ty,
                span: f_tok.span,
            });
            self.skip_newlines();
        }
        if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }

        Ok(StructDecl {
            name,
            fields,
            span: st_tok.span,
            lang: st_tok.lang_at_token,
        })
    }

    fn parse_function(&mut self) -> Result<FunctionDecl, Diagnostic> {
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

        self.expect(
            TokenKind::LParen,
            "Se esperaba '(' después del nombre de la función",
            "Expected '(' after function name",
        )?;

        let mut params = Vec::new();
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
            if self.peek().kind == TokenKind::Colon {
                self.advance();
                p_ty = Some(self.parse_type_name()?);
            }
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

        let mut return_type = None;
        if self.peek().kind == TokenKind::Arrow {
            self.advance();
            return_type = Some(self.parse_type_name()?);
        }

        self.expect(
            TokenKind::Colon,
            "Se esperaba ':' antes del cuerpo de la función",
            "Expected ':' before function body",
        )?;

        let body = self.parse_block()?;
        Ok(FunctionDecl {
            name,
            params,
            return_type,
            body,
            span: fn_tok.span,
            lang: fn_tok.lang_at_token,
        })
    }

    fn parse_type_name(&mut self) -> Result<ZenType, Diagnostic> {
        let tok = self.peek().clone();
        if let TokenKind::Ident(ref n) = tok.kind {
            if let Some(ty) = ZenType::from_name(n) {
                self.advance();
                return Ok(ty);
            }
            self.advance();
            return Ok(ZenType::Struct(n.clone()));
        }
        let msg = match tok.lang_at_token {
            Lang::Spanish => {
                "Tipo de dato no válido (usa entero, decimal, booleano, texto, lista, puntero)"
            }
            Lang::English => "Invalid type name (use int, float, bool, str, list, ptr)",
        };
        Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        self.skip_newlines();
        self.expect(
            TokenKind::Indent,
            "Se esperaba bloque indentado",
            "Expected indented block",
        )?;
        let mut stmts = Vec::new();
        while self.peek().kind != TokenKind::Dedent && self.peek().kind != TokenKind::Eof {
            self.skip_newlines();
            if self.peek().kind == TokenKind::Dedent || self.peek().kind == TokenKind::Eof {
                break;
            }
            if self.peek().kind == TokenKind::End {
                self.advance();
                self.skip_newlines();
                continue;
            }
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::DirLang => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let lang = Lang::from_directive(s).ok_or_else(|| {
                        Diagnostic::new(arg.span, tok.lang_at_token, "Idioma inválido")
                    })?;
                    Ok(Stmt::LanguageSwitch {
                        lang,
                        span: tok.span,
                    })
                } else {
                    Err(Diagnostic::new(
                        arg.span,
                        tok.lang_at_token,
                        "Se esperaba \"español\" o \"english\"",
                    ))
                }
            }
            TokenKind::DirPlatform => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let platforms = s
                        .split(',')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    Ok(Stmt::PlatformDirective {
                        platforms,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba lista de plataformas entre comillas, ej: \"Linux, Windows, Android\"",
                        Lang::English => "Expected quoted platform list, e.g.: \"Linux, Windows, Android\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::DirRegister => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let trimmed = s.trim().to_string();
                    if trimmed.is_empty() {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => "El nombre registrado no puede estar vacío",
                            Lang::English => "Registered module name cannot be empty",
                        };
                        return Err(Diagnostic::new(arg.span, tok.lang_at_token, msg));
                    }
                    Ok(Stmt::RegisterDirective {
                        name: trimmed,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba nombre de módulo entre comillas tras 'Registrar', ej: \"db/postgres\"",
                        Lang::English => "Expected quoted module name after 'Register', e.g.: \"db/postgres\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::DirMemory => {
                self.advance();
                let arg = self.peek().clone();
                if let TokenKind::StrLit(ref s) = arg.kind {
                    self.advance();
                    let mode = MemoryMode::from_directive(s).ok_or_else(|| {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => "Modo de memoria inválido (usa \"auto\" o \"manual\")",
                            Lang::English => "Invalid memory mode (use \"auto\" or \"manual\")",
                        };
                        Diagnostic::new(arg.span, tok.lang_at_token, msg)
                    })?;
                    Ok(Stmt::MemorySwitch {
                        mode,
                        span: tok.span,
                    })
                } else {
                    let msg = match tok.lang_at_token {
                        Lang::Spanish => "Se esperaba \"auto\" o \"manual\"",
                        Lang::English => "Expected \"auto\" or \"manual\"",
                    };
                    Err(Diagnostic::new(arg.span, tok.lang_at_token, msg))
                }
            }
            TokenKind::Manual => {
                self.advance();
                self.expect(
                    TokenKind::Colon,
                    "Se esperaba ':' después de 'manual'",
                    "Expected ':' after 'manual'",
                )?;
                let body = self.parse_block()?;
                Ok(Stmt::ManualBlock {
                    body,
                    span: tok.span,
                })
            }
            TokenKind::Print => {
                self.advance();
                let value = self.parse_expr()?;
                Ok(Stmt::Print {
                    value,
                    span: tok.span,
                })
            }
            TokenKind::Return => {
                self.advance();
                let value = if matches!(
                    self.peek().kind,
                    TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                Ok(Stmt::Return {
                    value,
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Free => {
                self.advance();
                let has_paren = self.peek().kind == TokenKind::LParen;
                if has_paren {
                    self.advance();
                }
                let target = self.parse_expr()?;
                if has_paren {
                    self.expect(TokenKind::RParen, "Se esperaba ')'", "Expected ')'")?;
                }
                Ok(Stmt::Free {
                    target,
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Break => {
                self.advance();
                Ok(Stmt::Break {
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Continue => {
                self.advance();
                Ok(Stmt::Continue {
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                self.expect(
                    TokenKind::Colon,
                    "Se esperaba ':' tras condición 'mientras'",
                    "Expected ':' after 'while' condition",
                )?;
                let body = self.parse_block()?;
                Ok(Stmt::While {
                    cond,
                    body,
                    span: tok.span,
                })
            }
            TokenKind::For => {
                self.advance();
                let v_tok = self.peek().clone();
                let var = match v_tok.kind {
                    TokenKind::Ident(ref n) => {
                        self.advance();
                        n.clone()
                    }
                    _ => {
                        let msg = match tok.lang_at_token {
                            Lang::Spanish => "Se esperaba variable en bucle 'para'",
                            Lang::English => "Expected loop variable in 'for'",
                        };
                        return Err(Diagnostic::new(v_tok.span, tok.lang_at_token, msg));
                    }
                };
                self.expect(
                    TokenKind::In,
                    "Se esperaba 'en' tras la variable de 'para'",
                    "Expected 'in' after 'for' variable",
                )?;
                let start = self.parse_expr()?;
                self.expect(
                    TokenKind::DotDot,
                    "Se esperaba '..' para el rango (ej: 0..5)",
                    "Expected '..' for range (e.g. 0..5)",
                )?;
                let end = self.parse_expr()?;
                self.expect(
                    TokenKind::Colon,
                    "Se esperaba ':' tras rango 'para'",
                    "Expected ':' after 'for' range",
                )?;
                let body = self.parse_block()?;
                Ok(Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                    span: tok.span,
                })
            }
            TokenKind::Let => {
                self.advance();
                self.parse_assign_after_optional_let(tok.lang_at_token)
            }
            TokenKind::Ident(_) => {
                let next_kind = self.peek_next().kind.clone();
                if next_kind == TokenKind::Eq || next_kind == TokenKind::Colon {
                    self.parse_assign_after_optional_let(tok.lang_at_token)
                } else {
                    self.parse_expr_or_place_assign(tok.lang_at_token)
                }
            }
            _ => self.parse_expr_or_place_assign(tok.lang_at_token),
        }
    }

    fn parse_if_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.advance();
        let cond = self.parse_expr()?;
        self.expect(
            TokenKind::Colon,
            "Se esperaba ':' tras condición 'si'",
            "Expected ':' after 'if' condition",
        )?;
        let then_body = self.parse_block()?;
        self.skip_newlines();
        let else_body = if self.peek().kind == TokenKind::Else {
            self.advance();
            if self.peek().kind == TokenKind::If {
                vec![self.parse_if_stmt()?]
            } else {
                self.expect(
                    TokenKind::Colon,
                    "Se esperaba ':' tras 'sino'",
                    "Expected ':' after 'else'",
                )?;
                self.parse_block()?
            }
        } else {
            Vec::new()
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
            span: tok.span,
        })
    }

    fn parse_expr_or_place_assign(&mut self, lang: Lang) -> Result<Stmt, Diagnostic> {
        let lhs = self.parse_expr()?;
        if self.peek().kind == TokenKind::Eq {
            let eq_tok = self.advance();
            let value = self.parse_expr()?;
            match lhs {
                Expr::Var(name, span) => Ok(Stmt::Assign {
                    name,
                    ty: None,
                    value,
                    span,
                    lang,
                }),
                Expr::Index {
                    target,
                    index,
                    span,
                } => Ok(Stmt::IndexAssign {
                    target: *target,
                    index: *index,
                    value,
                    span,
                    lang,
                }),
                Expr::FieldAccess {
                    target,
                    field,
                    span,
                    lang: flang,
                } => Ok(Stmt::FieldAssign {
                    target: *target,
                    field,
                    value,
                    span,
                    lang: flang,
                }),
                _ => {
                    let msg = match lang {
                        Lang::Spanish => "Destino de asignación inválido",
                        Lang::English => "Invalid assignment target",
                    };
                    Err(Diagnostic::new(eq_tok.span, lang, msg))
                }
            }
        } else {
            let span = lhs.span();
            Ok(Stmt::ExprStmt { expr: lhs, span })
        }
    }

    fn parse_assign_after_optional_let(&mut self, lang: Lang) -> Result<Stmt, Diagnostic> {
        let name_tok = self.peek().clone();
        let name = match name_tok.kind {
            TokenKind::Ident(ref n) => {
                self.advance();
                n.clone()
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => "Se esperaba nombre de variable",
                    Lang::English => "Expected variable name",
                };
                return Err(Diagnostic::new(name_tok.span, lang, msg));
            }
        };
        let mut ty = None;
        if self.peek().kind == TokenKind::Colon {
            self.advance();
            ty = Some(self.parse_type_name()?);
        }
        self.expect(
            TokenKind::Eq,
            "Se esperaba '=' en asignación",
            "Expected '=' in assignment",
        )?;
        let value = self.parse_expr()?;
        Ok(Stmt::Assign {
            name,
            ty,
            value,
            span: name_tok.span,
            lang,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and()?;
        while self.peek().kind == TokenKind::Or {
            let tok = self.advance();
            let right = self.parse_and()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                span: Span {
                    file_id: span.file_id,
                    line: span.line,
                    col: span.col,
                    len: tok.span.len,
                },
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_equality()?;
        while self.peek().kind == TokenKind::And {
            let tok = self.advance();
            let right = self.parse_equality()?;
            let span = left.span();
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span: Span {
                    file_id: span.file_id,
                    line: span.line,
                    col: span.col,
                    len: tok.span.len,
                },
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_comparison()?;
        while matches!(self.peek().kind, TokenKind::EqEq | TokenKind::NotEq) {
            let tok = self.advance();
            let op = if tok.kind == TokenKind::EqEq {
                BinOp::Eq
            } else {
                BinOp::Neq
            };
            let right = self.parse_comparison()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_term()?;
        while matches!(
            self.peek().kind,
            TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
        ) {
            let tok = self.advance();
            let op = match tok.kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => unreachable!(),
            };
            let right = self.parse_term()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_factor()?;
        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let tok = self.advance();
            let op = if tok.kind == TokenKind::Plus {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let right = self.parse_factor()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        while matches!(
            self.peek().kind,
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent
        ) {
            let tok = self.advance();
            let op = match tok.kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Mod,
                _ => unreachable!(),
            };
            let right = self.parse_unary()?;
            let span = left.span();
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        if tok.kind == TokenKind::Minus {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(expr),
                span: tok.span,
            });
        }
        if tok.kind == TokenKind::Not {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(expr),
                span: tok.span,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek().kind {
                TokenKind::LBracket => {
                    let btok = self.advance();
                    let index = self.parse_expr()?;
                    self.expect(
                        TokenKind::RBracket,
                        "Se esperaba ']' tras índice",
                        "Expected ']' after index",
                    )?;
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        span: btok.span,
                    };
                }
                TokenKind::Dot => {
                    let dtok = self.advance();
                    let ftok = self.peek().clone();
                    let field = match ident_like_name(&ftok.kind, ftok.lang_at_token) {
                        Some(f) => {
                            self.advance();
                            f
                        }
                        None => {
                            let msg = match dtok.lang_at_token {
                                Lang::Spanish => "Se esperaba nombre de campo tras '.'",
                                Lang::English => "Expected field name after '.'",
                            };
                            return Err(Diagnostic::new(ftok.span, dtok.lang_at_token, msg));
                        }
                    };
                    expr = Expr::FieldAccess {
                        target: Box::new(expr),
                        field,
                        span: ftok.span,
                        lang: dtok.lang_at_token,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::IntLit(v) => {
                self.advance();
                Ok(Expr::Int(v, tok.span))
            }
            TokenKind::FloatLit(v) => {
                self.advance();
                Ok(Expr::Float(v, tok.span))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true, tok.span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false, tok.span))
            }
            TokenKind::StrLit(s) => {
                self.advance();
                Ok(Expr::Str(s, tok.span))
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof
                {
                    items.push(self.parse_expr()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(
                    TokenKind::RBracket,
                    "Se esperaba ']' al cerrar la lista",
                    "Expected ']' after list items",
                )?;
                Ok(Expr::ListLit(items, tok.span))
            }
            TokenKind::Alloc => {
                self.advance();
                self.expect(
                    TokenKind::LParen,
                    "Se esperaba '(' tras 'reservar'",
                    "Expected '(' after 'alloc'",
                )?;
                let size = self.parse_expr()?;
                self.expect(TokenKind::RParen, "Se esperaba ')'", "Expected ')'")?;
                Ok(Expr::Alloc {
                    size: Box::new(size),
                    span: tok.span,
                    lang: tok.lang_at_token,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if self.peek().kind == TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    while self.peek().kind != TokenKind::RParen
                        && self.peek().kind != TokenKind::Eof
                    {
                        args.push(self.parse_expr()?);
                        if self.peek().kind == TokenKind::Comma {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(
                        TokenKind::RParen,
                        "Se esperaba ')' tras los argumentos",
                        "Expected ')' after arguments",
                    )?;
                    Ok(Expr::Call {
                        callee: name,
                        args,
                        span: tok.span,
                        lang: tok.lang_at_token,
                    })
                } else {
                    Ok(Expr::Var(name, tok.span))
                }
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect(
                    TokenKind::RParen,
                    "Se esperaba ')' de cierre",
                    "Expected closing ')'",
                )?;
                Ok(inner)
            }
            _ => {
                let msg = match tok.lang_at_token {
                    Lang::Spanish => "Expresión inválida o inesperada",
                    Lang::English => "Invalid or unexpected expression",
                };
                Err(Diagnostic::new(tok.span, tok.lang_at_token, msg))
            }
        }
    }
}

fn ident_like_name(kind: &TokenKind, lang: Lang) -> Option<String> {
    match kind {
        TokenKind::Ident(n) => Some(n.clone()),
        TokenKind::And if lang == Lang::Spanish => Some("y".to_string()),
        TokenKind::Or if lang == Lang::Spanish => Some("o".to_string()),
        TokenKind::In => Some(if lang == Lang::Spanish { "en" } else { "in" }.to_string()),
        _ => None,
    }
}

pub fn parse(file_id: FileId, path: String, tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    let mut parser = Parser::new(tokens);
    parser.parse_program(file_id, path)
}

// ============================================================================
// Type Checker & Ownership / Dual-Memory Safety Verifier
// ============================================================================

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<ZenType>,
    pub ret: ZenType,
}

#[derive(Debug, Clone)]
pub struct CheckedInfo {
    pub fn_sigs: HashMap<String, FnSig>,
    pub struct_defs: HashMap<String, Vec<(String, ZenType)>>,
    pub var_types: HashMap<String, ZenType>,
}

pub fn check_program(
    program: &Program,
    external_fns: &HashMap<String, FnSig>,
    external_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> Result<CheckedInfo, Diagnostic> {
    let mut fn_sigs = builtin_fn_sigs();
    for (k, v) in external_fns {
        fn_sigs.insert(k.clone(), v.clone());
    }

    let mut struct_defs = external_structs.clone();
    for s in &program.structs {
        let fields: Vec<(String, ZenType)> = s
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
            .collect();
        let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
        fn_sigs.insert(
            s.name.clone(),
            FnSig {
                params,
                ret: ZenType::Struct(s.name.clone()),
            },
        );
        struct_defs.insert(s.name.clone(), fields);
    }

    for f in &program.functions {
        let params = f
            .params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
            .collect();
        let ret = f.return_type.clone().unwrap_or(ZenType::Int);
        fn_sigs.insert(f.name.clone(), FnSig { params, ret });
    }

    let mut global_vars = HashMap::new();
    let mut freed_vars = HashSet::new();
    let mut mem_mode = program.initial_memory;

    for stmt in &program.top_stmts {
        check_stmt(
            stmt,
            &fn_sigs,
            &struct_defs,
            &mut global_vars,
            &mut freed_vars,
            &mut mem_mode,
            None,
            false,
        )?;
    }

    for f in &program.functions {
        let mut local_vars = global_vars.clone();
        let mut local_freed = HashSet::new();
        for p in &f.params {
            local_vars.insert(p.name.clone(), p.ty.clone().unwrap_or(ZenType::Int));
        }
        let mut fn_mem = mem_mode;
        let expected_ret = f.return_type.clone();
        for stmt in &f.body {
            check_stmt(
                stmt,
                &fn_sigs,
                &struct_defs,
                &mut local_vars,
                &mut local_freed,
                &mut fn_mem,
                expected_ret.as_ref(),
                false,
            )?;
        }
    }

    Ok(CheckedInfo {
        fn_sigs,
        struct_defs,
        var_types: global_vars,
    })
}

pub fn builtin_fn_sigs() -> HashMap<String, FnSig> {
    let mut m = HashMap::new();
    // 3DZ
    m.insert(
        "crear_escena".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "spawn_cube".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // FZ
    m.insert(
        "paso_fisica".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "check_aabb".into(),
        FnSig {
            params: vec![ZenType::Int; 8],
            ret: ZenType::Bool,
        },
    );
    // VGZ
    m.insert(
        "abrir_ventana".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "open_window".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "dibujar_rect".into(),
        FnSig {
            params: vec![ZenType::Int; 7],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "draw_rect".into(),
        FnSig {
            params: vec![ZenType::Int; 7],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "renderizar_ventana".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "render_window".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "dibujar_texto".into(),
        FnSig {
            params: vec![
                ZenType::Int,
                ZenType::Int,
                ZenType::Str,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
            ],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "draw_text".into(),
        FnSig {
            params: vec![
                ZenType::Int,
                ZenType::Int,
                ZenType::Str,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
            ],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "limpiar_ventana".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "clear_window".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // SZ
    m.insert(
        "shader_basico".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    // RZ
    m.insert(
        "conectar_servidor".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // Lists & Collections
    m.insert(
        "longitud".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "len".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "agregar_elemento".into(),
        FnSig {
            params: vec![ZenType::List, ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "list_push".into(),
        FnSig {
            params: vec![ZenType::List, ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "sacar_elemento".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Unknown,
        },
    );
    m.insert(
        "list_pop".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Unknown,
        },
    );
    // Self-Hosting Text, Conversion, IO, CLI & Process Primitives (ES / EN)
    m.insert(
        "leer_archivo".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "read_file".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "escribir_archivo".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "write_file".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "existe_archivo".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "file_exists".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "caracter_en".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "char_at".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "longitud_cadena".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "string_len".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "subcadena".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int, ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "substring".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int, ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "codigo_a_cadena".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "from_char_code".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "entero_a_cadena".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "int_to_str".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "convertir_entero".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "parse_int".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "buscar_cadena".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "str_find".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "cantidad_args".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "argc".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "obtener_arg".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "argv".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "ejecutar_comando".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "run_command".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "salir".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "exit_process".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m
}

fn check_stmt(
    stmt: &Stmt,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vars: &mut HashMap<String, ZenType>,
    freed: &mut HashSet<String>,
    mem_mode: &mut MemoryMode,
    expected_ret: Option<&ZenType>,
    in_loop: bool,
) -> Result<(), Diagnostic> {
    match stmt {
        Stmt::LanguageSwitch { .. }
        | Stmt::PlatformDirective { .. }
        | Stmt::RegisterDirective { .. } => Ok(()),
        Stmt::MemorySwitch { mode, .. } => {
            *mem_mode = *mode;
            Ok(())
        }
        Stmt::ManualBlock { body, .. } => {
            let prev = *mem_mode;
            *mem_mode = MemoryMode::Manual;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            *mem_mode = prev;
            Ok(())
        }
        Stmt::Assign {
            name,
            ty,
            value,
            span,
            lang,
        } => {
            let inferred = check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            if let Some(explicit) = ty {
                if *explicit != inferred && inferred != ZenType::Unknown {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Tipo incompatible para '{}': se declaró {:?} pero se asignó {:?}",
                            name, explicit, inferred
                        ),
                        Lang::English => format!(
                            "Type mismatch for '{}': declared {:?} but assigned {:?}",
                            name, explicit, inferred
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            vars.insert(name.clone(), ty.clone().unwrap_or(inferred));
            freed.remove(name);
            Ok(())
        }
        Stmt::IndexAssign {
            target,
            index,
            value,
            ..
        } => {
            check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            check_expr(index, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            Ok(())
        }
        Stmt::FieldAssign {
            target,
            field,
            value,
            span,
            lang,
        } => {
            let t = check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            let vty = check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            if let ZenType::Struct(sname) = t {
                if let Some(fields) = struct_defs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        if *fty != vty && vty != ZenType::Unknown {
                            let msg = match lang {
                                Lang::Spanish => format!(
                                    "Tipo incompatible al asignar '{}.{}': se esperaba {:?}, se encontró {:?}",
                                    sname, field, fty, vty
                                ),
                                Lang::English => format!(
                                    "Type mismatch assigning '{}.{}': expected {:?}, found {:?}",
                                    sname, field, fty, vty
                                ),
                            };
                            return Err(Diagnostic::new(*span, *lang, msg));
                        }
                    } else {
                        let msg = match lang {
                            Lang::Spanish => {
                                format!("La estructura '{}' no tiene el campo '{}'", sname, field)
                            }
                            Lang::English => format!("Struct '{}' has no field '{}'", sname, field),
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                }
            }
            Ok(())
        }
        Stmt::Print { value, .. } => {
            check_expr(value, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            Ok(())
        }
        Stmt::Return { value, span, lang } => {
            if let Some(v) = value {
                let got = check_expr(v, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
                if let Some(exp) = expected_ret {
                    if *exp != got && got != ZenType::Unknown {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "Tipo de retorno inválido: se esperaba {:?}, se encontró {:?}",
                                exp, got
                            ),
                            Lang::English => {
                                format!("Return type mismatch: expected {:?}, found {:?}", exp, got)
                            }
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                }
            }
            Ok(())
        }
        Stmt::Break { span, lang } => {
            if !in_loop {
                let msg = match lang {
                    Lang::Spanish => "'romper' solo puede usarse dentro de un bucle",
                    Lang::English => "'break' can only be used inside a loop",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            Ok(())
        }
        Stmt::Continue { span, lang } => {
            if !in_loop {
                let msg = match lang {
                    Lang::Spanish => "'continuar' solo puede usarse dentro de un bucle",
                    Lang::English => "'continue' can only be used inside a loop",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            Ok(())
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            check_expr(cond, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            for s in then_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            for s in else_body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    in_loop,
                )?;
            }
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            check_expr(cond, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
            Ok(())
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            check_expr(start, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            check_expr(end, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            vars.insert(var.clone(), ZenType::Int);
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    vars,
                    freed,
                    mem_mode,
                    expected_ret,
                    true,
                )?;
            }
            Ok(())
        }
        Stmt::Free { target, span, lang } => {
            if *mem_mode != MemoryMode::Manual {
                let msg = match lang {
                    Lang::Spanish => "No puedes usar 'liberar' en modo Memoria \"auto\". Activa Memoria \"manual\" o usa un bloque 'manual:'",
                    Lang::English => "Cannot use 'free' in Memory \"auto\" mode. Enable Memory \"manual\" or wrap in a 'manual:' block",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            if let Expr::Var(ref name, v_span) = target {
                if freed.contains(name) {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!(
                                "Doble liberación detectada sobre '{}' (seguridad de memoria)",
                                name
                            )
                        }
                        Lang::English => {
                            format!("Double-free detected on '{}' (memory safety)", name)
                        }
                    };
                    return Err(Diagnostic::new(*v_span, *lang, msg));
                }
                check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
                freed.insert(name.clone());
            } else {
                check_expr(target, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            }
            Ok(())
        }
        Stmt::ExprStmt { expr, .. } => {
            check_expr(expr, fn_sigs, struct_defs, vars, freed, *mem_mode)?;
            Ok(())
        }
    }
}

fn check_expr(
    expr: &Expr,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    match expr {
        Expr::Int(_, _) => Ok(ZenType::Int),
        Expr::Float(_, _) => Ok(ZenType::Float),
        Expr::Bool(_, _) => Ok(ZenType::Bool),
        Expr::Str(_, _) => Ok(ZenType::Str),
        Expr::ListLit(items, _) => {
            for item in items {
                check_expr(item, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            }
            Ok(ZenType::List)
        }
        Expr::Index { target, index, .. } => {
            check_expr(target, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            check_expr(index, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            Ok(ZenType::Unknown)
        }
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => {
            let t = check_expr(target, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            if let ZenType::Struct(sname) = t {
                if let Some(fields) = struct_defs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        return Ok(fty.clone());
                    }
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("La estructura '{}' no tiene el campo '{}'", sname, field)
                        }
                        Lang::English => format!("Struct '{}' has no field '{}'", sname, field),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Ok(ZenType::Unknown)
        }
        Expr::Var(name, span) => {
            if freed.contains(name) {
                return Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    format!(
                        "Uso después de liberar (use-after-free) de la variable '{}'",
                        name
                    ),
                ));
            }
            vars.get(name).cloned().ok_or_else(|| {
                Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    format!("Variable '{}' no definida en este ámbito", name),
                )
            })
        }
        Expr::Alloc { size, span, lang } => {
            if mem_mode != MemoryMode::Manual {
                let msg = match lang {
                    Lang::Spanish => "No puedes usar 'reservar' en modo Memoria \"auto\". Activa Memoria \"manual\" o un bloque 'manual:'",
                    Lang::English => "Cannot use 'alloc' in Memory \"auto\" mode. Enable Memory \"manual\" or a 'manual:' block",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            check_expr(size, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            Ok(ZenType::Ptr)
        }
        Expr::Unary { op, expr, .. } => {
            let t = check_expr(expr, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            match op {
                UnaryOp::Neg => Ok(t),
                UnaryOp::Not => Ok(ZenType::Bool),
            }
        }
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => {
            let lt = check_expr(left, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            let rt = check_expr(right, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            match op {
                BinOp::Add => {
                    if lt == ZenType::Str || rt == ZenType::Str {
                        Ok(ZenType::Str)
                    } else if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else {
                        Ok(ZenType::Int)
                    }
                }
                BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                    if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else if (lt == ZenType::Int || lt == ZenType::Unknown)
                        && (rt == ZenType::Int || rt == ZenType::Unknown)
                    {
                        Ok(ZenType::Int)
                    } else {
                        Err(Diagnostic::new(
                            *span,
                            Lang::Spanish,
                            format!("Operación aritmética inválida entre {:?} y {:?}", lt, rt),
                        ))
                    }
                }
                BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    Ok(ZenType::Bool)
                }
                BinOp::And | BinOp::Or => Ok(ZenType::Bool),
            }
        }
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
            for a in args {
                check_expr(a, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            }
            if let Some(sig) = fn_sigs.get(callee) {
                if sig.params.len() != args.len() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "La función '{}' espera {} argumentos, pero recibió {}",
                            callee,
                            sig.params.len(),
                            args.len()
                        ),
                        Lang::English => format!(
                            "Function '{}' expects {} arguments, got {}",
                            callee,
                            sig.params.len(),
                            args.len()
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                Ok(sig.ret.clone())
            } else {
                let msg = match lang {
                    Lang::Spanish => format!("Función '{}' no declarada", callee),
                    Lang::English => format!("Undeclared function '{}'", callee),
                };
                Err(Diagnostic::new(*span, *lang, msg))
            }
        }
    }
}
