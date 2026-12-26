use std::collections::HashSet;

use super::super::ast::{BinOp, Expr, UnaryOp, ZenType};
use super::Parser;

impl Parser {
    pub(super) fn missing_enum_variants(
        &self,
        enum_name: &str,
        covered: &HashSet<String>,
    ) -> Vec<String> {
        let mut missing: Vec<String> = if let Some(variants) = self.data_enums.get(enum_name) {
            variants
                .keys()
                .filter(|k| !covered.contains(*k))
                .cloned()
                .collect()
        } else if let Some(variants) = self.enums.get(enum_name) {
            variants
                .keys()
                .filter(|k| !covered.contains(*k))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        missing.sort();
        missing
    }

    pub(super) fn infer_expr_enum(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Var(name, _) => {
                if let Some(ename) = self.local_enums.get(name) {
                    return Some(ename.clone());
                }
                if let Some(ZenType::Struct(sname)) = self.local_types.get(name) {
                    if self.data_enums.contains_key(sname) {
                        return Some(sname.clone());
                    }
                }
                None
            }
            Expr::Call { callee, .. } => {
                if let Some(ename) = self.fn_ret_enums.get(callee) {
                    return Some(ename.clone());
                }
                if let Some(ZenType::Struct(sname)) = self.infer_expr_ty(expr) {
                    if self.data_enums.contains_key(&sname) {
                        return Some(sname);
                    }
                }
                None
            }
            Expr::CallExpr { .. } | Expr::FieldAccess { .. } | Expr::Ternary { .. } => {
                if let Some(ZenType::Struct(sname)) = self.infer_expr_ty(expr) {
                    if self.data_enums.contains_key(&sname) {
                        return Some(sname);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub(super) fn infer_expr_ty(&self, expr: &Expr) -> Option<ZenType> {
        match expr {
            Expr::Int(_, _) => Some(ZenType::Int),
            Expr::Float(_, _) => Some(ZenType::Float),
            Expr::Bool(_, _) => Some(ZenType::Bool),
            Expr::Str(_, _) => Some(ZenType::Str),
            Expr::ListLit(items, _) => {
                if let Some(first_ty) = items.first().and_then(|it| self.infer_expr_ty(it)) {
                    if !matches!(first_ty, ZenType::Unknown | ZenType::Void)
                        && items
                            .iter()
                            .skip(1)
                            .all(|it| self.infer_expr_ty(it).as_ref() == Some(&first_ty))
                    {
                        return Some(ZenType::ListOf(Box::new(first_ty)));
                    }
                }
                Some(ZenType::List)
            }
            Expr::MapLit {
                entries,
                key_ty,
                val_ty,
                ..
            } => {
                let k = key_ty
                    .clone()
                    .or_else(|| entries.first().and_then(|(k, _)| self.infer_expr_ty(k)))
                    .unwrap_or(ZenType::Unknown);
                let v = val_ty
                    .clone()
                    .or_else(|| entries.first().and_then(|(_, v)| self.infer_expr_ty(v)))
                    .unwrap_or(ZenType::Unknown);
                Some(ZenType::Map {
                    key: Box::new(k),
                    val: Box::new(v),
                })
            }
            Expr::Alloc { .. } => Some(ZenType::Ptr),
            Expr::Var(name, _) => self.local_types.get(name).cloned(),
            Expr::Index { target, .. } => match self.infer_expr_ty(target) {
                Some(ZenType::ListOf(elem)) => Some(*elem),
                Some(ZenType::Map { val, .. }) => Some(*val),
                _ => None,
            },
            Expr::FieldAccess { target, field, .. } => {
                if let Some(tty) = self.infer_expr_ty(target) {
                    if let ZenType::Struct(sname) = tty.deref_ty() {
                        return self
                            .struct_fields
                            .get(sname)
                            .and_then(|f| f.get(field))
                            .cloned();
                    }
                }
                None
            }
            Expr::Unary { op, expr, .. } => match op {
                UnaryOp::Neg => self.infer_expr_ty(expr),
                UnaryOp::Not => Some(ZenType::Bool),
                UnaryOp::BitNot => Some(ZenType::Int),
            },
            Expr::Binary {
                op, left, right, ..
            } => {
                let lt = self.infer_expr_ty(left);
                let rt = self.infer_expr_ty(right);
                match op {
                    BinOp::Add => {
                        if lt == Some(ZenType::Str) || rt == Some(ZenType::Str) {
                            Some(ZenType::Str)
                        } else if lt == Some(ZenType::Float) || rt == Some(ZenType::Float) {
                            Some(ZenType::Float)
                        } else if lt == Some(ZenType::Int) || rt == Some(ZenType::Int) {
                            Some(ZenType::Int)
                        } else {
                            None
                        }
                    }
                    BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                        if lt == Some(ZenType::Float) || rt == Some(ZenType::Float) {
                            Some(ZenType::Float)
                        } else {
                            Some(ZenType::Int)
                        }
                    }
                    BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                        Some(ZenType::Int)
                    }
                    BinOp::Eq
                    | BinOp::Neq
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::And
                    | BinOp::Or => Some(ZenType::Bool),
                }
            }
            Expr::Call { callee, args, .. } => {
                if let Some(ZenType::Fn { ret, .. }) = self.local_types.get(callee) {
                    return Some((**ret).clone());
                }
                if self.struct_fields.contains_key(callee) {
                    return Some(ZenType::Struct(callee.clone()));
                }
                match callee.as_str() {
                    "sacar_elemento" | "list_pop" => {
                        if let Some(Some(ZenType::ListOf(elem))) =
                            args.first().map(|a| self.infer_expr_ty(a))
                        {
                            return Some(*elem);
                        }
                    }
                    "mapear" | "list_map" => {
                        if let Some(Some(ZenType::Fn { ret, .. })) =
                            args.get(1).map(|a| self.infer_expr_ty(a))
                        {
                            return Some(ZenType::ListOf(ret));
                        }
                        return Some(ZenType::List);
                    }
                    "filtrar" | "list_filter" => {
                        if let Some(lt) = args.first().and_then(|a| self.infer_expr_ty(a)) {
                            return Some(lt);
                        }
                        return Some(ZenType::List);
                    }
                    "reducir" | "list_reduce" => {
                        if let Some(Some(ZenType::Fn { ret, .. })) =
                            args.get(2).map(|a| self.infer_expr_ty(a))
                        {
                            if *ret != ZenType::Unknown {
                                return Some(*ret);
                            }
                        }
                        if let Some(init_ty) = args.get(1).and_then(|a| self.infer_expr_ty(a)) {
                            return Some(init_ty);
                        }
                    }
                    "claves" | "keys" => {
                        if let Some(Some(ZenType::Map { key, .. })) =
                            args.first().map(|a| self.infer_expr_ty(a))
                        {
                            return Some(ZenType::ListOf(key));
                        }
                        return Some(ZenType::List);
                    }
                    "valores" | "values" => {
                        if let Some(Some(ZenType::Map { val, .. })) =
                            args.first().map(|a| self.infer_expr_ty(a))
                        {
                            return Some(ZenType::ListOf(val));
                        }
                        return Some(ZenType::List);
                    }
                    "obtener_o" | "get_or" => {
                        if let Some(Some(ZenType::Map { val, .. })) =
                            args.first().map(|a| self.infer_expr_ty(a))
                        {
                            if *val != ZenType::Unknown {
                                return Some(*val);
                            }
                        }
                        if let Some(def_ty) = args.get(2).and_then(|a| self.infer_expr_ty(a)) {
                            return Some(def_ty);
                        }
                    }
                    _ => {}
                }
                self.fn_ret_types.get(callee).cloned()
            }
            Expr::CallExpr { callee, .. } => match self.infer_expr_ty(callee) {
                Some(ZenType::Fn { ret, .. }) => Some(*ret),
                _ => None,
            },
            Expr::Closure {
                params,
                return_type,
                ..
            } => Some(ZenType::Fn {
                params: params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(ZenType::Unknown))
                    .collect(),
                ret: Box::new(return_type.clone().unwrap_or(ZenType::Int)),
            }),
            Expr::Ternary {
                then_expr,
                else_expr,
                ..
            } => self
                .infer_expr_ty(then_expr)
                .or_else(|| self.infer_expr_ty(else_expr)),
            Expr::Borrow { mutable, expr, .. } => {
                self.infer_expr_ty(expr).map(|inner| ZenType::Ref {
                    mutable: *mutable,
                    inner: Box::new(inner),
                })
            }
            _ => None,
        }
    }
}
