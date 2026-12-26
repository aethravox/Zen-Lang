use super::diagnostics::{Diagnostic, FileId, Lang, Span};
use super::tokens::{LexStats, Token, TokenKind};

mod scan;

use scan::{lex_ident, lex_number, lex_operator, lex_string};

pub fn lex(file_id: FileId, source: &str) -> Result<(Vec<Token>, LexStats), Diagnostic> {
    let mut tokens = Vec::new();
    let mut stats = LexStats::default();
    let mut active_lang = Lang::Spanish;
    let mut indent_stack: Vec<usize> = vec![0];
    let mut block_comment_depth: usize = 0;

    let raw_lines: Vec<&str> = if source.is_empty() {
        Vec::new()
    } else if let Some(stripped) = source.strip_suffix('\n') {
        stripped.split('\n').collect()
    } else {
        source.split('\n').collect()
    };
    for (idx, raw_line) in raw_lines.iter().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim_end_matches('\r');
        let (indent, byte_idx) = measure_indent(line);

        let trimmed = line[byte_idx..].trim();
        if trimmed.is_empty() {
            if block_comment_depth > 0 {
                stats.comment_lines += 1;
            } else {
                stats.blank_lines += 1;
            }
            continue;
        }
        if block_comment_depth == 0 && (trimmed.starts_with('#') || trimmed.starts_with("//")) {
            stats.comment_lines += 1;
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let mut pos = byte_idx_to_char_idx(line, byte_idx);
        let mut line_tokens: Vec<Token> = Vec::new();
        let mut saw_comment_this_line = block_comment_depth > 0;

        while pos < chars.len() {
            if block_comment_depth > 0 {
                saw_comment_this_line = true;
                if pos + 1 < chars.len() && chars[pos] == '/' && chars[pos + 1] == '*' {
                    block_comment_depth += 1;
                    pos += 2;
                } else if pos + 1 < chars.len() && chars[pos] == '*' && chars[pos + 1] == '/' {
                    block_comment_depth -= 1;
                    pos += 2;
                } else {
                    pos += 1;
                }
                continue;
            }

            let ch = chars[pos];
            if ch == ' ' || ch == '\t' {
                pos += 1;
                continue;
            }
            if ch == '/' && pos + 1 < chars.len() && chars[pos + 1] == '*' {
                block_comment_depth += 1;
                saw_comment_this_line = true;
                pos += 2;
                continue;
            }
            if ch == '#' || (ch == '/' && pos + 1 < chars.len() && chars[pos + 1] == '/') {
                saw_comment_this_line = true;
                break;
            }

            let col = pos + 1;
            if ch == '"' || ch == '\'' {
                let tok = lex_string(&chars, &mut pos, file_id, line_no, col, active_lang)?;
                line_tokens.push(tok);
                continue;
            }
            if ch.is_ascii_digit() {
                let after_dot = matches!(line_tokens.last().map(|t| &t.kind), Some(TokenKind::Dot));
                let tok = lex_number(&chars, &mut pos, file_id, line_no, col, active_lang, after_dot)?;
                line_tokens.push(tok);
                continue;
            }
            if is_ident_start(ch) {
                let tok = lex_ident(&chars, &mut pos, file_id, line_no, col, active_lang, &mut stats);
                line_tokens.push(tok);
                continue;
            }

            let tok = lex_operator(&chars, &mut pos, file_id, line_no, col, active_lang)?;
            line_tokens.push(tok);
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
            stats.code_lines += 1;
            emit_indent_tokens(
                &mut tokens,
                &mut indent_stack,
                indent,
                file_id,
                line_no,
                active_lang,
            )?;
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
        } else if saw_comment_this_line {
            stats.comment_lines += 1;
        }
    }

    if block_comment_depth > 0 {
        let msg = match active_lang {
            Lang::Spanish => "Comentario de bloque '/*' sin cerrar",
            Lang::English => "Unterminated '/*' block comment",
        };
        return Err(Diagnostic::new(
            Span {
                file_id,
                line: raw_lines.len().max(1),
                col: 1,
                len: 1,
            },
            active_lang,
            msg,
        ));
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

fn measure_indent(line: &str) -> (usize, usize) {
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
    (indent, byte_idx)
}

fn emit_indent_tokens(
    tokens: &mut Vec<Token>,
    indent_stack: &mut Vec<usize>,
    indent: usize,
    file_id: FileId,
    line_no: usize,
    active_lang: Lang,
) -> Result<(), Diagnostic> {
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
    Ok(())
}

fn byte_idx_to_char_idx(s: &str, byte_idx: usize) -> usize {
    s[..byte_idx].chars().count()
}

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}
