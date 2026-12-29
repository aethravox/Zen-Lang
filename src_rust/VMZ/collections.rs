use std::cell::RefCell;
use std::rc::Rc;

use crate::core::{Diagnostic, Lang, Span};

use super::closures::invoke_callable;
use super::{Val, VmState};

pub(super) fn vals_equal(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Int(x), Val::Int(y)) => x == y,
        (Val::Float(x), Val::Float(y)) => x == y,
        (Val::Int(x), Val::Float(y)) => (*x as f64) == *y,
        (Val::Float(x), Val::Int(y)) => *x == (*y as f64),
        (Val::Bool(x), Val::Bool(y)) => x == y,
        (Val::Str(x), Val::Str(y)) => x == y,
        (Val::Ptr(x), Val::Ptr(y)) => x == y,
        (Val::Void, Val::Void) => true,
        (Val::List(xs), Val::List(ys)) => {
            let xr = xs.borrow();
            let yr = ys.borrow();
            xr.len() == yr.len() && xr.iter().zip(yr.iter()).all(|(x, y)| vals_equal(x, y))
        }
        (Val::Map(xm), Val::Map(ym)) => {
            let xr = xm.borrow();
            let yr = ym.borrow();
            xr.len() == yr.len()
                && xr
                    .iter()
                    .all(|(xk, xv)| yr.iter().any(|(yk, yv)| vals_equal(xk, yk) && vals_equal(xv, yv)))
        }
        _ => false,
    }
}

fn require_list(
    val: Option<&Val>,
    callee: &str,
    span: Span,
    lang: Lang,
) -> Result<Vec<Val>, Diagnostic> {
    match val {
        Some(Val::List(rc)) => Ok(rc.borrow().clone()),
        _ => {
            let msg = match lang {
                Lang::Spanish => format!("'{}' requiere una lista como primer argumento", callee),
                Lang::English => format!("'{}' requires a list as first argument", callee),
            };
            Err(Diagnostic::new(span, lang, msg))
        }
    }
}

