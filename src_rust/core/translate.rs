use super::{classify_keyword, Lang, TokenKind};

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn keyword_to_target(kind: &TokenKind, target: Lang) -> Option<&'static str> {
    match target {
        Lang::Spanish => match kind {
            TokenKind::Fn => Some("funcion"),
            TokenKind::Struct => Some("estructura"),
            TokenKind::If => Some("si"),
            TokenKind::Else => Some("sino"),
            TokenKind::While => Some("mientras"),
            TokenKind::For => Some("para"),
            TokenKind::In => Some("en"),
            TokenKind::Return => Some("retornar"),
            TokenKind::Print => Some("mostrar"),
            TokenKind::Import => Some("importar"),
            TokenKind::True => Some("verdadero"),
            TokenKind::False => Some("falso"),
            TokenKind::And => Some("y"),
            TokenKind::Or => Some("o"),
            TokenKind::Not => Some("no"),
            TokenKind::Let => Some("sea"),
            TokenKind::Manual => Some("manual"),
            TokenKind::Alloc => Some("reservar"),
            TokenKind::Free => Some("liberar"),
            TokenKind::Break => Some("romper"),
            TokenKind::Continue => Some("continuar"),
            TokenKind::End => Some("fin"),
            TokenKind::Enum => Some("enumeracion"),
            TokenKind::Match => Some("elegir"),
            TokenKind::Const => Some("constante"),
            TokenKind::Impl => Some("implementar"),
            _ => None,
        },
        Lang::English => match kind {
            TokenKind::Fn => Some("fn"),
            TokenKind::Struct => Some("struct"),
            TokenKind::If => Some("if"),
            TokenKind::Else => Some("else"),
            TokenKind::While => Some("while"),
            TokenKind::For => Some("for"),
            TokenKind::In => Some("in"),
            TokenKind::Return => Some("return"),
            TokenKind::Print => Some("print"),
            TokenKind::Import => Some("import"),
            TokenKind::True => Some("true"),
            TokenKind::False => Some("false"),
            TokenKind::And => Some("and"),
            TokenKind::Or => Some("or"),
            TokenKind::Not => Some("not"),
            TokenKind::Let => Some("let"),
            TokenKind::Manual => Some("manual"),
            TokenKind::Alloc => Some("alloc"),
            TokenKind::Free => Some("free"),
            TokenKind::Break => Some("break"),
            TokenKind::Continue => Some("continue"),
            TokenKind::End => Some("end"),
            TokenKind::Enum => Some("enum"),
            TokenKind::Match => Some("match"),
            TokenKind::Const => Some("const"),
            TokenKind::Impl => Some("impl"),
            _ => None,
        },
    }
}

