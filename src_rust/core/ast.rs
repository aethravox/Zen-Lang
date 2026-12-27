use super::diagnostics::{FileId, Lang, MemoryMode, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZenType {
    Int,
    Float,
    Bool,
    Str,
    Ptr,
    List,
    ListOf(Box<ZenType>),
    Map {
        key: Box<ZenType>,
        val: Box<ZenType>,
    },
    Struct(String),
    Fn {
        params: Vec<ZenType>,
        ret: Box<ZenType>,
    },
    Ref {
        mutable: bool,
        inner: Box<ZenType>,
    },
    Void,
    Unknown,
}

impl ZenType {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "int" | "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64"
            | "usize" | "char" | "byte" | "caracter" | "entero" => Some(ZenType::Int),
            "float" | "f32" | "f64" | "decimal" => Some(ZenType::Float),
            "bool" | "booleano" => Some(ZenType::Bool),
            "str" | "texto" | "string" => Some(ZenType::Str),
            "ptr" | "puntero" => Some(ZenType::Ptr),
            "lista" | "list" => Some(ZenType::List),
            "mapa" | "map" => Some(ZenType::Map {
                key: Box::new(ZenType::Unknown),
                val: Box::new(ZenType::Unknown),
            }),
            "void" | "vacio" | "vacío" => Some(ZenType::Void),
            _ => None,
        }
    }

    pub fn is_list(&self) -> bool {
        matches!(self, ZenType::List | ZenType::ListOf(_))
    }

    pub fn list_elem(&self) -> Option<&ZenType> {
        match self {
            ZenType::ListOf(inner) => Some(inner.as_ref()),
            _ => None,
        }
    }

    pub fn is_map(&self) -> bool {
        matches!(self, ZenType::Map { .. })
    }

    pub fn deref_ty(&self) -> &ZenType {
        match self {
            ZenType::Ref { inner, .. } => inner.deref_ty(),
            other => other,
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
    pub extern_fns: Vec<ExternFnDecl>,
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
    pub is_pub: bool,
    pub private_fields: Vec<String>,
    pub span: Span,
    pub lang: Lang,
}

#[derive(Debug, Clone)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<ZenType>,
    pub body: Vec<Stmt>,
    pub is_pub: bool,
    pub span: Span,
    pub lang: Lang,
}

#[derive(Debug, Clone)]
pub struct ExternFnDecl {
    pub name: String,
    pub lib: Option<String>,
    pub params: Vec<Param>,
    pub c_params: Vec<String>,
    pub return_type: ZenType,
    pub c_ret: String,
    pub c_ret_unsigned: bool,
    pub is_pub: bool,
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
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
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
    BitNot,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, Span),
    Float(f64, Span),
    Bool(bool, Span),
    Str(String, Span),
    Var(String, Span),
    ListLit(Vec<Expr>, Span),
    MapLit {
        entries: Vec<(Expr, Expr)>,
        key_ty: Option<ZenType>,
        val_ty: Option<ZenType>,
        span: Span,
    },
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
    CallExpr {
        callee: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
        lang: Lang,
    },
    Closure {
        id: usize,
        params: Vec<Param>,
        return_type: Option<ZenType>,
        captures: Vec<(String, Option<ZenType>)>,
        body: Vec<Stmt>,
        span: Span,
        lang: Lang,
    },
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
        span: Span,
    },
    Borrow {
        mutable: bool,
        expr: Box<Expr>,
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
            Expr::MapLit { span, .. }
            | Expr::Index { span, .. }
            | Expr::FieldAccess { span, .. }
            | Expr::Alloc { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Call { span, .. }
            | Expr::CallExpr { span, .. }
            | Expr::Closure { span, .. }
            | Expr::Ternary { span, .. }
            | Expr::Borrow { span, .. } => *span,
        }
    }
}
