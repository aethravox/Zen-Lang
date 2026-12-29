use crate::core::{Diagnostic, Lang, MemoryMode, Stmt};

use super::collections::vals_equal;
use super::exec_expr::eval_expr;
use super::{ControlFlow, FastMap, Val, VmState};

pub(super) fn exec_block(
    stmts: &[Stmt],
    env: &mut FastMap<String, Val>,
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
                if let Some(slot) = env.get_mut(name) {
                    *slot = val;
                } else {
                    env.insert(name.clone(), val);
                }
            }
            Stmt::IndexAssign {
                target,
                index,
                value,
                span,
                lang,
            } => {
                let tval = eval_expr(target, env, state)?;
                let idx_val = eval_expr(index, env, state)?;
                let new_val = eval_expr(value, env, state)?;
                if let Val::List(rc) = tval {
                    let ival = idx_val.as_i64();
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
                } else if let Val::Map(rc) = tval {
                    let mut entries = rc.borrow_mut();
                    if let Some((_, existing_v)) =
                        entries.iter_mut().find(|(k, _)| vals_equal(k, &idx_val))
                    {
                        *existing_v = new_val;
                    } else {
                        entries.push((idx_val, new_val));
                    }
                } else {
                    let msg = match lang {
                        Lang::Spanish => "Solo se puede asignar por índice en una lista o mapa",
                        Lang::English => "Index assignment requires a list or map",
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
                if let Val::Struct { schema, fields } = tval {
                    if let Some(pos) = schema.field_pos(field) {
                        fields.borrow_mut()[pos] = new_val;
                    } else {
                        let msg = match lang {
                            Lang::Spanish => {
                                format!("Campo '{}' no existe en estructura '{}'", field, schema.name)
                            }
                            Lang::English => {
                                format!("Field '{}' does not exist on struct '{}'", field, schema.name)
                            }
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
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
                    if let Some(slot) = env.get_mut(var) {
                        *slot = Val::Int(idx);
                    } else {
                        env.insert(var.clone(), Val::Int(idx));
                    }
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
