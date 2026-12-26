// VMZ — Máquina Virtual de Zen
// Ejecución directa con soporte bilingüe, Memoria auto/manual, estructuras, listas, bucles para/for y VGZ.

mod builtins;
mod closures;
mod collections;
mod exec;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use crate::core::{Diagnostic, FunctionDecl, Lang, MemoryMode, Param, Program, Span, Stmt, StructDecl};
use crate::vgz::Framebuffer;
use builtins::call_fn;
use exec::exec_block;

#[derive(Debug, Clone)]
pub enum Val {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Ptr(usize),
    List(Rc<RefCell<Vec<Val>>>),
    Map(Rc<RefCell<Vec<(Val, Val)>>>),
    Struct {
        name: String,
        fields: Rc<RefCell<HashMap<String, Val>>>,
    },
    Closure {
        params: Vec<Param>,
        captures: Vec<(String, Val)>,
        body: Vec<Stmt>,
    },
    FnRef(String),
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
            Val::Map(entries) => {
                let entries_ref = entries.borrow();
                let parts: Vec<String> = entries_ref
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.display_str(), v.display_str()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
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
            Val::Closure { .. } => "<closure>".to_string(),
            Val::FnRef(name) => format!("<fn {}>", name),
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
            Val::Map(m) => !m.borrow().is_empty(),
            Val::Struct { .. } | Val::Closure { .. } | Val::FnRef(_) => true,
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
            Val::Map(m) => m.borrow().len() as i64,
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

pub(super) struct VmState {
    pub(super) functions: HashMap<String, Rc<FunctionDecl>>,
    pub(super) structs: HashMap<String, Rc<StructDecl>>,
    pub(super) stdout: Vec<String>,
    pub(super) steps: usize,
    pub(super) mem_mode: MemoryMode,
    pub(super) next_ptr: usize,
    pub(super) live_allocs: HashMap<usize, usize>,
    pub(super) freed_ptrs: HashSet<usize>,
    pub(super) manual_allocs: usize,
    pub(super) manual_frees: usize,
    pub(super) framebuffer: Option<Framebuffer>,
    pub(super) cli_args: Vec<String>,
    pub(super) early_exit: Option<i64>,
    pub(super) max_steps: usize,
}

pub(super) enum ControlFlow {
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

