use std::collections::{HashMap, HashSet};

use crate::core::{BinOp, Expr, FnSig, FunctionDecl, UnaryOp, ZenType};

#[derive(Debug, Clone)]
pub(super) struct ExternCAbi {
    pub(super) params: Vec<String>,
    pub(super) ret: String,
    pub(super) ret_unsigned: bool,
}

pub(super) struct IrCtx {
    pub(super) strings: Vec<(String, usize, String)>,
    pub(super) tmp_id: usize,
    pub(super) lbl_id: usize,
    pub(super) is_wasm: bool,
    pub(super) defined_here: HashMap<String, FunctionDecl>,
    pub(super) all_sigs: HashMap<String, FnSig>,
    pub(super) all_structs: HashMap<String, Vec<(String, ZenType)>>,
    pub(super) extern_c_abis: HashMap<String, ExternCAbi>,
    pub(super) struct_order: Vec<String>,
    pub(super) fn_ret_list_elems: HashMap<String, ZenType>,
    pub(super) var_types: HashMap<String, ZenType>,
    pub(super) list_elem_types: HashMap<String, ZenType>,
    pub(super) map_types: HashMap<String, (ZenType, ZenType)>,
    pub(super) loop_stack: Vec<(String, String)>,
    pub(super) entry_allocas: String,
    pub(super) closure_defs: Vec<String>,
    pub(super) emitted_closures: HashSet<usize>,
    pub(super) emitted_fn_wraps: HashSet<String>,
}

impl IrCtx {
    pub(super) fn next_tmp(&mut self) -> String {
        let id = self.tmp_id;
        self.tmp_id += 1;
        format!("%t{}", id)
    }

    pub(super) fn alloc_entry(&mut self, llty: &str) -> String {
        let slot = self.next_tmp();
        self.entry_allocas
            .push_str(&format!("  {} = alloca {}\n", slot, llty));
        slot
    }

    pub(super) fn next_lbl(&mut self, prefix: &str) -> String {
        let id = self.lbl_id;
        self.lbl_id += 1;
        format!("{}_{}", prefix, id)
    }

    pub(super) fn add_str(&mut self, s: &str) -> (String, usize) {
        let idx = self.strings.len();
        let name = format!("@.str.{}", idx);
        let (escaped, byte_len) = escape_llvm_cstr(s);
        self.strings.push((name.clone(), byte_len, escaped));
        (name, byte_len)
    }

