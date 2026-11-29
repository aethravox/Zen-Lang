// VMZ — Máquina Virtual de Zen
// Ejecución directa con soporte bilingüe, Memoria auto/manual, estructuras, listas, bucles para/for y VGZ.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use crate::core::{
    BinOp, Diagnostic, Expr, FunctionDecl, Lang, MemoryMode, Program, Span, Stmt, StructDecl,
    UnaryOp,
};
use crate::fz::check_aabb;
use crate::sz::ZenShader;
use crate::vgz::{Framebuffer, WindowSpec};
use crate::z3d::Scene3D;

#[derive(Debug, Clone)]
pub enum Val {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Ptr(usize),
    List(Rc<RefCell<Vec<Val>>>),
    Struct {
        name: String,
        fields: Rc<RefCell<HashMap<String, Val>>>,
    },
    Void,
}

impl Val {
    pub fn display_str(&self) -> String {
        match self {
            Val::Int(n) => n.to_string(),
            Val::Float(f) => format!("{}", f),
            Val::Bool(b) => b.to_string(),
            Val::Str(s) => s.clone(),
            Val::Ptr(addr) => format!("0x{:x}", addr),
            Val::List(items) => {
                let items_ref = items.borrow();
                let parts: Vec<String> = items_ref.iter().map(|i| i.display_str()).collect();
                format!("[{}]", parts.join(", "))
            }
            Val::Struct { name, fields } => {
                let map = fields.borrow();
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let parts: Vec<String> = keys
                    .into_iter()
                    .map(|k| format!("{}: {}", k, map[k].display_str()))
                    .collect();
                format!("{}({})", name, parts.join(", "))
            }
            Val::Void => String::new(),
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Val::Bool(b) => *b,
            Val::Int(n) => *n != 0,
            Val::Float(f) => *f != 0.0,
            Val::Str(s) => !s.is_empty(),
            Val::Ptr(p) => *p != 0,
            Val::List(v) => !v.borrow().is_empty(),
            Val::Struct { .. } => true,
            Val::Void => false,
        }
    }

    pub fn as_i64(&self) -> i64 {
        match self {
            Val::Int(n) => *n,
            Val::Float(f) => *f as i64,
            Val::Bool(b) => {
                if *b {
                    1
                } else {
                    0
                }
            }
            Val::Ptr(p) => *p as i64,
            Val::List(v) => v.borrow().len() as i64,
            _ => 0,
        }
    }

