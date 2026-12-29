use std::cell::RefCell;
use std::rc::Rc;

use crate::core::{BinOp, Diagnostic, Expr, Lang, UnaryOp};

use super::builtins::call_fn;
use super::closures::invoke_callable;
use super::collections::vals_equal;
use super::{FastMap, Val, VmState};

pub(super) fn eval_expr(
    expr: &Expr,
    env: &mut FastMap<String, Val>,
    state: &mut VmState,
) -> Result<Val, Diagnostic> {
    if let Some(code) = state.early_exit {
        return Ok(Val::Int(code));
    }
    match expr {
        Expr::Int(v, _) => Ok(Val::Int(*v)),
        Expr::Float(v, _) => Ok(Val::Float(*v)),
        Expr::Bool(v, _) => Ok(Val::Bool(*v)),
        Expr::Str(v, _) => {
            if v.is_empty() {
                return Ok(Val::Str(Rc::clone(&state.empty_str)));
            }
            let key = expr as *const Expr as usize;
            if let Some(cached) = state.lit_cache.get(&key) {
                return Ok(Val::Str(Rc::clone(cached)));
            }
            let rc: Rc<str> = Rc::from(v.as_str());
            state.lit_cache.insert(key, Rc::clone(&rc));
            Ok(Val::Str(rc))
        }
        Expr::Var(name, span) => {
            if let Some(v) = env.get(name) {
                return Ok(v.clone());
            }
            if state.functions.contains_key(name) {
                return Ok(Val::FnRef(name.clone()));
            }
            Err(Diagnostic::new(
                *span,
                Lang::Spanish,
                format!("Variable '{}' no definida", name),
            ))
        }
        Expr::ListLit(items, _) => {
            let mut vals = Vec::with_capacity(items.len());
            for item in items {
                vals.push(eval_expr(item, env, state)?);
            }
            Ok(Val::List(Rc::new(RefCell::new(vals))))
        }
        Expr::MapLit { entries, .. } => {
            let mut map_entries: Vec<(Val, Val)> = Vec::with_capacity(entries.len());
            for (k_expr, v_expr) in entries {
                let kv = eval_expr(k_expr, env, state)?;
                let vv = eval_expr(v_expr, env, state)?;
                if let Some((_, existing_v)) =
                    map_entries.iter_mut().find(|(k, _)| vals_equal(k, &kv))
                {
                    *existing_v = vv;
                } else {
                    map_entries.push((kv, vv));
                }
            }
            Ok(Val::Map(Rc::new(RefCell::new(map_entries))))
        }
        Expr::Index {
            target,
            index,
            span,
        } => {
            let tval = eval_expr(target, env, state)?;
            let idx_val = eval_expr(index, env, state)?;
            if let Val::List(rc) = tval {
                let ival = idx_val.as_i64();
                let items = rc.borrow();
                if ival < 0 || (ival as usize) >= items.len() {
                    return Err(Diagnostic::new(
                        *span,
                        Lang::Spanish,
                        format!("Índice {} fuera de rango (longitud {})", ival, items.len()),
                    ));
                }
                Ok(items[ival as usize].clone())
            } else if let Val::Map(rc) = tval {
                let entries = rc.borrow();
                if let Some((_, v)) = entries.iter().find(|(k, _)| vals_equal(k, &idx_val)) {
                    Ok(v.clone())
                } else {
                    Err(Diagnostic::new(
                        *span,
                        Lang::Spanish,
                        format!("Clave '{}' no encontrada en el mapa", idx_val.display_str()),
                    ))
                }
            } else {
                Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    "Solo se puede indexar una lista o mapa",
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
            if let Val::Struct { schema, fields } = tval {
                if let Some(pos) = schema.field_pos(field) {
                    Ok(fields.borrow()[pos].clone())
                } else {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("Campo '{}' no existe en estructura '{}'", field, schema.name)
                        }
                        Lang::English => {
                            format!("Field '{}' does not exist on struct '{}'", field, schema.name)
                        }
                    };
                    Err(Diagnostic::new(*span, *lang, msg))
                }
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
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            if eval_expr(cond, env, state)?.as_bool() {
                eval_expr(then_expr, env, state)
            } else {
                eval_expr(else_expr, env, state)
            }
        }
        Expr::Unary { op, expr, .. } => {
            let v = eval_expr(expr, env, state)?;
            match op {
                UnaryOp::Neg => match v {
                    Val::Float(f) => Ok(Val::Float(-f)),
                    other => Ok(Val::Int(-other.as_i64())),
                },
                UnaryOp::Not => Ok(Val::Bool(!v.as_bool())),
                UnaryOp::BitNot => Ok(Val::Int(!v.as_i64())),
            }
        }
        Expr::Borrow { expr, .. } => eval_expr(expr, env, state),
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
                    (Val::Str(a), Val::Str(b)) => {
                        if a.is_empty() {
                            Ok(Val::Str(Rc::clone(b)))
                        } else if b.is_empty() {
                            Ok(Val::Str(Rc::clone(a)))
                        } else {
                            let mut out = String::with_capacity(a.len() + b.len());
                            out.push_str(a);
                            out.push_str(b);
                            Ok(Val::Str(Rc::from(out)))
                        }
                    }
                    (Val::Str(a), b) => {
                        let bs = b.display_str();
                        let mut out = String::with_capacity(a.len() + bs.len());
                        out.push_str(a);
                        out.push_str(&bs);
                        Ok(Val::Str(Rc::from(out)))
                    }
                    (a, Val::Str(b)) => {
                        let as_ = a.display_str();
                        let mut out = String::with_capacity(as_.len() + b.len());
                        out.push_str(&as_);
                        out.push_str(b);
                        Ok(Val::Str(Rc::from(out)))
                    }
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
                    if matches!(l, Val::Float(_)) || matches!(r, Val::Float(_)) {
                        let d = r.as_f64();
                        if d == 0.0 {
                            return Err(Diagnostic::new(*span, Lang::Spanish, "Módulo entre cero"));
                        }
                        Ok(Val::Float(l.as_f64() % d))
                    } else {
                        let d = r.as_i64();
                        if d == 0 {
                            return Err(Diagnostic::new(*span, Lang::Spanish, "Módulo entre cero"));
                        }
                        Ok(Val::Int(l.as_i64() % d))
                    }
                }
                BinOp::BitAnd => Ok(Val::Int(l.as_i64() & r.as_i64())),
                BinOp::BitOr => Ok(Val::Int(l.as_i64() | r.as_i64())),
                BinOp::BitXor => Ok(Val::Int(l.as_i64() ^ r.as_i64())),
                BinOp::Shl => Ok(Val::Int(l.as_i64().wrapping_shl((r.as_i64() as u32) & 63))),
                BinOp::Shr => Ok(Val::Int(l.as_i64().wrapping_shr((r.as_i64() as u32) & 63))),
                BinOp::Eq => {
                    let eq = match (&l, &r) {
                        (Val::Int(a), Val::Int(b)) => a == b,
                        (Val::Bool(a), Val::Bool(b)) => a == b,
                        (Val::Str(a), Val::Str(b)) => a == b,
                        (Val::Float(a), Val::Float(b)) => a == b,
                        (Val::Ptr(a), Val::Ptr(b)) => a == b,
                        (Val::Void, Val::Void) => true,
                        _ => l.display_str() == r.display_str(),
                    };
                    Ok(Val::Bool(eq))
                }
                BinOp::Neq => {
                    let neq = match (&l, &r) {
                        (Val::Int(a), Val::Int(b)) => a != b,
                        (Val::Bool(a), Val::Bool(b)) => a != b,
                        (Val::Str(a), Val::Str(b)) => a != b,
                        (Val::Float(a), Val::Float(b)) => a != b,
                        (Val::Ptr(a), Val::Ptr(b)) => a != b,
                        (Val::Void, Val::Void) => false,
                        _ => l.display_str() != r.display_str(),
                    };
                    Ok(Val::Bool(neq))
                }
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
            let callable = match env.get(callee) {
                Some(v @ (Val::Closure { .. } | Val::FnRef(_))) => Some(v.clone()),
                _ => None,
            };
            if let Some(val) = callable {
                return invoke_callable(val, eval_args, *span, *lang, state);
            }
            call_fn(callee, eval_args, *span, *lang, state)
        }
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => {
            let cval = eval_expr(callee, env, state)?;
            let mut eval_args = Vec::with_capacity(args.len());
            for a in args {
                eval_args.push(eval_expr(a, env, state)?);
            }
            invoke_callable(cval, eval_args, *span, *lang, state)
        }
        Expr::Closure {
            params,
            captures,
            body,
            ..
        } => {
            let mut cap_vals = Vec::with_capacity(captures.len());
            for (cname, _) in captures {
                if let Some(v) = env.get(cname).cloned() {
                    cap_vals.push((cname.clone(), v));
                } else if state.functions.contains_key(cname) {
                    cap_vals.push((cname.clone(), Val::FnRef(cname.clone())));
                }
            }
            Ok(Val::Closure {
                params: Rc::new(params.clone()),
                captures: cap_vals,
                body: Rc::new(body.clone()),
            })
        }
    }
}
