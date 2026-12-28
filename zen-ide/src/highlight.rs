use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui;

pub(crate) fn highlight_zen_code(
    code: &str,
    wrap_width: f32,
    _style: &egui::Style,
    error_span: Option<(usize, usize, usize)>,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let font = egui::FontId::monospace(13.5);
    let col_default = egui::Color32::from_rgb(226, 232, 240);
    let col_kw = egui::Color32::from_rgb(52, 211, 153);
    let col_dir = egui::Color32::from_rgb(251, 191, 36);
    let col_type = egui::Color32::from_rgb(56, 189, 248);
    let col_str = egui::Color32::from_rgb(244, 114, 182);
    let col_comment = egui::Color32::from_rgb(100, 116, 139);
    let col_num = egui::Color32::from_rgb(167, 139, 250);
    let col_err_line_bg = egui::Color32::from_rgb(45, 16, 24);
    let col_err_tok_bg = egui::Color32::from_rgb(90, 24, 34);
    let err_stroke = egui::Stroke::new(1.6, egui::Color32::from_rgb(248, 113, 113));

    let push_seg = |job: &mut egui::text::LayoutJob,
                    s: &str,
                    color: egui::Color32,
                    line_1: usize,
                    col_1: usize| {
        if s.is_empty() {
            return;
        }
        let mut bg = egui::Color32::TRANSPARENT;
        let mut underline = egui::Stroke::NONE;
        if let Some((err_line, err_col, err_len)) = error_span {
            if line_1 == err_line {
                bg = col_err_line_bg;
                let seg_chars = s.chars().count();
                let seg_end = col_1 + seg_chars;
                let err_end = err_col + err_len.max(1);
                if col_1 < err_end && seg_end > err_col {
                    bg = col_err_tok_bg;
                    underline = err_stroke;
                }
            }
        }
        job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                background: bg,
                underline,
                ..Default::default()
            },
        );
    };

    for (line_idx, line) in code.split('\n').enumerate() {
        let line_1 = line_idx + 1;
        if line_idx > 0 {
            job.append(
                "\n",
                0.0,
                egui::TextFormat {
                    font_id: font.clone(),
                    color: col_default,
                    ..Default::default()
                },
            );
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut col_1 = 1usize;
        while i < bytes.len() {
            let ch = line[i..].chars().next().unwrap();
            if ch == '#' || (ch == '/' && line[i..].starts_with("//")) {
                let seg = &line[i..];
                push_seg(&mut job, seg, col_comment, line_1, col_1);
                break;
            }
            if ch == '"' || ch == '\'' {
                let quote = ch;
                let start = i;
                let start_col = col_1;
                i += 1;
                col_1 += 1;
                let mut esc = false;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    i += c.len_utf8();
                    col_1 += 1;
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == quote {
                        break;
                    }
                }
                push_seg(&mut job, &line[start..i], col_str, line_1, start_col);
                continue;
            }
            if ch.is_ascii_digit() {
                let start = i;
                let start_col = col_1;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                    col_1 += 1;
                }
                push_seg(&mut job, &line[start..i], col_num, line_1, start_col);
                continue;
            }
            if ch.is_alphabetic() || ch == '_' {
                let start = i;
                let start_col = col_1;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' {
                        i += c.len_utf8();
                        col_1 += 1;
                    } else {
                        break;
                    }
                }
                let word = &line[start..i];
                let color = match word {
                    "Lenguaje" | "lenguaje" | "Language" | "language" | "Plataforma"
                    | "plataforma" | "Platform" | "platform" | "Memoria" | "memoria"
                    | "Memory" | "memory" | "Registrar" | "registrar" | "Register"
                    | "register" => col_dir,
                    "funcion" | "función" | "fn" | "estructura" | "struct" | "enumeracion"
                    | "enumeración" | "enum" | "elegir" | "match" | "sea" | "let"
                    | "impl" | "implementar" | "rasgo" | "trait" | "tipo" | "type"
                    | "publico" | "público" | "pub" | "si" | "if" | "sino" | "else"
                    | "mientras" | "while" | "para" | "for" | "en" | "in" | "retornar"
                    | "return" | "romper" | "break" | "continuar" | "continue"
                    | "imprimir" | "mostrar" | "print" | "importar" | "import"
                    | "asignar" | "alloc" | "liberar" | "free" | "manual" | "y" | "o" | "no"
                    | "and" | "or" | "not" | "verdadero" | "falso" | "true" | "false"
                    | "dep" | "paquete" | "package" | "nombre" | "name" | "version"
                    | "entrada" | "entry" | "ruta" | "path" | "git" | "keystore" => col_kw,
                    "entero" | "int" | "i64" | "decimal" | "float" | "f64" | "texto" | "str"
                    | "string" | "booleano" | "bool" | "lista" | "list" | "mapa" | "map"
                    | "puntero" | "ptr" | "vacio" | "vacío" | "void" => col_type,
                    _ => col_default,
                };
                push_seg(&mut job, word, color, line_1, start_col);
                continue;
            }
            let next_i = i + ch.len_utf8();
            push_seg(&mut job, &line[i..next_i], col_default, line_1, col_1);
            i = next_i;
            col_1 += 1;
        }
    }

    job
}

pub(crate) fn scan_project_files(
    root: &Path,
    cur: &Path,
    out_files: &mut Vec<(String, PathBuf)>,
    out_keystores: &mut Vec<String>,
) {
    let entries = match fs::read_dir(cur) {
        Ok(e) => e,
        Err(_) => return,
    };
    for ent in entries.flatten() {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || name == "zentarget"
            || name == "target"
            || name == "node_modules"
        {
            continue;
        }
        if path.is_dir() {
            scan_project_files(root, &path, out_files, out_keystores);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if name.ends_with(".zen") || name.ends_with(".mz") || name == "Zen.lock" {
                out_files.push((rel, path));
            } else if name.ends_with(".keystore") || name.ends_with(".jks") || name.ends_with(".p12") {
                out_keystores.push(rel);
            }
        }
    }
}

pub(crate) fn collect_zentarget_artifacts(
    root: &Path,
    cur: &Path,
    out: &mut Vec<(String, u64)>,
) {
    let entries = match fs::read_dir(cur) {
        Ok(e) => e,
        Err(_) => return,
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_zentarget_artifacts(root, &p, out);
        } else if let Ok(meta) = p.metadata() {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((format!("zentarget/{}", rel), meta.len()));
        }
    }
}
