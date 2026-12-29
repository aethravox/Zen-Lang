// VMZ — Máquina Virtual de Zen
// Ejecución directa con soporte bilingüe, Memoria auto/manual, estructuras, listas, bucles para/for y VGZ.

mod builtins;
mod builtins_io;
mod closures;
mod collections;
mod exec;
mod exec_expr;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::rc::Rc;

use crate::core::{Diagnostic, FunctionDecl, Lang, MemoryMode, Param, Program, Span, Stmt};
use crate::vgz::Framebuffer;
use builtins::call_fn;
use exec::exec_block;

#[derive(Clone, Default)]
pub(crate) struct FastBuildHasher;

impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher(0)
    }
}

pub(crate) struct FastHasher(u64);

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let k = u64::from_le_bytes(chunk.try_into().unwrap());
            h = (h.rotate_left(5) ^ k).wrapping_mul(0x517cc1b727220a95);
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            let mut k = 0u64;
            for (i, &b) in rem.iter().enumerate() {
                k |= (b as u64) << (i * 8);
            }
            h = (h.rotate_left(5) ^ k).wrapping_mul(0x517cc1b727220a95);
        }
        self.0 = h;
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517cc1b727220a95);
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, FastBuildHasher>;

#[derive(Debug)]
pub struct StructSchema {
    pub name: String,
    pub field_names: Vec<String>,
    pub(crate) field_index: FastMap<String, usize>,
}

impl StructSchema {
    #[inline]
    pub fn field_pos(&self, name: &str) -> Option<usize> {
        if self.field_names.len() <= 8 {
            self.field_names.iter().position(|f| f == name)
        } else {
            self.field_index.get(name).copied()
        }
    }
}

#[derive(Debug, Clone)]
pub enum Val {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<str>),
    Ptr(usize),
    List(Rc<RefCell<Vec<Val>>>),
    Map(Rc<RefCell<Vec<(Val, Val)>>>),
    Struct {
        schema: Rc<StructSchema>,
        fields: Rc<RefCell<Vec<Val>>>,
    },
    Closure {
        params: Rc<Vec<Param>>,
        captures: Vec<(String, Val)>,
        body: Rc<Vec<Stmt>>,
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
            Val::Str(s) => s.to_string(),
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
            Val::Struct { schema, fields } => {
                let vals = fields.borrow();
                let mut pairs: Vec<(&str, &Val)> = schema
                    .field_names
                    .iter()
                    .enumerate()
                    .filter_map(|(i, k)| vals.get(i).map(|v| (k.as_str(), v)))
                    .collect();
                pairs.sort_by_key(|(k, _)| *k);
                let parts: Vec<String> = pairs
                    .into_iter()
                    .map(|(k, v)| format!("{}: {}", k, v.display_str()))
                    .collect();
                format!("{}({})", schema.name, parts.join(", "))
            }
            Val::Closure { .. } => "<closure>".to_string(),
            Val::FnRef(name) => format!("<fn {}>", name),
            Val::Void => String::new(),
        }
    }

    #[inline]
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

    #[inline]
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

    #[inline]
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
    pub(super) functions: FastMap<String, Rc<FunctionDecl>>,
    pub(super) struct_schemas: FastMap<String, Rc<StructSchema>>,
    pub(super) lit_cache: FastMap<usize, Rc<str>>,
    pub(super) empty_str: Rc<str>,
    pub(super) ascii_chars: Vec<Rc<str>>,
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
    let mut functions = FastMap::default();
    let mut struct_schemas = FastMap::default();
    for prog in programs {
        for s in &prog.structs {
            let mut field_names = Vec::with_capacity(s.fields.len());
            let mut field_index = FastMap::with_capacity_and_hasher(s.fields.len(), FastBuildHasher);
            for (i, f) in s.fields.iter().enumerate() {
                field_names.push(f.name.clone());
                field_index.insert(f.name.clone(), i);
            }
            struct_schemas.insert(
                s.name.clone(),
                Rc::new(StructSchema {
                    name: s.name.clone(),
                    field_names,
                    field_index,
                }),
            );
        }
        for f in &prog.functions {
            functions.insert(f.name.clone(), Rc::new(f.clone()));
        }
    }

    let empty_str: Rc<str> = Rc::from("");
    let mut ascii_chars = Vec::with_capacity(128);
    ascii_chars.push(Rc::clone(&empty_str));
    for b in 1u8..=127u8 {
        let buf = [b];
        let s = unsafe { std::str::from_utf8_unchecked(&buf) };
        ascii_chars.push(Rc::from(s));
    }

    let mut state = VmState {
        functions,
        struct_schemas,
        lit_cache: FastMap::default(),
        empty_str,
        ascii_chars,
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

    let mut env: FastMap<String, Val> = FastMap::default();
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
