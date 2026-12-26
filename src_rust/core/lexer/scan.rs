use super::super::diagnostics::{Diagnostic, FileId, Lang, Span};
use super::super::tokens::{classify_keyword, LexStats, Token, TokenKind};

pub(super) fn lex_string(
    chars: &[char],
    pos: &mut usize,
    file_id: FileId,
    line_no: usize,
    col: usize,
    active_lang: Lang,
) -> Result<Token, Diagnostic> {
    let quote = chars[*pos];
    *pos += 1;
    let mut val = String::new();
    let mut closed = false;
    while *pos < chars.len() {
        let c = chars[*pos];
        if c == '\\' && *pos + 1 < chars.len() {
            match chars[*pos + 1] {
                'n' => val.push('\n'),
                't' => val.push('\t'),
                '\\' => val.push('\\'),
                '"' => val.push('"'),
                '\'' => val.push('\''),
                other => val.push(other),
            }
            *pos += 2;
            continue;
        }
        if c == quote {
            closed = true;
            *pos += 1;
            break;
        }
        val.push(c);
        *pos += 1;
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
    Ok(Token {
        kind: TokenKind::StrLit(val),
        span: Span {
            file_id,
            line: line_no,
            col,
            len: (*pos + 1).saturating_sub(col).max(1),
        },
        lang_at_token: active_lang,
    })
}

pub(super) fn lex_number(
    chars: &[char],
    pos: &mut usize,
    file_id: FileId,
    line_no: usize,
    col: usize,
    active_lang: Lang,
    after_dot: bool,
) -> Result<Token, Diagnostic> {
    let start = *pos;
    let ch = chars[start];
    let radix = if ch == '0' && *pos + 1 < chars.len() {
        match chars[*pos + 1] {
            'x' | 'X' => Some(16),
            'b' | 'B' => Some(2),
            'o' | 'O' => Some(8),
            _ => None,
        }
    } else {
        None
    };

    let kind = if let Some(base) = radix {
        *pos += 2;
        let digits_start = *pos;
        while *pos < chars.len() && (chars[*pos].is_digit(base) || chars[*pos] == '_') {
            *pos += 1;
        }
        let raw: String = chars[digits_start..*pos]
            .iter()
            .filter(|&&c| c != '_')
            .collect();
        let len = *pos - start;
        if raw.is_empty() {
            let msg = match active_lang {
                Lang::Spanish => "Literal numérico sin dígitos",
                Lang::English => "Numeric literal missing digits",
            };
            return Err(Diagnostic::new(
                Span {
                    file_id,
                    line: line_no,
                    col,
                    len,
                },
                active_lang,
                msg,
            ));
        }
        let num = i64::from_str_radix(&raw, base).map_err(|_| {
            let msg = match active_lang {
                Lang::Spanish => "Número entero inválido",
                Lang::English => "Invalid integer literal",
            };
            Diagnostic::new(
                Span {
                    file_id,
                    line: line_no,
                    col,
                    len,
                },
                active_lang,
                msg,
            )
        })?;
        TokenKind::IntLit(num)
    } else {
        let mut is_float = false;
        while *pos < chars.len() && (chars[*pos].is_ascii_digit() || chars[*pos] == '_') {
            *pos += 1;
        }
        if *pos + 1 < chars.len()
            && chars[*pos] == '.'
            && chars[*pos + 1].is_ascii_digit()
            && !after_dot
        {
            is_float = true;
            *pos += 1;
            while *pos < chars.len() && (chars[*pos].is_ascii_digit() || chars[*pos] == '_') {
                *pos += 1;
            }
        }
        if *pos < chars.len() && (chars[*pos] == 'e' || chars[*pos] == 'E') {
            let mut exp_pos = *pos + 1;
            if exp_pos < chars.len() && (chars[exp_pos] == '+' || chars[exp_pos] == '-') {
                exp_pos += 1;
            }
            if exp_pos < chars.len() && chars[exp_pos].is_ascii_digit() {
                is_float = true;
                *pos = exp_pos;
                while *pos < chars.len() && (chars[*pos].is_ascii_digit() || chars[*pos] == '_') {
                    *pos += 1;
                }
            }
        }
        let raw: String = chars[start..*pos].iter().filter(|&&c| c != '_').collect();
        let len = *pos - start;
        if is_float {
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
        }
    };
    let len = *pos - start;
    Ok(Token {
        kind,
        span: Span {
            file_id,
            line: line_no,
            col,
            len,
        },
        lang_at_token: active_lang,
    })
}

pub(super) fn lex_ident(
    chars: &[char],
    pos: &mut usize,
    file_id: FileId,
    line_no: usize,
    col: usize,
    active_lang: Lang,
    stats: &mut LexStats,
) -> Token {
    let start = *pos;
    while *pos < chars.len() && is_ident_continue(chars[*pos]) {
        *pos += 1;
    }
    let word: String = chars[start..*pos].iter().collect();
    let len = *pos - start;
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

    Token {
        kind,
        span,
        lang_at_token: active_lang,
    }
}

pub(super) fn lex_operator(
    chars: &[char],
    pos: &mut usize,
    file_id: FileId,
    line_no: usize,
    col: usize,
    active_lang: Lang,
) -> Result<Token, Diagnostic> {
    let ch = chars[*pos];
    let next = chars.get(*pos + 1).copied();
    let third = chars.get(*pos + 2).copied();
    let three_char = match (ch, next, third) {
        ('<', Some('<'), Some('=')) => Some(TokenKind::ShlEq),
        ('>', Some('>'), Some('=')) => Some(TokenKind::ShrEq),
        ('.', Some('.'), Some('=')) => Some(TokenKind::DotDotEq),
        _ => None,
    };
    if let Some(kind) = three_char {
        *pos += 3;
        return Ok(Token {
            kind,
            span: Span {
                file_id,
                line: line_no,
                col,
                len: 3,
            },
            lang_at_token: active_lang,
        });
    }
    let two_char = match (ch, next) {
        ('=', Some('=')) => Some(TokenKind::EqEq),
        ('!', Some('=')) => Some(TokenKind::NotEq),
        ('<', Some('=')) => Some(TokenKind::LtEq),
        ('>', Some('=')) => Some(TokenKind::GtEq),
        ('<', Some('<')) => Some(TokenKind::Shl),
        ('>', Some('>')) => Some(TokenKind::Shr),
        ('+', Some('=')) => Some(TokenKind::PlusEq),
        ('-', Some('=')) => Some(TokenKind::MinusEq),
        ('+', Some('+')) => Some(TokenKind::PlusPlus),
        ('-', Some('-')) => Some(TokenKind::MinusMinus),
        ('*', Some('=')) => Some(TokenKind::StarEq),
        ('/', Some('=')) => Some(TokenKind::SlashEq),
        ('%', Some('=')) => Some(TokenKind::PercentEq),
        ('&', Some('=')) => Some(TokenKind::AmpEq),
        ('|', Some('=')) => Some(TokenKind::PipeEq),
        ('^', Some('=')) => Some(TokenKind::CaretEq),
        ('-', Some('>')) => Some(TokenKind::Arrow),
        ('=', Some('>')) => Some(TokenKind::FatArrow),
        (':', Some(':')) => Some(TokenKind::ColonColon),
        ('.', Some('.')) => Some(TokenKind::DotDot),
        ('&', Some('&')) => Some(TokenKind::And),
        ('|', Some('|')) => Some(TokenKind::Or),
        _ => None,
    };
    if let Some(kind) = two_char {
        *pos += 2;
        return Ok(Token {
            kind,
            span: Span {
                file_id,
                line: line_no,
                col,
                len: 2,
            },
            lang_at_token: active_lang,
        });
    }
    let single = match ch {
        ':' => Some(TokenKind::Colon),
        ',' => Some(TokenKind::Comma),
        ';' => Some(TokenKind::Semicolon),
        '?' => Some(TokenKind::Question),
        '.' => Some(TokenKind::Dot),
        '(' => Some(TokenKind::LParen),
        ')' => Some(TokenKind::RParen),
        '[' => Some(TokenKind::LBracket),
        ']' => Some(TokenKind::RBracket),
        '{' => Some(TokenKind::LBrace),
        '}' => Some(TokenKind::RBrace),
        '+' => Some(TokenKind::Plus),
        '-' => Some(TokenKind::Minus),
        '*' => Some(TokenKind::Star),
        '/' => Some(TokenKind::Slash),
        '%' => Some(TokenKind::Percent),
        '&' => Some(TokenKind::Amp),
        '|' => Some(TokenKind::Pipe),
        '^' => Some(TokenKind::Caret),
        '~' => Some(TokenKind::Tilde),
        '!' => Some(TokenKind::Not),
        '=' => Some(TokenKind::Eq),
        '<' => Some(TokenKind::Lt),
        '>' => Some(TokenKind::Gt),
        _ => None,
    };
    if let Some(kind) = single {
        *pos += 1;
        return Ok(Token {
            kind,
            span: Span {
                file_id,
                line: line_no,
                col,
                len: 1,
            },
            lang_at_token: active_lang,
        });
    }

    let msg = match active_lang {
        Lang::Spanish => format!("Carácter inesperado '{}'", ch),
        Lang::English => format!("Unexpected character '{}'", ch),
    };
    Err(Diagnostic::new(
        Span {
            file_id,
            line: line_no,
            col,
            len: 1,
        },
        active_lang,
        msg,
    ))
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}