pub(super) fn try_call_collection(
    callee: &str,
    args: &[Val],
    span: Span,
    lang: Lang,
    state: &mut VmState,
) -> Result<Option<Val>, Diagnostic> {
    match callee {
        "mapear" | "list_map" => {
            let items = require_list(args.first(), callee, span, lang)?;
            let callable = args.get(1).cloned().ok_or_else(|| {
                Diagnostic::new(
                    span,
                    lang,
                    match lang {
                        Lang::Spanish => "Se esperaba función en 'mapear'",
                        Lang::English => "Expected function in 'list_map'",
                    },
                )
            })?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(invoke_callable(callable.clone(), vec![item], span, lang, state)?);
            }
            Ok(Some(Val::List(Rc::new(RefCell::new(out)))))
        }
        "filtrar" | "list_filter" => {
            let items = require_list(args.first(), callee, span, lang)?;
            let callable = args.get(1).cloned().ok_or_else(|| {
                Diagnostic::new(
                    span,
                    lang,
                    match lang {
                        Lang::Spanish => "Se esperaba predicado en 'filtrar'",
                        Lang::English => "Expected predicate in 'list_filter'",
                    },
                )
            })?;
            let mut out = Vec::new();
            for item in items {
                let keep = invoke_callable(callable.clone(), vec![item.clone()], span, lang, state)?;
                if keep.as_bool() {
                    out.push(item);
                }
            }
            Ok(Some(Val::List(Rc::new(RefCell::new(out)))))
        }
        "reducir" | "list_reduce" => {
            let items = require_list(args.first(), callee, span, lang)?;
            let mut acc = args.get(1).cloned().unwrap_or(Val::Int(0));
            let callable = args.get(2).cloned().ok_or_else(|| {
                Diagnostic::new(
                    span,
                    lang,
                    match lang {
                        Lang::Spanish => "Se esperaba función reductora en 'reducir'",
                        Lang::English => "Expected reducer function in 'list_reduce'",
                    },
                )
            })?;
            for item in items {
                acc = invoke_callable(callable.clone(), vec![acc, item], span, lang, state)?;
            }
            Ok(Some(acc))
        }
        "cada_uno" | "for_each" => {
            let items = require_list(args.first(), callee, span, lang)?;
            let callable = args.get(1).cloned().ok_or_else(|| {
                Diagnostic::new(
                    span,
                    lang,
                    match lang {
                        Lang::Spanish => "Se esperaba función en 'cada_uno'",
                        Lang::English => "Expected function in 'for_each'",
                    },
                )
            })?;
            let count = items.len() as i64;
            for item in items {
                invoke_callable(callable.clone(), vec![item], span, lang, state)?;
            }
            Ok(Some(Val::Int(count)))
        }
        "contiene" | "contains" | "map_has" => {
            let needle = args.get(1).unwrap_or(&Val::Void);
            let found = match args.first() {
                Some(Val::List(rc)) => rc.borrow().iter().any(|it| vals_equal(it, needle)),
                Some(Val::Map(rc)) => rc.borrow().iter().any(|(k, _)| vals_equal(k, needle)),
                Some(Val::Str(s)) => match needle {
                    Val::Str(ns) => s.contains(ns.as_ref()),
                    _ => s.contains(&needle.display_str()),
                },
                _ => {
                    let msg = match lang {
                        Lang::Spanish => format!("'{}' requiere una lista o mapa", callee),
                        Lang::English => format!("'{}' requires a list or map", callee),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            };
            Ok(Some(Val::Bool(found)))
        }
        "claves" | "keys" => match args.first() {
            Some(Val::Map(rc)) => {
                let keys: Vec<Val> = rc.borrow().iter().map(|(k, _)| k.clone()).collect();
                Ok(Some(Val::List(Rc::new(RefCell::new(keys)))))
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => format!("'{}' requiere un mapa", callee),
                    Lang::English => format!("'{}' requires a map", callee),
                };
                Err(Diagnostic::new(span, lang, msg))
            }
        },
        "valores" | "values" => match args.first() {
            Some(Val::Map(rc)) => {
                let vals: Vec<Val> = rc.borrow().iter().map(|(_, v)| v.clone()).collect();
                Ok(Some(Val::List(Rc::new(RefCell::new(vals)))))
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => format!("'{}' requiere un mapa", callee),
                    Lang::English => format!("'{}' requires a map", callee),
                };
                Err(Diagnostic::new(span, lang, msg))
            }
        },
        "eliminar" | "remove" => match args.first() {
            Some(Val::Map(rc)) => {
                let key = args.get(1).unwrap_or(&Val::Void);
                let mut map = rc.borrow_mut();
                if let Some(pos) = map.iter().position(|(k, _)| vals_equal(k, key)) {
                    map.remove(pos);
                    Ok(Some(Val::Bool(true)))
                } else {
                    Ok(Some(Val::Bool(false)))
                }
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => format!("'{}' requiere un mapa", callee),
                    Lang::English => format!("'{}' requires a map", callee),
                };
                Err(Diagnostic::new(span, lang, msg))
            }
        },
        "obtener_o" | "get_or" => match args.first() {
            Some(Val::Map(rc)) => {
                let key = args.get(1).unwrap_or(&Val::Void);
                let default_val = args.get(2).cloned().unwrap_or(Val::Void);
                let map = rc.borrow();
                let found = map
                    .iter()
                    .find(|(k, _)| vals_equal(k, key))
                    .map(|(_, v)| v.clone());
                Ok(Some(found.unwrap_or(default_val)))
            }
            _ => {
                let msg = match lang {
                    Lang::Spanish => format!("'{}' requiere un mapa", callee),
                    Lang::English => format!("'{}' requires a map", callee),
                };
                Err(Diagnostic::new(span, lang, msg))
            }
        },
        _ => Ok(None),
    }
}
