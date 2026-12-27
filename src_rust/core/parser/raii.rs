use std::collections::{HashMap, HashSet};

use super::super::ast::{Expr, FunctionDecl, Stmt, ZenType};
use super::super::diagnostics::{Lang, Span};

pub(super) fn insert_drop_calls(
    functions: &mut [FunctionDecl],
    drop_types: &HashMap<String, String>,
) {
    if drop_types.is_empty() {
        return;
    }
    let dtor_names: HashSet<String> = drop_types.values().cloned().collect();
    let mut tmp_counter: usize = 0;

    for func in functions.iter_mut() {
        if dtor_names.contains(&func.name) {
            continue;
        }
        let param_names: HashSet<String> = func.params.iter().map(|p| p.name.clone()).collect();
        let mut freed = HashSet::new();
        let mut scopes: Vec<Vec<(String, String)>> = vec![Vec::new()];
        let body = std::mem::take(&mut func.body);
        func.body = rewrite_block(
            body,
            drop_types,
            &param_names,
            &mut freed,
            &mut scopes,
            None,
            func.span,
            func.lang,
            &mut tmp_counter,
        );
    }
}

fn make_drop_stmt(var_name: &str, dtor_fn: &str, span: Span, lang: Lang) -> Stmt {
    Stmt::ExprStmt {
        expr: Expr::Call {
            callee: dtor_fn.to_string(),
            args: vec![Expr::Var(var_name.to_string(), span)],
            span,
            lang,
        },
        span,
    }
}

fn is_already_tracked(scopes: &[Vec<(String, String)>], name: &str) -> bool {
    scopes
        .iter()
        .any(|scope| scope.iter().any(|(v, _)| v == name))
}

fn collect_live_drops(
    scopes: &[Vec<(String, String)>],
    freed: &HashSet<String>,
    skip_var: Option<&str>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for scope in scopes.iter().rev() {
        for (v, dtor) in scope.iter().rev() {
            if freed.contains(v) || skip_var == Some(v.as_str()) {
                continue;
            }
            out.push((v.clone(), dtor.clone()));
        }
    }
    out
}

fn is_trivial_return_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Int(_, _) | Expr::Float(_, _) | Expr::Bool(_, _) | Expr::Str(_, _)
    )
}

