// HZ · CZL — Contador de Líneas Multilenguaje (Zen ES/EN, Rust, C, C++, Go, HTML, etc.)

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{lex, parse, SourceMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CzlFnKind {
    None,
    Zen,
    FnKeyword,       // fn <name> (Rust, Zig)
    FuncKeyword,     // func <name> (Go, Swift)
    FunKeyword,      // fun <name> (Kotlin)
    FunctionKeyword, // function <name> (JS, TS, PHP, Lua, Shell)
    DefKeyword,      // def <name> (Python, Ruby)
    CStyle,          // C, C++, Java, C#, Dart
}

#[derive(Debug, Clone, Copy)]
pub struct LangSpec {
    pub name: &'static str,
    pub line_comments: &'static [&'static str],
    pub block_start: Option<&'static str>,
    pub block_end: Option<&'static str>,
    pub nested_block: bool,
    pub single_quotes_string: bool,
    pub backtick_multiline: bool,
    pub triple_quotes_multiline: bool,
    pub fn_kind: CzlFnKind,
}

#[derive(Debug, Clone)]
pub struct CzlFileReport {
    pub path: String,
    pub language: String,
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub spanish_tokens: usize,
    pub english_tokens: usize,
    pub language_switches: usize,
    pub functions: usize,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CzlLangStats {
    pub language: String,
    pub files: usize,
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub functions: usize,
}

#[derive(Debug, Clone)]
pub struct CzlSummary {
    pub files: Vec<CzlFileReport>,
    pub by_language: Vec<CzlLangStats>,
    pub total_lines: usize,
    pub total_code: usize,
    pub total_comments: usize,
    pub total_blank: usize,
    pub total_functions: usize,
    pub total_spanish_tokens: usize,
    pub total_english_tokens: usize,
}

pub fn detect_language(path: &Path) -> Option<LangSpec> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    let spec = match ext.as_str() {
        "zen" => LangSpec {
            name: "Zen",
            line_comments: &["#", "//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: true,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::Zen,
        },
        "rs" => LangSpec {
            name: "Rust",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: true,
            single_quotes_string: false, // lifetimes 'a vs char 'x' manejados aparte
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FnKeyword,
        },
        "c" | "h" => LangSpec {
            name: "C",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::CStyle,
        },
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => LangSpec {
            name: "C++",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::CStyle,
        },
        "go" => LangSpec {
            name: "Go",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: true,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FuncKeyword,
        },
        "html" | "htm" => LangSpec {
            name: "HTML",
            line_comments: &[],
            block_start: Some("<!--"),
            block_end: Some("-->"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "xml" => LangSpec {
            name: "XML",
            line_comments: &[],
            block_start: Some("<!--"),
            block_end: Some("-->"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "svg" => LangSpec {
            name: "SVG",
            line_comments: &[],
            block_start: Some("<!--"),
            block_end: Some("-->"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "css" => LangSpec {
            name: "CSS",
            line_comments: &[],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "scss" | "sass" | "less" => LangSpec {
            name: "SCSS",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "js" | "mjs" | "cjs" | "jsx" => LangSpec {
            name: "JavaScript",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: true,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunctionKeyword,
        },
        "ts" | "mts" | "cts" | "tsx" => LangSpec {
            name: "TypeScript",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: true,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunctionKeyword,
        },
        "py" | "pyw" => LangSpec {
            name: "Python",
            line_comments: &["#"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: true,
            fn_kind: CzlFnKind::DefKeyword,
        },
        "sh" | "bash" | "zsh" => LangSpec {
            name: "Shell",
            line_comments: &["#"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunctionKeyword,
        },
        "java" => LangSpec {
            name: "Java",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::CStyle,
        },
        "kt" | "kts" => LangSpec {
            name: "Kotlin",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: true,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunKeyword,
        },
        "swift" => LangSpec {
            name: "Swift",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: true,
            single_quotes_string: false,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FuncKeyword,
        },
        "zig" => LangSpec {
            name: "Zig",
            line_comments: &["//"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FnKeyword,
        },
        "cs" => LangSpec {
            name: "C#",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::CStyle,
        },
        "dart" => LangSpec {
            name: "Dart",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::CStyle,
        },
        "sql" => LangSpec {
            name: "SQL",
            line_comments: &["--"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "lua" => LangSpec {
            name: "Lua",
            line_comments: &["--"],
            block_start: Some("--[["),
            block_end: Some("]]"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunctionKeyword,
        },
        "rb" => LangSpec {
            name: "Ruby",
            line_comments: &["#"],
            block_start: Some("=begin"),
            block_end: Some("=end"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::DefKeyword,
        },
        "php" => LangSpec {
            name: "PHP",
            line_comments: &["//", "#"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::FunctionKeyword,
        },
        "toml" => LangSpec {
            name: "TOML",
            line_comments: &["#"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "yaml" | "yml" => LangSpec {
            name: "YAML",
            line_comments: &["#"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "json" => LangSpec {
            name: "JSON",
            line_comments: &[],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: false,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "jsonc" => LangSpec {
            name: "JSONC",
            line_comments: &["//"],
            block_start: Some("/*"),
            block_end: Some("*/"),
            nested_block: false,
            single_quotes_string: false,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "md" | "markdown" => LangSpec {
            name: "Markdown",
            line_comments: &[],
            block_start: Some("<!--"),
            block_end: Some("-->"),
            nested_block: false,
            single_quotes_string: false,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "mz" => LangSpec {
            name: "MZ",
            line_comments: &["#", "//"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        "zm" => LangSpec {
            name: "ZM",
            line_comments: &["#", "//"],
            block_start: None,
            block_end: None,
            nested_block: false,
            single_quotes_string: true,
            backtick_multiline: false,
            triple_quotes_multiline: false,
            fn_kind: CzlFnKind::None,
        },
        _ => return None,
    };
    Some(spec)
}

fn generic_fallback_spec() -> LangSpec {
    LangSpec {
        name: "Texto",
        line_comments: &["#", "//"],
        block_start: Some("/*"),
        block_end: Some("*/"),
        nested_block: false,
        single_quotes_string: true,
        backtick_multiline: false,
        triple_quotes_multiline: false,
        fn_kind: CzlFnKind::None,
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 128
}

fn is_ident_cont(b: u8) -> bool {
    is_ident_start(b) || b.is_ascii_digit()
}

fn is_c_control_word(word: &str) -> bool {
    matches!(
        word,
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "sizeof"
            | "alignof"
            | "typeof"
            | "decltype"
            | "return"
            | "else"
            | "do"
    )
}

fn starts_with_any(s: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| !p.is_empty() && s.starts_with(p))
}

fn analyze_generic_file(display_path: String, content: &str, spec: LangSpec) -> CzlFileReport {
    let mut total_lines = 0usize;
    let mut code_lines = 0usize;
    let mut comment_lines = 0usize;
    let mut blank_lines = 0usize;
    let mut functions = 0usize;
    let mut block_depth = 0usize;
    let mut in_backtick = false;
    let mut in_triple: Option<&'static str> = None;

    // Estado simple para funciones estilo C/C++/Java/C# en nivel superior o métodos
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut saw_top_paren = false;
    let mut c_line_blocked = false;
    let mut last_ident = String::new();

    for raw_line in content.lines() {
        total_lines += 1;
        let line = raw_line.trim();
        if line.is_empty() {
            if block_depth > 0 {
                comment_lines += 1;
            } else if in_backtick || in_triple.is_some() {
                code_lines += 1;
            } else {
                blank_lines += 1;
            }
            continue;
        }

        let bytes = line.as_bytes();
        let n = bytes.len();
        let mut i = 0usize;
        let mut saw_code = false;
        let mut saw_comment = block_depth > 0;
        let mut is_preproc = bytes[0] == b'#';
        if is_preproc && spec.line_comments.contains(&"#") {
            is_preproc = false;
        }

        while i < n {
            let rest = &line[i..];

            if let Some(delim) = in_triple {
                saw_code = true;
                if rest.starts_with(delim) {
                    in_triple = None;
                    i += delim.len();
                } else if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }

            if in_backtick {
                saw_code = true;
                if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'`' {
                    in_backtick = false;
                }
                i += 1;
                continue;
            }

            if block_depth > 0 {
                saw_comment = true;
                if spec.nested_block {
                    if let Some(bs) = spec.block_start {
                        if rest.starts_with(bs) {
                            block_depth += 1;
                            i += bs.len();
                            continue;
                        }
                    }
                }
                if let Some(be) = spec.block_end {
                    if rest.starts_with(be) {
                        block_depth -= 1;
                        i += be.len();
                        continue;
                    }
                }
                i += 1;
                continue;
            }

            if bytes[i] == b' ' || bytes[i] == b'\t' {
                i += 1;
                continue;
            }

            if let Some(bs) = spec.block_start {
                if rest.starts_with(bs) {
                    // Nota: en Lua `--[[` debe comprobarse antes que `--`
                    block_depth += 1;
                    saw_comment = true;
                    i += bs.len();
                    continue;
                }
            }

            if starts_with_any(rest, spec.line_comments) {
                saw_comment = true;
                break;
            }

            if spec.triple_quotes_multiline {
                if rest.starts_with("\"\"\"") {
                    saw_code = true;
                    in_triple = Some("\"\"\"");
                    i += 3;
                    continue;
                }
                if rest.starts_with("'''") {
                    saw_code = true;
                    in_triple = Some("'''");
                    i += 3;
                    continue;
                }
            }

            if spec.backtick_multiline && bytes[i] == b'`' {
                saw_code = true;
                in_backtick = true;
                i += 1;
                continue;
            }

            if bytes[i] == b'"' {
                saw_code = true;
                i += 1;
                while i < n {
                    if bytes[i] == b'\\' && i + 1 < n {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }

            if bytes[i] == b'\'' {
                saw_code = true;
                if spec.single_quotes_string {
                    i += 1;
                    while i < n {
                        if bytes[i] == b'\\' && i + 1 < n {
                            i += 2;
                            continue;
                        }
                        if bytes[i] == b'\'' {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                } else {
                    // Rust/Swift: solo consumir si parece literal de carácter ('a' / '\n')
                    if i + 2 < n && bytes[i + 1] != b'\\' && bytes[i + 2] == b'\'' {
                        i += 3;
                    } else if i + 3 < n && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                        i += 4;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }

            if is_ident_start(bytes[i]) {
                let start = i;
                i += 1;
                while i < n && is_ident_cont(bytes[i]) {
                    i += 1;
                }
                let word = &line[start..i];
                saw_code = true;
                match spec.fn_kind {
                    CzlFnKind::FnKeyword if word == "fn" => functions += 1,
                    CzlFnKind::FuncKeyword if word == "func" => functions += 1,
                    CzlFnKind::FunKeyword if word == "fun" => functions += 1,
                    CzlFnKind::FunctionKeyword if word == "function" => functions += 1,
                    CzlFnKind::DefKeyword if word == "def" => functions += 1,
                    CzlFnKind::Zen if matches!(word, "funcion" | "función" | "fn" | "function") => {
                        functions += 1
                    }
                    CzlFnKind::CStyle => {
                        if paren_depth == 0 && (word == "typedef" || is_c_control_word(word)) {
                            c_line_blocked = true;
                        }
                        last_ident.clear();
                        last_ident.push_str(word);
                    }
                    _ => {}
                }
                continue;
            }

            saw_code = true;
            if spec.fn_kind == CzlFnKind::CStyle && !is_preproc {
                match bytes[i] {
                    b'(' => {
                        if brace_depth == 0 && paren_depth == 0 && !c_line_blocked && !last_ident.is_empty() {
                            saw_top_paren = true;
                        }
                        paren_depth += 1;
                    }
                    b')' => {
                        paren_depth = paren_depth.saturating_sub(1);
                    }
                    b';' | b'=' => {
                        if brace_depth == 0 && paren_depth == 0 {
                            saw_top_paren = false;
                            c_line_blocked = false;
                        }
                    }
                    b'{' => {
                        if brace_depth == 0 && paren_depth == 0 && saw_top_paren && !c_line_blocked {
                            functions += 1;
                        }
                        saw_top_paren = false;
                        c_line_blocked = false;
                        brace_depth += 1;
                    }
                    b'}' => {
                        brace_depth = brace_depth.saturating_sub(1);
                        if brace_depth == 0 {
                            saw_top_paren = false;
                            c_line_blocked = false;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }

        if saw_code {
            code_lines += 1;
        } else if saw_comment {
            comment_lines += 1;
        }
    }

    // `lines()` omite una última línea vacía tras '\n', pero si el archivo tiene '\n' al final coincide con `lines().count()`.
    CzlFileReport {
        path: display_path,
        language: spec.name.to_string(),
        total_lines,
        code_lines,
        comment_lines,
        blank_lines,
        spanish_tokens: 0,
        english_tokens: 0,
        language_switches: 0,
        functions,
        platforms: Vec::new(),
    }
}

pub fn run_czl(paths: &[PathBuf]) -> Result<CzlSummary, String> {
    run_czl_with_options(paths, false)
}

pub fn run_czl_with_options(paths: &[PathBuf], zen_only: bool) -> Result<CzlSummary, String> {
    run_czl_with_filters(paths, zen_only, &[])
}

pub fn run_czl_with_filters(
    paths: &[PathBuf],
    zen_only: bool,
    excludes: &[String],
) -> Result<CzlSummary, String> {
    let mut files = Vec::new();
    for p in paths {
        if zen_only {
            collect_zen_files(p, &mut files)?;
        } else {
            collect_czl_files_filtered(p, excludes, &mut files)?;
        }
    }
    files.sort();
    files.dedup();

    let mut sm = SourceMap::new();
    let mut reports = Vec::new();
    let mut lang_acc: BTreeMap<String, CzlLangStats> = BTreeMap::new();
    let mut summary = CzlSummary {
        files: Vec::new(),
        by_language: Vec::new(),
        total_lines: 0,
        total_code: 0,
        total_comments: 0,
        total_blank: 0,
        total_functions: 0,
        total_spanish_tokens: 0,
        total_english_tokens: 0,
    };

    for path in files {
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("CZL: No se pudo leer {}: {}", path.display(), e))?;
        let display_path = path.display().to_string();
        let spec = detect_language(&path).unwrap_or_else(generic_fallback_spec);

        let report = if spec.name == "Zen" {
            let total_lines = content.lines().count();
            let fid = sm.add_file(display_path.clone(), content.clone());
            if let Ok((tokens, stats)) = lex(fid, &content) {
                if let Ok(prog) = parse(fid, display_path.clone(), tokens) {
                    CzlFileReport {
                        path: display_path,
                        language: "Zen".to_string(),
                        total_lines,
                        code_lines: stats.code_lines,
                        comment_lines: stats.comment_lines,
                        blank_lines: stats.blank_lines,
                        spanish_tokens: stats.spanish_tokens,
                        english_tokens: stats.english_tokens,
                        language_switches: stats.language_switches,
                        functions: prog.functions.len(),
                        platforms: prog.platforms,
                    }
                } else {
                    analyze_generic_file(display_path, &content, spec)
                }
            } else {
                analyze_generic_file(display_path, &content, spec)
            }
        } else {
            analyze_generic_file(display_path, &content, spec)
        };

        summary.total_lines += report.total_lines;
        summary.total_code += report.code_lines;
        summary.total_comments += report.comment_lines;
        summary.total_blank += report.blank_lines;
        summary.total_functions += report.functions;
        summary.total_spanish_tokens += report.spanish_tokens;
        summary.total_english_tokens += report.english_tokens;

        let entry = lang_acc
            .entry(report.language.clone())
            .or_insert_with(|| CzlLangStats {
                language: report.language.clone(),
                files: 0,
                total_lines: 0,
                code_lines: 0,
                comment_lines: 0,
                blank_lines: 0,
                functions: 0,
            });
        entry.files += 1;
        entry.total_lines += report.total_lines;
        entry.code_lines += report.code_lines;
        entry.comment_lines += report.comment_lines;
        entry.blank_lines += report.blank_lines;
        entry.functions += report.functions;

        reports.push(report);
    }

    let mut by_language: Vec<CzlLangStats> = lang_acc.into_values().collect();
    by_language.sort_by(|a, b| {
        b.code_lines
            .cmp(&a.code_lines)
            .then_with(|| a.language.cmp(&b.language))
    });

    summary.files = reports;
    summary.by_language = by_language;
    Ok(summary)
}

fn should_skip_dir_name(name: &str) -> bool {
    name == "zentarget"
        || name == "target"
        || name == "node_modules"
        || name == "__pycache__"
        || name == "dist"
        || name.starts_with('.')
}

fn should_skip_dir_with_excludes(name: &str, excludes: &[String]) -> bool {
    if should_skip_dir_name(name) {
        return true;
    }
    excludes.iter().any(|ex| {
        let clean = ex.trim().trim_end_matches(['/', '\\']);
        !clean.is_empty() && clean == name
    })
}

pub fn collect_czl_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    collect_czl_files_filtered(path, &[], out)
}

pub fn collect_czl_files_filtered(
    path: &Path,
    excludes: &[String],
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if path.is_dir() {
        let entries = fs::read_dir(path)
            .map_err(|e| format!("No se pudo leer directorio {}: {}", path.display(), e))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if should_skip_dir_with_excludes(name, excludes) {
                continue;
            }
            if p.is_dir() {
                collect_czl_files_filtered(&p, excludes, out)?;
            } else if p.is_file() && detect_language(&p).is_some() {
                out.push(p);
            }
        }
    }
    Ok(())
}

pub fn collect_zen_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("zen") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    if path.is_dir() {
        let entries = fs::read_dir(path)
            .map_err(|e| format!("No se pudo leer directorio {}: {}", path.display(), e))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if should_skip_dir_name(name) {
                continue;
            }
            collect_zen_files(&p, out)?;
        }
    }
    Ok(())
}
