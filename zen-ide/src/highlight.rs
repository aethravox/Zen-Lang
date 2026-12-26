use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui;

pub(crate) fn highlight_zen_code(
    code: &str,
    wrap_width: f32,
    _style: &egui::Style,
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

    let push = |job: &mut egui::text::LayoutJob, s: &str, color: egui::Color32| {
        if !s.is_empty() {
            job.append(
                s,
                0.0,
                egui::TextFormat {
                    font_id: font.clone(),
                    color,
                    ..Default::default()
                },
            );
        }
    };

    for (line_idx, line) in code.split('\n').enumerate() {
        if line_idx > 0 {
            push(&mut job, "\n", col_default);
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let ch = line[i..].chars().next().unwrap();
            if ch == '#' {
                push(&mut job, &line[i..], col_comment);
                break;
            }
            if ch == '"' {
                let start = i;
                i += 1;
                let mut esc = false;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    i += c.len_utf8();
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        break;
                    }
                }
                push(&mut job, &line[start..i], col_str);
                continue;
            }
            if ch.is_ascii_digit() {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                push(&mut job, &line[start..i], col_num);
                continue;
            }
            if ch.is_alphabetic() || ch == '_' {
                let start = i;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let word = &line[start..i];
                let color = match word {
                    "Lenguaje" | "Language" | "Plataforma" | "Platform" | "Memoria" | "Memory" => {
                        col_dir
                    }
                    "funcion" | "fn" | "estructura" | "struct" | "si" | "if" | "sino" | "else"
                    | "mientras" | "while" | "para" | "for" | "en" | "in" | "retornar"
                    | "return" | "imprimir" | "mostrar" | "print" | "importar" | "import"
                    | "asignar" | "alloc" | "liberar" | "free" | "manual" | "y" | "o" | "no"
                    | "and" | "or" | "not" | "verdadero" | "falso" | "true" | "false"
                    | "dep" | "paquete" | "package" | "nombre" | "name" | "version"
                    | "entrada" | "entry" | "ruta" | "path" | "git" | "keystore" => col_kw,
                    "entero" | "int" | "i64" | "decimal" | "float" | "f64" | "texto" | "str"
                    | "string" | "booleano" | "bool" | "lista" | "list" | "puntero" | "ptr"
                    | "vacio" | "void" => col_type,
                    _ => col_default,
                };
                push(&mut job, word, color);
                continue;
            }
            let next_i = i + ch.len_utf8();
            push(&mut job, &line[i..next_i], col_default);
            i = next_i;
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