fn collect_drops_from_depth(
    scopes: &[Vec<(String, String)>],
    freed: &HashSet<String>,
    from_depth: usize,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let start = from_depth.min(scopes.len());
    for scope in scopes[start..].iter().rev() {
        for (v, dtor) in scope.iter().rev() {
            if !freed.contains(v) {
                out.push((v.clone(), dtor.clone()));
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn rewrite_block(
    stmts: Vec<Stmt>,
    drop_types: &HashMap<String, String>,
    param_names: &HashSet<String>,
    freed: &mut HashSet<String>,
    scopes: &mut Vec<Vec<(String, String)>>,
    loop_base_depth: Option<usize>,
    end_span: Span,
    lang: Lang,
    tmp_counter: &mut usize,
) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(stmts.len());
    let mut ends_with_jump = false;

    for stmt in stmts {
        match stmt {
            Stmt::Assign {
                name,
                ty,
                value,
                span,
                lang: s_lang,
            } => {
                let owned_dtor = if let Some(ref declared) = ty {
                    match declared {
                        ZenType::Struct(sname) => drop_types.get(sname).cloned(),
                        _ => None,
                    }
                } else if let Expr::Call { ref callee, .. } = value {
                    drop_types.get(callee).cloned()
                } else {
                    None
                };

                if let Expr::Call {
                    ref callee,
                    ref args,
                    ..
                } = value
                {
                    if (callee == "mover" || callee == "move") && args.len() == 1 {
                        if let Expr::Var(ref src_name, _) = args[0] {
                            // Evita doble drop de una variable cuya propiedad se transfirió explícitamente.
                            freed.insert(src_name.clone());
                        }
                    }
                }

                out.push(Stmt::Assign {
                    name: name.clone(),
                    ty,
                    value,
                    span,
                    lang: s_lang,
                });

                if let Some(dtor) = owned_dtor {
                    if !param_names.contains(&name)
                        && !name.starts_with("__zen_ret_")
                        && !is_already_tracked(scopes, &name)
                    {
                        freed.remove(&name);
                        if let Some(cur) = scopes.last_mut() {
                            cur.push((name, dtor));
                        }
                    }
                }
            }
            Stmt::Free {
                target,
                span,
                lang: s_lang,
            } => {
                if let Expr::Var(ref vname, _) = target {
                    freed.insert(vname.clone());
                }
                out.push(Stmt::Free {
                    target,
                    span,
                    lang: s_lang,
                });
            }
            Stmt::Return {
                value,
                span,
                lang: s_lang,
            } => {
                let moved_var = match value {
                    Some(Expr::Var(ref v, _)) => Some(v.as_str()),
                    _ => None,
                };
                let drops = collect_live_drops(scopes, freed, moved_var);
                let is_moved_var = moved_var.is_some();
                if drops.is_empty() {
                    out.push(Stmt::Return {
                        value,
                        span,
                        lang: s_lang,
                    });
                } else if let Some(expr) = value {
                    if is_moved_var || is_trivial_return_expr(&expr) {
                        for (v, dtor) in drops {
                            out.push(make_drop_stmt(&v, &dtor, span, s_lang));
                        }
                        out.push(Stmt::Return {
                            value: Some(expr),
                            span,
                            lang: s_lang,
                        });
                    } else {
                        let tmp = format!("__zen_ret_{}", *tmp_counter);
                        *tmp_counter += 1;
                        out.push(Stmt::Assign {
                            name: tmp.clone(),
                            ty: None,
                            value: expr,
                            span,
                            lang: s_lang,
                        });
                        for (v, dtor) in drops {
                            out.push(make_drop_stmt(&v, &dtor, span, s_lang));
                        }
                        out.push(Stmt::Return {
                            value: Some(Expr::Var(tmp, span)),
                            span,
                            lang: s_lang,
                        });
                    }
                } else {
                    for (v, dtor) in drops {
                        out.push(make_drop_stmt(&v, &dtor, span, s_lang));
                    }
                    out.push(Stmt::Return {
                        value: None,
                        span,
                        lang: s_lang,
                    });
                }
                ends_with_jump = true;
            }
            Stmt::Break { span, lang: s_lang } => {
                if let Some(depth) = loop_base_depth {
                    for (v, dtor) in collect_drops_from_depth(scopes, freed, depth) {
                        out.push(make_drop_stmt(&v, &dtor, span, s_lang));
                    }
                }
                out.push(Stmt::Break { span, lang: s_lang });
                ends_with_jump = true;
            }
            Stmt::Continue { span, lang: s_lang } => {
                if let Some(depth) = loop_base_depth {
                    for (v, dtor) in collect_drops_from_depth(scopes, freed, depth) {
                        out.push(make_drop_stmt(&v, &dtor, span, s_lang));
                    }
                }
                out.push(Stmt::Continue { span, lang: s_lang });
                ends_with_jump = true;
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                span,
            } => {
                scopes.push(Vec::new());
                let new_then = rewrite_block(
                    then_body,
                    drop_types,
                    param_names,
                    freed,
                    scopes,
                    loop_base_depth,
                    span,
                    lang,
                    tmp_counter,
                );
                scopes.pop();

                scopes.push(Vec::new());
                let new_else = rewrite_block(
                    else_body,
                    drop_types,
                    param_names,
                    freed,
                    scopes,
                    loop_base_depth,
                    span,
                    lang,
                    tmp_counter,
                );
                scopes.pop();

                out.push(Stmt::If {
                    cond,
                    then_body: new_then,
                    else_body: new_else,
                    span,
                });
            }
            Stmt::While { cond, body, span } => {
                let next_depth = scopes.len();
                scopes.push(Vec::new());
                let new_body = rewrite_block(
                    body,
                    drop_types,
                    param_names,
                    freed,
                    scopes,
                    Some(next_depth),
                    span,
                    lang,
                    tmp_counter,
                );
                scopes.pop();
                out.push(Stmt::While {
                    cond,
                    body: new_body,
                    span,
                });
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                span,
            } => {
                let next_depth = scopes.len();
                scopes.push(Vec::new());
                let new_body = rewrite_block(
                    body,
                    drop_types,
                    param_names,
                    freed,
                    scopes,
                    Some(next_depth),
                    span,
                    lang,
                    tmp_counter,
                );
                scopes.pop();
                out.push(Stmt::ForRange {
                    var,
                    start,
                    end,
                    body: new_body,
                    span,
                });
            }
            Stmt::ManualBlock { body, span } => {
                scopes.push(Vec::new());
                let new_body = rewrite_block(
                    body,
                    drop_types,
                    param_names,
                    freed,
                    scopes,
                    loop_base_depth,
                    span,
                    lang,
                    tmp_counter,
                );
                scopes.pop();
                out.push(Stmt::ManualBlock {
                    body: new_body,
                    span,
                });
            }
            other => {
                out.push(other);
            }
        }
    }

    if !ends_with_jump {
        if let Some(cur) = scopes.last() {
            for (v, dtor) in cur.iter().rev() {
                if !freed.contains(v) {
                    out.push(make_drop_stmt(v, dtor, end_span, lang));
                }
            }
        }
    }

    out
}
