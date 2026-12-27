use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use crate::core::{Diagnostic, Lang, Span};
use crate::fz::check_aabb;
use crate::sz::ZenShader;
use crate::vgz::{Framebuffer, WindowSpec};
use crate::z3d::Scene3D;

use super::collections::try_call_collection;
use super::exec::exec_block;
use super::{ControlFlow, Val, VmState};

pub(super) fn call_fn(
    callee: &str,
    args: Vec<Val>,
    span: Span,
    lang: Lang,
    state: &mut VmState,
) -> Result<Val, Diagnostic> {
    match callee {
        "longitud" | "len" => {
            let len = match args.first() {
                Some(Val::List(v)) => v.borrow().len() as i64,
                Some(Val::Map(m)) => m.borrow().len() as i64,
                Some(Val::Str(s)) => s.len() as i64,
                _ => 0,
            };
            return Ok(Val::Int(len));
        }
        "agregar_elemento" | "list_push" => {
            if let (Some(Val::List(rc)), Some(val)) = (args.first(), args.get(1)) {
                let mut v = rc.borrow_mut();
                v.push(val.clone());
                return Ok(Val::Int(v.len() as i64));
            }
            return Ok(Val::Int(0));
        }
        "sacar_elemento" | "list_pop" => {
            if let Some(Val::List(rc)) = args.first() {
                return Ok(rc.borrow_mut().pop().unwrap_or(Val::Int(0)));
            }
            return Ok(Val::Int(0));
        }
        "crear_escena" => {
            let name = args
                .first()
                .map(|v| v.display_str())
                .unwrap_or_else(|| "Escena".into());
            let _scene = Scene3D::new(&name);
            state
                .stdout
                .push(format!("[3DZ] Escena 3D lista: {}", name));
            return Ok(Val::Int(1));
        }
        "spawn_cube" => {
            let sz = args.first().map(|v| v.as_i64()).unwrap_or(1);
            state
                .stdout
                .push(format!("[3DZ] Cubo 3D creado (tamaño {})", sz));
            return Ok(Val::Int(sz));
        }
        "paso_fisica" => {
            let pos = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            let vel = args.get(1).map(|v| v.as_i64()).unwrap_or(0);
            let grav = args.get(2).map(|v| v.as_i64()).unwrap_or(-9);
            let dt = args.get(3).map(|v| v.as_i64()).unwrap_or(1);
            return Ok(Val::Int(pos + (vel + grav * dt) * dt));
        }
        "check_aabb" => {
            let ok = check_aabb(
                args.get(0).map(|v| v.as_i64()).unwrap_or(0),
                args.get(1).map(|v| v.as_i64()).unwrap_or(0),
                args.get(2).map(|v| v.as_i64()).unwrap_or(0),
                args.get(3).map(|v| v.as_i64()).unwrap_or(0),
                args.get(4).map(|v| v.as_i64()).unwrap_or(0),
                args.get(5).map(|v| v.as_i64()).unwrap_or(0),
                args.get(6).map(|v| v.as_i64()).unwrap_or(0),
                args.get(7).map(|v| v.as_i64()).unwrap_or(0),
            );
            return Ok(Val::Bool(ok));
        }
        "abrir_ventana" | "open_window" => {
            let w = args.get(0).map(|v| v.as_i64()).unwrap_or(320);
            let h = args.get(1).map(|v| v.as_i64()).unwrap_or(200);
            let t = args
                .get(2)
                .map(|v| v.display_str())
                .unwrap_or_else(|| "Zen".into());
            let win = WindowSpec::new(w, h, &t);
            state.framebuffer = Some(Framebuffer::new(w.max(1) as usize, h.max(1) as usize, &t));
            state.stdout.push(format!(
                "[VGZ] Ventana '{}' ({}x{}) inicializada (no_std framebuffer)",
                win.title, win.width, win.height
            ));
            return Ok(Val::Int(w * h));
        }
        "dibujar_rect" | "draw_rect" => {
            let x = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            let y = args.get(1).map(|v| v.as_i64()).unwrap_or(0);
            let w = args.get(2).map(|v| v.as_i64()).unwrap_or(10);
            let h = args.get(3).map(|v| v.as_i64()).unwrap_or(10);
            let r = args.get(4).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let g = args.get(5).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let b = args.get(6).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            if let Some(fb) = state.framebuffer.as_mut() {
                fb.fill_rect(x, y, w, h, r, g, b);
            }
            return Ok(Val::Int(1));
        }
        "dibujar_texto" | "draw_text" => {
            let x = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            let y = args.get(1).map(|v| v.as_i64()).unwrap_or(0);
            let text = args.get(2).map(|v| v.display_str()).unwrap_or_default();
            let scale = args.get(3).map(|v| v.as_i64()).unwrap_or(1);
            let r = args.get(4).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let g = args.get(5).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let b = args.get(6).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            if let Some(fb) = state.framebuffer.as_mut() {
                fb.draw_text(x, y, &text, scale, r, g, b);
            }
            return Ok(Val::Int(1));
        }
        "limpiar_ventana" | "clear_window" => {
            let r = args.get(0).map(|v| v.as_i64()).unwrap_or(11).clamp(0, 255) as u8;
            let g = args.get(1).map(|v| v.as_i64()).unwrap_or(15).clamp(0, 255) as u8;
            let b = args.get(2).map(|v| v.as_i64()).unwrap_or(23).clamp(0, 255) as u8;
            if let Some(fb) = state.framebuffer.as_mut() {
                fb.clear(r, g, b);
            }
            return Ok(Val::Int(1));
        }
        "leer_archivo" | "read_file" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            match std::fs::read_to_string(&path_str) {
                Ok(content) => return Ok(Val::Str(content)),
                Err(_) => return Ok(Val::Str(String::new())),
            }
        }
        "escribir_archivo" | "write_file" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let content = args.get(1).map(|v| v.display_str()).unwrap_or_default();
            match std::fs::write(&path_str, content) {
                Ok(_) => return Ok(Val::Int(1)),
                Err(_) => return Ok(Val::Int(0)),
            }
        }
        "existe_archivo" | "file_exists" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Bool(Path::new(&path_str).exists()));
        }
        "es_directorio" | "is_dir" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Bool(Path::new(&path_str).is_dir()));
        }
        "listar_dir" | "list_dir" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let mut names: Vec<String> = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&path_str) {
                for entry in entries.flatten() {
                    if let Some(name) = entry.file_name().to_str() {
                        names.push(name.to_string());
                    }
                }
            }
            names.sort();
            let vals: Vec<Val> = names.into_iter().map(Val::Str).collect();
            return Ok(Val::List(Rc::new(RefCell::new(vals))));
        }
        "crear_dir" | "create_dir" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            if path_str.is_empty() {
                return Ok(Val::Int(0));
            }
            match std::fs::create_dir_all(&path_str) {
                Ok(_) => return Ok(Val::Int(1)),
                Err(_) => return Ok(Val::Int(0)),
            }
        }
        "borrar_archivo" | "delete_file" => {
            let path_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let p = Path::new(&path_str);
            let ok = if p.is_dir() {
                std::fs::remove_dir(p).is_ok()
            } else {
                std::fs::remove_file(p).is_ok()
            };
            return Ok(Val::Int(if ok { 1 } else { 0 }));
        }
        "caracter_en" | "char_at" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let idx = args.get(1).map(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                if let Some(&b) = s.as_bytes().get(idx as usize) {
                    return Ok(Val::Int(b as i64));
                }
            }
            return Ok(Val::Int(0));
        }
        "longitud_cadena" | "string_len" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Int(s.len() as i64));
        }
        "subcadena" | "substring" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let bytes = s.as_bytes();
            let len = bytes.len() as i64;
            let start = args.get(1).map(|v| v.as_i64()).unwrap_or(0).clamp(0, len) as usize;
            let end = args
                .get(2)
                .map(|v| v.as_i64())
                .unwrap_or(len)
                .clamp(start as i64, len) as usize;
            let slice = String::from_utf8_lossy(&bytes[start..end]).into_owned();
            return Ok(Val::Str(slice));
        }
        "codigo_a_cadena" | "from_char_code" => {
            let code = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            let b = (code & 0xff) as u8;
            if b == 0 {
                return Ok(Val::Str(String::new()));
            }
            return Ok(Val::Str(String::from_utf8_lossy(&[b]).into_owned()));
        }
        "unir_textos" | "str_join" => {
            let mut out = String::new();
            if let Some(Val::List(rc)) = args.first() {
                for item in rc.borrow().iter() {
                    out.push_str(&item.display_str());
                }
            }
            return Ok(Val::Str(out));
        }
        "entero_a_cadena" | "int_to_str" => {
            let n = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            return Ok(Val::Str(n.to_string()));
        }
        "convertir_entero" | "parse_int" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Int(s.trim().parse::<i64>().unwrap_or(0)));
        }
        "decimal_a_cadena" | "float_to_str" => {
            let x = args.get(0).map(|v| v.as_f64()).unwrap_or(0.0);
            return Ok(Val::Str(Val::Float(x).display_str()));
        }
        "convertir_decimal" | "parse_float" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Float(s.trim().parse::<f64>().unwrap_or(0.0)));
        }
        "buscar_cadena" | "str_find" => {
            let hay = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let needle = args.get(1).map(|v| v.display_str()).unwrap_or_default();
            let start = args.get(2).map(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
            let hb = hay.as_bytes();
            let nb = needle.as_bytes();
            if nb.is_empty() {
                return Ok(Val::Int(if start <= hb.len() { start as i64 } else { -1 }));
            }
            if start >= hb.len() || nb.len() > hb.len() - start {
                return Ok(Val::Int(-1));
            }
            for i in start..=(hb.len() - nb.len()) {
                if &hb[i..i + nb.len()] == nb {
                    return Ok(Val::Int(i as i64));
                }
            }
            return Ok(Val::Int(-1));
        }
        "cantidad_args" | "argc" => {
            return Ok(Val::Int(state.cli_args.len() as i64));
        }
        "obtener_arg" | "argv" => {
            let idx = args.get(0).map(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                if let Some(a) = state.cli_args.get(idx as usize) {
                    return Ok(Val::Str(a.clone()));
                }
            }
            return Ok(Val::Str(String::new()));
        }
        "obtener_env" | "get_env" => {
            let key = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            if key.is_empty() {
                return Ok(Val::Str(String::new()));
            }
            return Ok(Val::Str(std::env::var(&key).unwrap_or_default()));
        }
        "leer_linea" | "read_line" => {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            while line.ends_with('\n') || line.ends_with('\r') {
                line.pop();
            }
            return Ok(Val::Str(line));
        }
        "mostrar_error" | "eprint" => {
            if let Some(v) = args.get(0) {
                eprintln!("{}", v.display_str());
            }
            return Ok(Val::Int(0));
        }
        "ejecutar_comando" | "run_command" => {
            let cmd_str = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            if cmd_str.is_empty() {
                return Ok(Val::Int(-1));
            }
            let status = if cfg!(windows) {
                Command::new("cmd").args(["/C", &cmd_str]).status()
            } else {
                Command::new("/bin/sh").args(["-c", &cmd_str]).status()
            };
            let code = match status {
                Ok(st) => st.code().unwrap_or(-1) as i64,
                Err(_) => -1,
            };
            return Ok(Val::Int(code));
        }
        "salir" | "exit_process" => {
            let code = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            state.early_exit = Some(code);
            return Ok(Val::Int(code));
        }
        "tiempo_ms" | "now_ms" => {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            return Ok(Val::Int(ms));
        }
        "llvm_compilar_ir_objeto" => {
            let ir = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            let obj = args.get(1).map(|v| v.display_str()).unwrap_or_default();
            let tri = args
                .get(2)
                .map(|v| v.display_str())
                .unwrap_or_else(|| "x86_64-unknown-linux-gnu".to_string());
            let flg = args.get(3).map(|v| v.as_i64()).unwrap_or(0);
            return Ok(Val::Int(crate::llvmz::vm_compile_ir_to_obj(&ir, &obj, &tri, flg)));
        }
        "llvm_version_nativa" => {
            return Ok(Val::Str(crate::llvmz::vm_native_llvm_version()));
        }
        "renderizar_ventana" | "render_window" => {
            if let Some(fb) = state.framebuffer.as_ref() {
                let bytes = fb.to_ppm_bytes();
                let _ = std::fs::write("vgz_frame.ppm", &bytes);
                state.stdout.push(format!(
                    "[VGZ] Frame renderizado ({}x{}, {} bytes -> vgz_frame.ppm)",
                    fb.width,
                    fb.height,
                    bytes.len()
                ));
            }
            return Ok(Val::Int(1));
        }
        "shader_basico" => {
            let sh = ZenShader::default_pbr("zen_pbr");
            let _wgsl = sh.to_wgsl();
            state
                .stdout
                .push("[SZ] Shader transpilado a WGSL/GLSL".to_string());
            return Ok(Val::Int(1));
        }
        "conectar_servidor" => {
            let port = args.first().map(|v| v.as_i64()).unwrap_or(8080);
            state
                .stdout
                .push(format!("[RZ] Endpoint listo en puerto {}", port));
            return Ok(Val::Int(port));
        }
        _ => {
            if let Some(res) = try_call_collection(callee, &args, span, lang, state)? {
                return Ok(res);
            }
        }
    }

    if let Some(st) = state.structs.get(callee).cloned() {
        let mut fields = HashMap::new();
        for (idx, field) in st.fields.iter().enumerate() {
            let val = args.get(idx).cloned().unwrap_or(Val::Int(0));
            fields.insert(field.name.clone(), val);
        }
        return Ok(Val::Struct {
            name: st.name.clone(),
            fields: Rc::new(RefCell::new(fields)),
        });
    }

    let f = state.functions.get(callee).cloned().ok_or_else(|| {
        let msg = match lang {
            Lang::Spanish => format!("Función '{}' no encontrada", callee),
            Lang::English => format!("Function '{}' not found", callee),
        };
        Diagnostic::new(span, lang, msg)
    })?;

    let mut local_env = HashMap::new();
    for (idx, param) in f.params.iter().enumerate() {
        let val = args.get(idx).cloned().unwrap_or(Val::Int(0));
        local_env.insert(param.name.clone(), val);
    }

    match exec_block(&f.body, &mut local_env, state)? {
        ControlFlow::Return(v) => Ok(v),
        ControlFlow::Break | ControlFlow::Continue | ControlFlow::None => {
            if let Some(code) = state.early_exit {
                Ok(Val::Int(code))
            } else {
                Ok(Val::Int(0))
            }
        }
    }
}
