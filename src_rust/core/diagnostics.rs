use std::fmt;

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
