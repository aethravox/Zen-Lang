use super::diagnostics::{Lang, Span};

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
    Enum,     // enumeracion | enumeración | enum
    Match,    // elegir | match
    Const,    // constante | const
    Impl,     // implementar | impl

    // Literals & Identifiers
    Ident(String),
    IntLit(i64),
    FloatLit(f64),
    StrLit(String),

    // Punctuation & Operators
    Colon,
    ColonColon,
    Comma,
    Semicolon,
    Question,
    Dot,
    DotDot,
    DotDotEq,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    AmpEq,
    PipeEq,
    CaretEq,
    ShlEq,
    ShrEq,
    PlusPlus,
    MinusMinus,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Arrow,
    FatArrow,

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
            "enumeracion" | "enumeración" => TokenKind::Enum,
            "elegir" => TokenKind::Match,
            "constante" => TokenKind::Const,
            "implementar" => TokenKind::Impl,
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
            "enum" => TokenKind::Enum,
            "match" => TokenKind::Match,
            "const" => TokenKind::Const,
            "impl" => TokenKind::Impl,
            _ => TokenKind::Ident(word.to_string()),
        },
    }
}