    pub fn as_f64(&self) -> f64 {
        match self {
            Val::Float(f) => *f,
            Val::Int(n) => *n as f64,
            Val::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}

#[derive(Debug)]
pub struct VmResult {
    pub stdout: Vec<String>,
    pub exit_val: Val,
    pub steps: usize,
    pub manual_allocs: usize,
    pub manual_frees: usize,
    pub leaks_detected: usize,
    pub framebuffer: Option<Framebuffer>,
}

struct VmState {
    functions: HashMap<String, Rc<FunctionDecl>>,
    structs: HashMap<String, Rc<StructDecl>>,
    stdout: Vec<String>,
    steps: usize,
    mem_mode: MemoryMode,
    next_ptr: usize,
    live_allocs: HashMap<usize, usize>,
    freed_ptrs: HashSet<usize>,
    manual_allocs: usize,
    manual_frees: usize,
    framebuffer: Option<Framebuffer>,
    cli_args: Vec<String>,
    early_exit: Option<i64>,
    max_steps: usize,
}

enum ControlFlow {
    None,
    Return(Val),
    Break,
    Continue,
}

pub fn execute_programs(programs: &[Program]) -> Result<VmResult, Diagnostic> {
    execute_programs_with_args(programs, &[])
}

pub fn execute_programs_with_args(
    programs: &[Program],
    cli_args: &[String],
) -> Result<VmResult, Diagnostic> {
    execute_programs_with_args_and_limit(programs, cli_args, 50_000_000)
}

pub fn execute_programs_with_args_and_limit(
    programs: &[Program],
    cli_args: &[String],
    max_steps: usize,
) -> Result<VmResult, Diagnostic> {
    let mut functions = HashMap::new();
    let mut structs = HashMap::new();
    for prog in programs {
        for s in &prog.structs {
            structs.insert(s.name.clone(), Rc::new(s.clone()));
        }
        for f in &prog.functions {
            functions.insert(f.name.clone(), Rc::new(f.clone()));
        }
    }

    let mut state = VmState {
        functions,
        structs,
        stdout: Vec::new(),
        steps: 0,
        mem_mode: MemoryMode::Auto,
        next_ptr: 0x1000,
        live_allocs: HashMap::new(),
        freed_ptrs: HashSet::new(),
        manual_allocs: 0,
        manual_frees: 0,
        framebuffer: None,
        cli_args: cli_args.to_vec(),
        early_exit: None,
        max_steps,
    };

    let mut env: HashMap<String, Val> = HashMap::new();
    let mut exit_val = Val::Int(0);

    for prog in programs {
        state.mem_mode = prog.initial_memory;
        match exec_block(&prog.top_stmts, &mut env, &mut state)? {
            ControlFlow::Return(v) => {
                exit_val = v;
                break;
            }
            ControlFlow::Break | ControlFlow::Continue | ControlFlow::None => {}
        }
        if let Some(code) = state.early_exit {
            exit_val = Val::Int(code);
            break;
        }
    }

    if state.early_exit.is_none() {
        let entry_fn = if state.functions.contains_key("principal") {
            Some("principal".to_string())
        } else if state.functions.contains_key("main") {
            Some("main".to_string())
        } else {
            None
        };

        if let Some(fn_name) = entry_fn {
            exit_val = call_fn(&fn_name, vec![], Span::dummy(), Lang::Spanish, &mut state)?;
            if let Some(code) = state.early_exit {
                exit_val = Val::Int(code);
            }
        }
    }

    let leaks_detected = state.live_allocs.len();
    Ok(VmResult {
        stdout: state.stdout,
        exit_val,
        steps: state.steps,
        manual_allocs: state.manual_allocs,
        manual_frees: state.manual_frees,
        leaks_detected,
        framebuffer: state.framebuffer,
    })
}

fn exec_block(
    stmts: &[Stmt],
    env: &mut HashMap<String, Val>,
    state: &mut VmState,
) -> Result<ControlFlow, Diagnostic> {
    for stmt in stmts {
        if let Some(code) = state.early_exit {
            return Ok(ControlFlow::Return(Val::Int(code)));
        }
        state.steps += 1;
        if state.steps > state.max_steps {
            return Err(Diagnostic::new(
                stmt.span(),
                Lang::Spanish,
                "Límite de pasos de ejecución excedido en VMZ (posible bucle infinito)",
            ));
        }
        match stmt {
            Stmt::LanguageSwitch { .. }
            | Stmt::PlatformDirective { .. }
            | Stmt::RegisterDirective { .. } => {}
            Stmt::MemorySwitch { mode, .. } => {
                state.mem_mode = *mode;
            }
            Stmt::ManualBlock { body, .. } => {
                let prev = state.mem_mode;
                state.mem_mode = MemoryMode::Manual;
                let cf = exec_block(body, env, state)?;
                state.mem_mode = prev;
                match cf {
                    ControlFlow::Return(_) | ControlFlow::Break | ControlFlow::Continue => {
                        return Ok(cf);
                    }
                    ControlFlow::None => {}
                }
            }
            Stmt::Assign { name, value, .. } => {
                let val = eval_expr(value, env, state)?;
                env.insert(name.clone(), val);
            }
            Stmt::IndexAssign {
                target,
                index,
                value,
                span,
                lang,
            } => {
                let tval = eval_expr(target, env, state)?;
                let ival = eval_expr(index, env, state)?.as_i64();
                let new_val = eval_expr(value, env, state)?;
                if let Val::List(rc) = tval {
                    let mut items = rc.borrow_mut();
                    if ival < 0 || (ival as usize) >= items.len() {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "Índice {} fuera de rango al asignar (longitud {})",
                                ival,
                                items.len()
                            ),
                            Lang::English => format!(
                                "Index {} out of bounds on assignment (length {})",
                                ival,
                                items.len()
                            ),
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                    items[ival as usize] = new_val;
                } else {
                    let msg = match lang {
                        Lang::Spanish => "Solo se puede asignar por índice en una lista",
                        Lang::English => "Index assignment requires a list",
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Stmt::FieldAssign {
                target,
                field,
                value,
                span,
                lang,
            } => {
                let tval = eval_expr(target, env, state)?;
                let new_val = eval_expr(value, env, state)?;
                if let Val::Struct { fields, .. } = tval {
                    fields.borrow_mut().insert(field.clone(), new_val);
                } else {
                    let msg = match lang {
                        Lang::Spanish => "Asignación de campo '.' requiere una estructura",
                        Lang::English => "Field assignment '.' requires a struct",
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Stmt::Print { value, .. } => {
                let val = eval_expr(value, env, state)?;
                state.stdout.push(val.display_str());
            }
            Stmt::Return { value, .. } => {
                let val = match value {
                    Some(e) => eval_expr(e, env, state)?,
                    None => Val::Void,
                };
                return Ok(ControlFlow::Return(val));
            }
            Stmt::Break { .. } => return Ok(ControlFlow::Break),
            Stmt::Continue { .. } => return Ok(ControlFlow::Continue),
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                let c = eval_expr(cond, env, state)?;
                if c.as_bool() {
                    let cf = exec_block(then_body, env, state)?;
                    match cf {
                        ControlFlow::Return(_) | ControlFlow::Break | ControlFlow::Continue => {
                            return Ok(cf);
                        }
                        ControlFlow::None => {}
                    }
                } else if !else_body.is_empty() {
                    let cf = exec_block(else_body, env, state)?;
                    match cf {
                        ControlFlow::Return(_) | ControlFlow::Break | ControlFlow::Continue => {
                            return Ok(cf);
                        }
                        ControlFlow::None => {}
                    }
                }
            }
            Stmt::While { cond, body, .. } => {
                while eval_expr(cond, env, state)?.as_bool() {
                    if let Some(code) = state.early_exit {
                        return Ok(ControlFlow::Return(Val::Int(code)));
                    }
                    match exec_block(body, env, state)? {
                        ControlFlow::Return(v) => return Ok(ControlFlow::Return(v)),
                        ControlFlow::Break => break,
                        ControlFlow::Continue | ControlFlow::None => {}
                    }
                }
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                ..
            } => {
                let s_val = eval_expr(start, env, state)?.as_i64();
                let e_val = eval_expr(end, env, state)?.as_i64();
                for idx in s_val..e_val {
                    if let Some(code) = state.early_exit {
                        return Ok(ControlFlow::Return(Val::Int(code)));
                    }
                    env.insert(var.clone(), Val::Int(idx));
                    match exec_block(body, env, state)? {
                        ControlFlow::Return(v) => return Ok(ControlFlow::Return(v)),
                        ControlFlow::Break => break,
                        ControlFlow::Continue | ControlFlow::None => {}
                    }
                }
            }
            Stmt::Free { target, span, lang } => {
                let val = eval_expr(target, env, state)?;
                if let Val::Ptr(addr) = val {
                    if state.freed_ptrs.contains(&addr) {
                        let msg = match lang {
                            Lang::Spanish => format!("VMZ: Doble liberación en 0x{:x}", addr),
                            Lang::English => format!("VMZ: Double-free at 0x{:x}", addr),
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                    state.live_allocs.remove(&addr);
                    state.freed_ptrs.insert(addr);
                    state.manual_frees += 1;
                }
            }
            Stmt::ExprStmt { expr, .. } => {
                eval_expr(expr, env, state)?;
            }
        }
    }
    Ok(ControlFlow::None)
}

fn eval_expr(
    expr: &Expr,
    env: &mut HashMap<String, Val>,
    state: &mut VmState,
) -> Result<Val, Diagnostic> {
    if let Some(code) = state.early_exit {
        return Ok(Val::Int(code));
    }
    match expr {
        Expr::Int(v, _) => Ok(Val::Int(*v)),
        Expr::Float(v, _) => Ok(Val::Float(*v)),
        Expr::Bool(v, _) => Ok(Val::Bool(*v)),
        Expr::Str(v, _) => Ok(Val::Str(v.clone())),
        Expr::Var(name, span) => env.get(name).cloned().ok_or_else(|| {
            Diagnostic::new(
                *span,
                Lang::Spanish,
                format!("Variable '{}' no definida", name),
            )
        }),
        Expr::ListLit(items, _) => {
            let mut vals = Vec::with_capacity(items.len());
            for item in items {
                vals.push(eval_expr(item, env, state)?);
            }
            Ok(Val::List(Rc::new(RefCell::new(vals))))
        }
        Expr::Index {
            target,
            index,
            span,
        } => {
            let tval = eval_expr(target, env, state)?;
            let ival = eval_expr(index, env, state)?.as_i64();
            if let Val::List(rc) = tval {
                let items = rc.borrow();
                if ival < 0 || (ival as usize) >= items.len() {
                    return Err(Diagnostic::new(
                        *span,
                        Lang::Spanish,
                        format!("Índice {} fuera de rango (longitud {})", ival, items.len()),
                    ));
                }
                Ok(items[ival as usize].clone())
            } else {
                Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    "Solo se puede indexar una lista",
                ))
            }
        }
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => {
            let tval = eval_expr(target, env, state)?;
            if let Val::Struct { name, fields } = tval {
                fields.borrow().get(field).cloned().ok_or_else(|| {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("Campo '{}' no existe en estructura '{}'", field, name)
                        }
                        Lang::English => {
                            format!("Field '{}' does not exist on struct '{}'", field, name)
                        }
                    };
                    Diagnostic::new(*span, *lang, msg)
                })
            } else {
                Err(Diagnostic::new(
                    *span,
                    *lang,
                    "Acceso '.' requiere una estructura",
                ))
            }
        }
        Expr::Alloc { size, .. } => {
            let sz = eval_expr(size, env, state)?.as_i64().max(1) as usize;
            let addr = state.next_ptr;
            state.next_ptr += sz.max(8);
            state.live_allocs.insert(addr, sz);
            state.manual_allocs += 1;
            Ok(Val::Ptr(addr))
        }
        Expr::Unary { op, expr, .. } => {
            let v = eval_expr(expr, env, state)?;
            match op {
                UnaryOp::Neg => match v {
                    Val::Float(f) => Ok(Val::Float(-f)),
                    other => Ok(Val::Int(-other.as_i64())),
                },
                UnaryOp::Not => Ok(Val::Bool(!v.as_bool())),
            }
        }
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => {
            if *op == BinOp::And {
                let l = eval_expr(left, env, state)?;
                if !l.as_bool() {
                    return Ok(Val::Bool(false));
                }
                let r = eval_expr(right, env, state)?;
                return Ok(Val::Bool(r.as_bool()));
            }
            if *op == BinOp::Or {
                let l = eval_expr(left, env, state)?;
                if l.as_bool() {
                    return Ok(Val::Bool(true));
                }
                let r = eval_expr(right, env, state)?;
                return Ok(Val::Bool(r.as_bool()));
            }
            let l = eval_expr(left, env, state)?;
            let r = eval_expr(right, env, state)?;
            match op {
                BinOp::Add => match (&l, &r) {
                    (Val::Str(a), b) => Ok(Val::Str(format!("{}{}", a, b.display_str()))),
                    (a, Val::Str(b)) => Ok(Val::Str(format!("{}{}", a.display_str(), b))),
                    (Val::Float(_), _) | (_, Val::Float(_)) => {
                        Ok(Val::Float(l.as_f64() + r.as_f64()))
                    }
                    _ => Ok(Val::Int(l.as_i64() + r.as_i64())),
                },
                BinOp::Sub => match (&l, &r) {
                    (Val::Float(_), _) | (_, Val::Float(_)) => {
                        Ok(Val::Float(l.as_f64() - r.as_f64()))
                    }
                    _ => Ok(Val::Int(l.as_i64() - r.as_i64())),
                },
                BinOp::Mul => match (&l, &r) {
                    (Val::Float(_), _) | (_, Val::Float(_)) => {
                        Ok(Val::Float(l.as_f64() * r.as_f64()))
                    }
                    _ => Ok(Val::Int(l.as_i64() * r.as_i64())),
                },
                BinOp::Div => {
                    if matches!(l, Val::Float(_)) || matches!(r, Val::Float(_)) {
                        let d = r.as_f64();
                        if d == 0.0 {
                            return Err(Diagnostic::new(
                                *span,
                                Lang::Spanish,
                                "División entre cero",
                            ));
                        }
                        Ok(Val::Float(l.as_f64() / d))
                    } else {
                        let d = r.as_i64();
                        if d == 0 {
                            return Err(Diagnostic::new(
                                *span,
                                Lang::Spanish,
                                "División entre cero",
                            ));
                        }
                        Ok(Val::Int(l.as_i64() / d))
                    }
                }
                BinOp::Mod => {
                    let d = r.as_i64();
                    if d == 0 {
                        return Err(Diagnostic::new(*span, Lang::Spanish, "Módulo entre cero"));
                    }
                    Ok(Val::Int(l.as_i64() % d))
                }
                BinOp::Eq => Ok(Val::Bool(l.display_str() == r.display_str())),
                BinOp::Neq => Ok(Val::Bool(l.display_str() != r.display_str())),
                BinOp::Lt => Ok(Val::Bool(l.as_f64() < r.as_f64())),
                BinOp::Le => Ok(Val::Bool(l.as_f64() <= r.as_f64())),
                BinOp::Gt => Ok(Val::Bool(l.as_f64() > r.as_f64())),
                BinOp::Ge => Ok(Val::Bool(l.as_f64() >= r.as_f64())),
                BinOp::And | BinOp::Or => unreachable!(),
            }
        }
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
            let mut eval_args = Vec::with_capacity(args.len());
            for a in args {
                eval_args.push(eval_expr(a, env, state)?);
            }
            call_fn(callee, eval_args, *span, *lang, state)
        }
    }
}

fn call_fn(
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
        "entero_a_cadena" | "int_to_str" => {
            let n = args.get(0).map(|v| v.as_i64()).unwrap_or(0);
            return Ok(Val::Str(n.to_string()));
        }
        "convertir_entero" | "parse_int" => {
            let s = args.get(0).map(|v| v.display_str()).unwrap_or_default();
            return Ok(Val::Int(s.trim().parse::<i64>().unwrap_or(0)));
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
        _ => {}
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