fn translate_type_or_builtin(word: &str, target: Lang) -> Option<&'static str> {
    match target {
        Lang::Spanish => match word {
            // Primitive types
            "int" | "i64" => Some("entero"),
            "float" | "f64" => Some("decimal"),
            "bool" => Some("booleano"),
            "str" | "string" => Some("texto"),
            "ptr" => Some("puntero"),
            "list" => Some("lista"),
            "void" => Some("vacio"),
            // Entry point & bilingual builtins
            "main" => Some("principal"),
            "open_window" => Some("abrir_ventana"),
            "draw_rect" => Some("dibujar_rect"),
            "render_window" => Some("renderizar_ventana"),
            "draw_text" => Some("dibujar_texto"),
            "clear_window" => Some("limpiar_ventana"),
            "len" => Some("longitud"),
            "list_push" => Some("agregar_elemento"),
            "list_pop" => Some("sacar_elemento"),
            "read_file" => Some("leer_archivo"),
            "write_file" => Some("escribir_archivo"),
            "file_exists" => Some("existe_archivo"),
            "char_at" => Some("caracter_en"),
            "string_len" => Some("longitud_cadena"),
            "substring" => Some("subcadena"),
            "from_char_code" => Some("codigo_a_cadena"),
            "str_join" => Some("unir_textos"),
            "int_to_str" => Some("entero_a_cadena"),
            "parse_int" => Some("convertir_entero"),
            "float_to_str" => Some("decimal_a_cadena"),
            "parse_float" => Some("convertir_decimal"),
            "str_find" => Some("buscar_cadena"),
            "argc" => Some("cantidad_args"),
            "argv" => Some("obtener_arg"),
            "run_command" => Some("ejecutar_comando"),
            "exit_process" => Some("salir"),
            "is_dir" => Some("es_directorio"),
            "list_dir" => Some("listar_dir"),
            "create_dir" => Some("crear_dir"),
            "delete_file" => Some("borrar_archivo"),
            "now_ms" => Some("tiempo_ms"),
            "get_env" => Some("obtener_env"),
            "read_line" => Some("leer_linea"),
            "eprint" => Some("mostrar_error"),
            _ => None,
        },
        Lang::English => match word {
            // Primitive types
            "entero" => Some("int"),
            "decimal" => Some("float"),
            "booleano" => Some("bool"),
            "texto" => Some("str"),
            "puntero" => Some("ptr"),
            "lista" => Some("list"),
            "vacio" | "vacío" => Some("void"),
            // Entry point & bilingual builtins
            "principal" => Some("main"),
            "abrir_ventana" => Some("open_window"),
            "dibujar_rect" => Some("draw_rect"),
            "renderizar_ventana" => Some("render_window"),
            "dibujar_texto" => Some("draw_text"),
            "limpiar_ventana" => Some("clear_window"),
            "longitud" => Some("len"),
            "agregar_elemento" => Some("list_push"),
            "sacar_elemento" => Some("list_pop"),
            "leer_archivo" => Some("read_file"),
            "escribir_archivo" => Some("write_file"),
            "existe_archivo" => Some("file_exists"),
            "caracter_en" => Some("char_at"),
            "longitud_cadena" => Some("string_len"),
            "subcadena" => Some("substring"),
            "codigo_a_cadena" => Some("from_char_code"),
            "unir_textos" => Some("str_join"),
            "entero_a_cadena" => Some("int_to_str"),
            "convertir_entero" => Some("parse_int"),
            "decimal_a_cadena" => Some("float_to_str"),
            "convertir_decimal" => Some("parse_float"),
            "buscar_cadena" => Some("str_find"),
            "cantidad_args" => Some("argc"),
            "obtener_arg" => Some("argv"),
            "ejecutar_comando" => Some("run_command"),
            "salir" => Some("exit_process"),
            "es_directorio" => Some("is_dir"),
            "listar_dir" => Some("list_dir"),
            "crear_dir" => Some("create_dir"),
            "borrar_archivo" => Some("delete_file"),
            "tiempo_ms" => Some("now_ms"),
            "obtener_env" => Some("get_env"),
            "leer_linea" => Some("read_line"),
            "mostrar_error" => Some("eprint"),
            _ => None,
        },
    }
}

