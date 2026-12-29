use std::cell::RefCell;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use super::{Val, VmState};

pub(super) fn try_call_io_builtin(
    callee: &str,
    args: &[Val],
    state: &mut VmState,
) -> Option<Val> {
    let val = match callee {
        "leer_archivo" | "read_file" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            match std::fs::read_to_string(path_str) {
                Ok(content) => Val::Str(Rc::from(content)),
                Err(_) => Val::Str(Rc::clone(&state.empty_str)),
            }
        }
        "escribir_archivo" | "write_file" => {
            let owned_p;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_p = v.display_str();
                    owned_p.as_str()
                }
                None => "",
            };
            let owned_c;
            let content = match args.get(1) {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_c = v.display_str();
                    owned_c.as_str()
                }
                None => "",
            };
            match std::fs::write(path_str, content) {
                Ok(_) => Val::Int(1),
                Err(_) => Val::Int(0),
            }
        }
        "existe_archivo" | "file_exists" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            Val::Bool(Path::new(path_str).exists())
        }
        "es_directorio" | "is_dir" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            Val::Bool(Path::new(path_str).is_dir())
        }
        "listar_dir" | "list_dir" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            let mut names: Vec<String> = Vec::new();
            if let Ok(entries) = std::fs::read_dir(path_str) {
                for entry in entries.flatten() {
                    if let Some(name) = entry.file_name().to_str() {
                        names.push(name.to_string());
                    }
                }
            }
            names.sort();
            let vals: Vec<Val> = names.into_iter().map(|s| Val::Str(Rc::from(s))).collect();
            Val::List(Rc::new(RefCell::new(vals)))
        }
        "crear_dir" | "create_dir" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            if path_str.is_empty() {
                return Some(Val::Int(0));
            }
            match std::fs::create_dir_all(path_str) {
                Ok(_) => Val::Int(1),
                Err(_) => Val::Int(0),
            }
        }
        "borrar_archivo" | "delete_file" => {
            let owned;
            let path_str = match args.first() {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            let p = Path::new(path_str);
            let ok = if p.is_dir() {
                std::fs::remove_dir(p).is_ok()
            } else {
                std::fs::remove_file(p).is_ok()
            };
            Val::Int(if ok { 1 } else { 0 })
        }
        "caracter_en" | "char_at" => {
            let idx = args.get(1).map(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                let owned;
                let s = match args.first() {
                    Some(Val::Str(st)) => st.as_ref(),
                    Some(v) => {
                        owned = v.display_str();
                        owned.as_str()
                    }
                    None => "",
                };
                if let Some(&b) = s.as_bytes().get(idx as usize) {
                    return Some(Val::Int(b as i64));
                }
            }
            Val::Int(0)
        }
        "longitud_cadena" | "string_len" => {
            let len = match args.first() {
                Some(Val::Str(st)) => st.len(),
                Some(v) => v.display_str().len(),
                None => 0,
            };
            Val::Int(len as i64)
        }
        "subcadena" | "substring" => {
            let start_raw = args.get(1).map(|v| v.as_i64()).unwrap_or(0);
            let end_opt = args.get(2).map(|v| v.as_i64());
            if let Some(Val::Str(st)) = args.first() {
                let len = st.len() as i64;
                let start = start_raw.clamp(0, len) as usize;
                let end = end_opt.unwrap_or(len).clamp(start as i64, len) as usize;
                if start == 0 && end == st.len() {
                    return Some(Val::Str(Rc::clone(st)));
                }
                if start == end {
                    return Some(Val::Str(Rc::clone(&state.empty_str)));
                }
                let slice = String::from_utf8_lossy(&st.as_bytes()[start..end]);
                return Some(Val::Str(Rc::from(slice.as_ref())));
            }
            let owned = args.first().map(|v| v.display_str()).unwrap_or_default();
            let bytes = owned.as_bytes();
            let len = bytes.len() as i64;
            let start = start_raw.clamp(0, len) as usize;
            let end = end_opt.unwrap_or(len).clamp(start as i64, len) as usize;
            if start == end {
                return Some(Val::Str(Rc::clone(&state.empty_str)));
            }
            let slice = String::from_utf8_lossy(&bytes[start..end]);
            Val::Str(Rc::from(slice.as_ref()))
        }
        "codigo_a_cadena" | "from_char_code" => {
            let code = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            let b = (code & 0xff) as u8;
            if (b as usize) < state.ascii_chars.len() {
                return Some(Val::Str(Rc::clone(&state.ascii_chars[b as usize])));
            }
            let buf = [b];
            let slice = String::from_utf8_lossy(&buf);
            Val::Str(Rc::from(slice.as_ref()))
        }
        "unir_textos" | "str_join" => {
            let mut out = String::new();
            if let Some(Val::List(rc)) = args.first() {
                let items = rc.borrow();
                let mut total = 0usize;
                for item in items.iter() {
                    if let Val::Str(s) = item {
                        total += s.len();
                    }
                }
                out.reserve(total);
                for item in items.iter() {
                    match item {
                        Val::Str(s) => out.push_str(s),
                        other => out.push_str(&other.display_str()),
                    }
                }
            }
            if out.is_empty() {
                return Some(Val::Str(Rc::clone(&state.empty_str)));
            }
            Val::Str(Rc::from(out))
        }
        "entero_a_cadena" | "int_to_str" => {
            let n = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            Val::Str(Rc::from(n.to_string()))
        }
        "convertir_entero" | "parse_int" => {
            let owned;
            let s = match args.first() {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            Val::Int(s.trim().parse::<i64>().unwrap_or(0))
        }
        "decimal_a_cadena" | "float_to_str" => {
            let x = args.get(0).map(|v| v.as_f64()).unwrap_or(0.0);
            Val::Str(Rc::from(Val::Float(x).display_str()))
        }
        "convertir_decimal" | "parse_float" => {
            let owned;
            let s = match args.first() {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            Val::Float(s.trim().parse::<f64>().unwrap_or(0.0))
        }
        "buscar_cadena" | "str_find" => {
            let owned_h;
            let hay = match args.first() {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned_h = v.display_str();
                    owned_h.as_str()
                }
                None => "",
            };
            let owned_n;
            let needle = match args.get(1) {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned_n = v.display_str();
                    owned_n.as_str()
                }
                None => "",
            };
            let start = args.get(2).map(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
            let hb = hay.as_bytes();
            let nb = needle.as_bytes();
            if nb.is_empty() {
                return Some(Val::Int(if start <= hb.len() { start as i64 } else { -1 }));
            }
            if start >= hb.len() || nb.len() > hb.len() - start {
                return Some(Val::Int(-1));
            }
            if let Some(pos) = hay[start..].find(needle) {
                return Some(Val::Int((start + pos) as i64));
            }
            Val::Int(-1)
        }
        "cantidad_args" | "argc" => Val::Int(state.cli_args.len() as i64),
        "obtener_arg" | "argv" => {
            let idx = args.get(0).map(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                if let Some(a) = state.cli_args.get(idx as usize) {
                    return Some(Val::Str(Rc::from(a.as_str())));
                }
            }
            Val::Str(Rc::clone(&state.empty_str))
        }
        "obtener_env" | "get_env" => {
            let owned;
            let key = match args.get(0) {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            if key.is_empty() {
                return Some(Val::Str(Rc::clone(&state.empty_str)));
            }
            match std::env::var(key) {
                Ok(val) => Val::Str(Rc::from(val)),
                Err(_) => Val::Str(Rc::clone(&state.empty_str)),
            }
        }
        "leer_linea" | "read_line" => {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            while line.ends_with('\n') || line.ends_with('\r') {
                line.pop();
            }
            Val::Str(Rc::from(line))
        }
        "mostrar_error" | "eprint" => {
            if let Some(v) = args.get(0) {
                eprintln!("{}", v.display_str());
            }
            Val::Int(0)
        }
        "ejecutar_comando" | "run_command" => {
            let owned;
            let cmd_str = match args.get(0) {
                Some(Val::Str(st)) => st.as_ref(),
                Some(v) => {
                    owned = v.display_str();
                    owned.as_str()
                }
                None => "",
            };
            if cmd_str.is_empty() {
                return Some(Val::Int(-1));
            }
            let status = if cfg!(windows) {
                Command::new("cmd").args(["/C", cmd_str]).status()
            } else {
                Command::new("/bin/sh").args(["-c", cmd_str]).status()
            };
            let code = match status {
                Ok(st) => st.code().unwrap_or(-1) as i64,
                Err(_) => -1,
            };
            Val::Int(code)
        }
        "salir" | "exit_process" => {
            let code = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            state.early_exit = Some(code);
            Val::Int(code)
        }
        "tiempo_ms" | "now_ms" => {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            Val::Int(ms)
        }
        "llvm_compilar_ir_objeto" => {
            let owned_ir;
            let ir = match args.get(0) {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_ir = v.display_str();
                    owned_ir.as_str()
                }
                None => "",
            };
            let owned_obj;
            let obj = match args.get(1) {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_obj = v.display_str();
                    owned_obj.as_str()
                }
                None => "",
            };
            let owned_tri;
            let tri = match args.get(2) {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_tri = v.display_str();
                    owned_tri.as_str()
                }
                None => "x86_64-unknown-linux-gnu",
            };
            let flg = args.get(3).map(|v| v.as_i64()).unwrap_or(0);
            Val::Int(crate::llvmz::vm_compile_ir_to_obj(ir, obj, tri, flg))
        }
        "llvm_version_nativa" => {
            Val::Str(Rc::from(crate::llvmz::vm_native_llvm_version()))
        }
        _ => return None,
    };
    Some(val)
}
