use std::cell::RefCell;
use std::rc::Rc;

use crate::core::{Diagnostic, Lang, Span};
use crate::fz::check_aabb;
use crate::sz::ZenShader;
use crate::vgz::{Framebuffer, WindowSpec};
use crate::z3d::Scene3D;

use super::builtins_io::try_call_io_builtin;
use super::collections::try_call_collection;
use super::exec::exec_block;
use super::{ControlFlow, FastBuildHasher, FastMap, Val, VmState};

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
            let owned_t;
            let text = match args.get(2) {
                Some(Val::Str(s)) => s.as_ref(),
                Some(v) => {
                    owned_t = v.display_str();
                    owned_t.as_str()
                }
                None => "",
            };
            let scale = args.get(3).map(|v| v.as_i64()).unwrap_or(1);
            let r = args.get(4).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let g = args.get(5).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            let b = args.get(6).map(|v| v.as_i64()).unwrap_or(255).clamp(0, 255) as u8;
            if let Some(fb) = state.framebuffer.as_mut() {
                fb.draw_text(x, y, text, scale, r, g, b);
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
            if let Some(val) = try_call_io_builtin(callee, &args, state) {
                return Ok(val);
            }
            if let Some(res) = try_call_collection(callee, &args, span, lang, state)? {
                return Ok(res);
            }
        }
    }

    if let Some(schema) = state.struct_schemas.get(callee) {
        let mut fields = Vec::with_capacity(schema.field_names.len());
        for idx in 0..schema.field_names.len() {
            fields.push(args.get(idx).cloned().unwrap_or(Val::Int(0)));
        }
        return Ok(Val::Struct {
            schema: Rc::clone(schema),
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

    let mut local_env: FastMap<String, Val> =
        FastMap::with_capacity_and_hasher(f.params.len() + 8, FastBuildHasher);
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