/// Traduce código fuente `.zen` entre español e inglés conservando intactos
/// los comentarios, cadenas de texto, indentación, números e identificadores de usuario.
pub fn translate_zen_source(source: &str, target: Lang) -> Result<String, String> {
    let mut active_source_lang = Lang::Spanish;
    let mut out_lines = Vec::new();
    let mut saw_lang_directive = false;
    let had_trailing_newline = source.ends_with('\n');

    let raw_lines: Vec<&str> = source.split('\n').collect();
    let iter_len = if had_trailing_newline && !raw_lines.is_empty() {
        raw_lines.len() - 1
    } else {
        raw_lines.len()
    };

    for raw_line in &raw_lines[..iter_len] {
        let has_cr = raw_line.ends_with('\r');
        let line = raw_line.trim_end_matches('\r');
        let chars: Vec<char> = line.chars().collect();
        let mut pos = 0usize;
        let mut out = String::with_capacity(line.len() + 16);
        let mut first_word_on_line = true;
        let mut expect_lang_literal = false;
        let mut expect_mem_literal = false;

        while pos < chars.len() {
            let ch = chars[pos];

            if ch == ' ' || ch == '\t' {
                out.push(ch);
                pos += 1;
                continue;
            }

            // Comentario (# o //): copiar intacto hasta fin de línea
            if ch == '#' || (ch == '/' && pos + 1 < chars.len() && chars[pos + 1] == '/') {
                for &c in &chars[pos..] {
                    out.push(c);
                }
                break;
            }

            // Literal de cadena
            if ch == '"' || ch == '\'' {
                let quote = ch;
                let start = pos;
                pos += 1;
                let mut inner = String::new();
                let mut closed = false;
                while pos < chars.len() {
                    let c = chars[pos];
                    if c == '\\' && pos + 1 < chars.len() {
                        inner.push(chars[pos + 1]);
                        pos += 2;
                        continue;
                    }
                    if c == quote {
                        closed = true;
                        pos += 1;
                        break;
                    }
                    inner.push(c);
                    pos += 1;
                }

                if expect_lang_literal {
                    expect_lang_literal = false;
                    if let Some(parsed_lang) = Lang::from_directive(&inner) {
                        active_source_lang = parsed_lang;
                        saw_lang_directive = true;
                        match target {
                            Lang::Spanish => out.push_str("\"español\""),
                            Lang::English => out.push_str("\"english\""),
                        }
                        continue;
                    }
                } else if expect_mem_literal {
                    expect_mem_literal = false;
                    let low = inner.trim().to_lowercase();
                    if low == "auto"
                        || low == "automatica"
                        || low == "automática"
                        || low == "automatic"
                    {
                        out.push_str("\"auto\"");
                        continue;
                    } else if low == "manual" {
                        out.push_str("\"manual\"");
                        continue;
                    }
                }

                for &c in &chars[start..pos] {
                    out.push(c);
                }
                if !closed {
                    break;
                }
                first_word_on_line = false;
                continue;
            }

            // Números: copiar verbatim
            if ch.is_ascii_digit() {
                while pos < chars.len() && (chars[pos].is_ascii_digit() || chars[pos] == '_') {
                    out.push(chars[pos]);
                    pos += 1;
                }
                if pos + 1 < chars.len() && chars[pos] == '.' && chars[pos + 1].is_ascii_digit() {
                    out.push('.');
                    pos += 1;
                    while pos < chars.len() && (chars[pos].is_ascii_digit() || chars[pos] == '_') {
                        out.push(chars[pos]);
                        pos += 1;
                    }
                }
                first_word_on_line = false;
                continue;
            }

            // Palabra / keyword / identificador
            if is_ident_start(ch) {
                let start = pos;
                while pos < chars.len() && is_ident_continue(chars[pos]) {
                    pos += 1;
                }
                let word: String = chars[start..pos].iter().collect();

                if first_word_on_line {
                    first_word_on_line = false;
                    match word.as_str() {
                        "Lenguaje" | "lenguaje" | "Language" | "language" => {
                            expect_lang_literal = true;
                            match target {
                                Lang::Spanish => out.push_str("Lenguaje"),
                                Lang::English => out.push_str("Language"),
                            }
                            continue;
                        }
                        "Plataforma" | "plataforma" | "Platform" | "platform" => {
                            match target {
                                Lang::Spanish => out.push_str("Plataforma"),
                                Lang::English => out.push_str("Platform"),
                            }
                            continue;
                        }
                        "Memoria" | "memoria" | "Memory" | "memory" => {
                            expect_mem_literal = true;
                            match target {
                                Lang::Spanish => out.push_str("Memoria"),
                                Lang::English => out.push_str("Memory"),
                            }
                            continue;
                        }
                        "Registrar" | "registrar" | "Register" | "register" => {
                            match target {
                                Lang::Spanish => out.push_str("Registrar"),
                                Lang::English => out.push_str("Register"),
                            }
                            continue;
                        }
                        _ => {}
                    }
                }

                let kind = classify_keyword(&word, active_source_lang);
                if let Some(mapped_kw) = keyword_to_target(&kind, target) {
                    out.push_str(mapped_kw);
                } else if let Some(mapped_builtin) = translate_type_or_builtin(&word, target) {
                    out.push_str(mapped_builtin);
                } else {
                    out.push_str(&word);
                }
                continue;
            }

            out.push(ch);
            pos += 1;
            first_word_on_line = false;
        }

        if has_cr {
            out.push('\r');
        }
        out_lines.push(out);
    }

    let mut result = out_lines.join("\n");
    if had_trailing_newline {
        result.push('\n');
    }

    if !saw_lang_directive && target == Lang::English {
        result = format!("Language \"english\"\n{}", result);
    }

    Ok(result)
}
