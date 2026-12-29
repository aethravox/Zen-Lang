pub mod color;
pub mod translate;
pub mod progress;

mod ast;
mod checker;
mod diagnostics;
mod lexer;
mod parser;
mod tokens;

pub use ast::{
    BinOp, Expr, ExternFnDecl, FunctionDecl, ImportStmt, Param, Program, Stmt, StructDecl, UnaryOp,
    ZenType,
};
pub use checker::{
    builtin_fn_sigs, check_program, check_program_with_visibility, CheckedInfo, FnSig,
    VisibilityRules,
};
pub use diagnostics::{Diagnostic, FileId, Lang, MemoryMode, SourceFile, SourceMap, Span};
pub use lexer::lex;
pub use parser::parse;
pub(crate) use tokens::classify_keyword;
pub use tokens::{LexStats, Token, TokenKind};
pub use progress::{BuildProgress, WorkspaceProgress};