    pub(super) fn infer_map_types(&self, expr: &Expr) -> Option<(ZenType, ZenType)> {
        match expr {
            Expr::MapLit {
                entries,
                key_ty,
                val_ty,
                ..
            } => {
                let k = key_ty
                    .clone()
                    .or_else(|| entries.first().map(|(ke, _)| self.infer_expr_type(ke)))
                    .unwrap_or(ZenType::Unknown);
                let v = val_ty
                    .clone()
                    .or_else(|| entries.first().map(|(_, ve)| self.infer_expr_type(ve)))
                    .unwrap_or(ZenType::Unknown);
                Some((k, v))
            }
            Expr::Var(name, _) => {
                if let Some(kv) = self.map_types.get(name) {
                    return Some(kv.clone());
                }
                if let Some(ZenType::Map { key, val }) = self.var_types.get(name) {
                    return Some(((**key).clone(), (**val).clone()));
                }
                None
            }
            Expr::Call { callee, .. } => match self.all_sigs.get(callee).map(|s| &s.ret) {
                Some(ZenType::Map { key, val }) => Some(((**key).clone(), (**val).clone())),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn infer_list_elem_type(&self, expr: &Expr) -> Option<ZenType> {
        match expr {
            Expr::ListLit(items, _) => items.first().map(|it| self.infer_expr_type(it)),
            Expr::Var(name, _) => {
                if let Some(t) = self.list_elem_types.get(name) {
                    return Some(t.clone());
                }
                if let Some(ZenType::ListOf(elem)) = self.var_types.get(name) {
                    return Some((**elem).clone());
                }
                None
            }
            Expr::Call { callee, args, .. } => match callee.as_str() {
                "filtrar" | "list_filter" => {
                    args.first().and_then(|a| self.infer_list_elem_type(a))
                }
                "mapear" | "list_map" => {
                    if let ZenType::Fn { ret, .. } =
                        args.get(1).map(|a| self.infer_expr_type(a)).unwrap_or(ZenType::Unknown)
                    {
                        if *ret != ZenType::Unknown {
                            return Some(*ret);
                        }
                    }
                    args.first().and_then(|a| self.infer_list_elem_type(a))
                }
                "claves" | "keys" => args.first().and_then(|a| self.infer_map_types(a).map(|(k, _)| k)),
                "valores" | "values" => {
                    args.first().and_then(|a| self.infer_map_types(a).map(|(_, v)| v))
                }
                _ => self.fn_ret_list_elems.get(callee).cloned().or_else(|| {
                    match self.all_sigs.get(callee).map(|s| &s.ret) {
                        Some(ZenType::ListOf(elem)) => Some((**elem).clone()),
                        _ => None,
                    }
                }),
            },
            _ => None,
        }
    }

    pub(super) fn resolve_struct_field(
        &self,
        target_ty: &ZenType,
        field: &str,
    ) -> (usize, IrValKind, ZenType) {
        if let ZenType::Struct(sname) = target_ty {
            if let Some(fields) = self.all_structs.get(sname) {
                if let Some((idx, (_, fty))) =
                    fields.iter().enumerate().find(|(_, (n, _))| n == field)
                {
                    return (idx, zen_type_to_ir_kind(fty), fty.clone());
                }
            }
        } else if *target_ty == ZenType::Unknown {
            for sname in &self.struct_order {
                if let Some(fields) = self.all_structs.get(sname) {
                    if let Some((idx, (_, fty))) =
                        fields.iter().enumerate().find(|(_, (n, _))| n == field)
                    {
                        return (idx, zen_type_to_ir_kind(fty), fty.clone());
                    }
                }
            }
        }
        (0, IrValKind::I64, ZenType::Int)
    }

    pub(super) fn infer_expr_type(&self, expr: &Expr) -> ZenType {
        match expr {
            Expr::Int(_, _) => ZenType::Int,
            Expr::Float(_, _) => ZenType::Float,
            Expr::Bool(_, _) => ZenType::Bool,
            Expr::Str(_, _) => ZenType::Str,
            Expr::ListLit(items, _) => {
                if let Some(first) = items.first() {
                    let t = self.infer_expr_type(first);
                    if !matches!(t, ZenType::Unknown | ZenType::Void)
                        && items.iter().skip(1).all(|it| self.infer_expr_type(it) == t)
                    {
                        return ZenType::ListOf(Box::new(t));
                    }
                }
                ZenType::List
            }
            Expr::MapLit { .. } => {
                if let Some((k, v)) = self.infer_map_types(expr) {
                    ZenType::Map {
                        key: Box::new(k),
                        val: Box::new(v),
                    }
                } else {
                    ZenType::Map {
                        key: Box::new(ZenType::Unknown),
                        val: Box::new(ZenType::Unknown),
                    }
                }
            }
            Expr::Alloc { .. } => ZenType::Ptr,
            Expr::Ternary {
                then_expr,
                else_expr,
                ..
            } => {
                let t = self.infer_expr_type(then_expr);
                if t != ZenType::Unknown {
                    t
                } else {
                    self.infer_expr_type(else_expr)
                }
            }
            Expr::Var(name, _) => {
                if let Some(ty) = self.var_types.get(name) {
                    return ty.clone();
                }
                if let Some(sig) = self.all_sigs.get(name) {
                    if !self.all_structs.contains_key(name) {
                        return ZenType::Fn {
                            params: sig.params.clone(),
                            ret: Box::new(sig.ret.clone()),
                        };
                    }
                }
                ZenType::Int
            }
            Expr::Index { target, .. } => {
                if let Some((_, val)) = self.infer_map_types(target) {
                    return val;
                }
                self.infer_list_elem_type(target)
                    .unwrap_or(ZenType::Unknown)
            }
            Expr::FieldAccess { target, field, .. } => {
                let tty = self.infer_expr_type(target);
                self.resolve_struct_field(tty.deref_ty(), field).2
            }
            Expr::Borrow { mutable, expr, .. } => ZenType::Ref {
                mutable: *mutable,
                inner: Box::new(self.infer_expr_type(expr)),
            },
            Expr::Unary { op, expr, .. } => match op {
                UnaryOp::Not => ZenType::Bool,
                UnaryOp::Neg => self.infer_expr_type(expr),
                UnaryOp::BitNot => ZenType::Int,
            },
            Expr::Binary {
                op, left, right, ..
            } => match op {
                BinOp::Eq
                | BinOp::Neq
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => ZenType::Bool,
                BinOp::Add => {
                    let lt = self.infer_expr_type(left);
                    let rt = self.infer_expr_type(right);
                    if lt == ZenType::Str || rt == ZenType::Str {
                        ZenType::Str
                    } else if lt == ZenType::Float || rt == ZenType::Float {
                        ZenType::Float
                    } else {
                        ZenType::Int
                    }
                }
                BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                    let lt = self.infer_expr_type(left);
                    let rt = self.infer_expr_type(right);
                    if lt == ZenType::Float || rt == ZenType::Float {
                        ZenType::Float
                    } else {
                        ZenType::Int
                    }
                }
                _ => ZenType::Int,
            },
            Expr::Call { callee, args, .. } => {
                if let Some(ZenType::Fn { ret, .. }) = self.var_types.get(callee) {
                    return (**ret).clone();
                }
                if self.all_structs.contains_key(callee) {
                    return ZenType::Struct(callee.clone());
                }
                match callee.as_str() {
                    "sacar_elemento" | "list_pop" => {
                        if let Some(elem) = args.first().and_then(|a| self.infer_list_elem_type(a)) {
                            return elem;
                        }
                    }
                    "mapear" | "list_map" => {
                        if let Some(elem) = self.infer_list_elem_type(expr) {
                            return ZenType::ListOf(Box::new(elem));
                        }
                        return ZenType::List;
                    }
                    "filtrar" | "list_filter" => {
                        if let Some(elem) = args.first().and_then(|a| self.infer_list_elem_type(a)) {
                            return ZenType::ListOf(Box::new(elem));
                        }
                        return ZenType::List;
                    }
                    "reducir" | "list_reduce" => {
                        if let Some(ZenType::Fn { ret, .. }) =
                            args.get(2).map(|a| self.infer_expr_type(a))
                        {
                            if *ret != ZenType::Unknown {
                                return *ret;
                            }
                        }
                        if let Some(init) = args.get(1) {
                            return self.infer_expr_type(init);
                        }
                    }
                    "claves" | "keys" => {
                        if let Some((k, _)) = args.first().and_then(|a| self.infer_map_types(a)) {
                            return ZenType::ListOf(Box::new(k));
                        }
                        return ZenType::List;
                    }
                    "valores" | "values" => {
                        if let Some((_, v)) = args.first().and_then(|a| self.infer_map_types(a)) {
                            return ZenType::ListOf(Box::new(v));
                        }
                        return ZenType::List;
                    }
                    "obtener_o" | "get_or" => {
                        if let Some((_, v)) = args.first().and_then(|a| self.infer_map_types(a)) {
                            if v != ZenType::Unknown {
                                return v;
                            }
                        }
                        if let Some(def) = args.get(2) {
                            return self.infer_expr_type(def);
                        }
                    }
                    "contiene" | "contains" | "map_has" | "eliminar" | "remove" => {
                        return ZenType::Bool;
                    }
                    _ => {}
                }
                self.all_sigs
                    .get(callee)
                    .map(|s| s.ret.clone())
                    .unwrap_or(ZenType::Int)
            }
            Expr::CallExpr { callee, .. } => match self.infer_expr_type(callee) {
                ZenType::Fn { ret, .. } => *ret,
                _ => ZenType::Unknown,
            },
            Expr::Closure {
                params,
                return_type,
                ..
            } => ZenType::Fn {
                params: params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(ZenType::Unknown))
                    .collect(),
                ret: Box::new(return_type.clone().unwrap_or(ZenType::Int)),
            },
        }
    }
}

pub(super) fn escape_llvm_cstr(s: &str) -> (String, usize) {
    let mut out = String::new();
    let bytes = s.as_bytes();
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\5C"),
            b'"' => out.push_str("\\22"),
            b'\n' => out.push_str("\\0A"),
            b'\t' => out.push_str("\\09"),
            0x20..=0x7e => out.push(b as char),
            other => out.push_str(&format!("\\{:02X}", other)),
        }
    }
    out.push_str("\\00");
    (out, bytes.len() + 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IrValKind {
    I64,
    F64,
    Ptr,
}

pub(super) fn zen_type_to_ir_kind(ty: &ZenType) -> IrValKind {
    match ty {
        ZenType::Float => IrValKind::F64,
        ZenType::Str
        | ZenType::Ptr
        | ZenType::List
        | ZenType::ListOf(_)
        | ZenType::Map { .. }
        | ZenType::Struct(_)
        | ZenType::Fn { .. } => IrValKind::Ptr,
        ZenType::Ref { inner, .. } => zen_type_to_ir_kind(inner),
        _ => IrValKind::I64,
    }
}

pub(super) fn ir_ty_name(kind: IrValKind) -> &'static str {
    match kind {
        IrValKind::Ptr => "ptr",
        IrValKind::F64 => "double",
        IrValKind::I64 => "i64",
    }
}

pub(super) fn build_unique_field_struct_map(
    all_structs: &HashMap<String, Vec<(String, ZenType)>>,
) -> HashMap<String, String> {
    let mut counts: HashMap<String, Option<String>> = HashMap::new();
    let mut keys: Vec<&String> = all_structs.keys().collect();
    keys.sort();
    for sname in keys {
        if let Some(fields) = all_structs.get(sname) {
            for (fname, _) in fields {
                match counts.get_mut(fname) {
                    None => {
                        counts.insert(fname.clone(), Some(sname.clone()));
                    }
                    Some(slot) => {
                        *slot = None;
                    }
                }
            }
        }
    }
    counts
        .into_iter()
        .filter_map(|(fname, owner)| owner.map(|s| (fname, s)))
        .collect()
}
