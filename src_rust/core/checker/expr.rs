use std::collections::{HashMap, HashSet};

use super::super::ast::{BinOp, Expr, UnaryOp, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, MemoryMode};
use super::collections::{check_collection_call, check_collection_index};
use super::{check_stmt, types_compatible, FnSig};

pub(super) fn check_expr(
    expr: &Expr,
    fn_sigs: &HashMap<String, FnSig>,
    struct_defs: &HashMap<String, Vec<(String, ZenType)>>,
    vars: &HashMap<String, ZenType>,
    freed: &HashSet<String>,
    mem_mode: MemoryMode,
) -> Result<ZenType, Diagnostic> {
    match expr {
        Expr::Int(_, _) => Ok(ZenType::Int),
        Expr::Float(_, _) => Ok(ZenType::Float),
        Expr::Bool(_, _) => Ok(ZenType::Bool),
        Expr::Str(_, _) => Ok(ZenType::Str),
        Expr::ListLit(items, _) => {
            let mut elem_ty: Option<ZenType> = None;
            for item in items {
                let it = check_expr(item, fn_sigs, struct_defs, vars, freed, mem_mode)?;
                if it != ZenType::Unknown {
                    match &elem_ty {
                        None => elem_ty = Some(it),
                        Some(prev) if !types_compatible(prev, &it) => {
                            elem_ty = Some(ZenType::Unknown);
                        }
                        _ => {}
                    }
                }
            }
            match elem_ty {
                Some(t) if t != ZenType::Unknown => Ok(ZenType::ListOf(Box::new(t))),
                _ => Ok(ZenType::List),
            }
        }
        Expr::MapLit {
            entries,
            key_ty,
            val_ty,
            span,
        } => {
            let mut k_inferred = key_ty.clone();
            let mut v_inferred = val_ty.clone();
            for (k, v) in entries {
                let kt = check_expr(k, fn_sigs, struct_defs, vars, freed, mem_mode)?;
                let vt = check_expr(v, fn_sigs, struct_defs, vars, freed, mem_mode)?;
                if let Some(ref ek) = k_inferred {
                    if !types_compatible(ek, &kt) {
                        return Err(Diagnostic::new(
                            k.span(),
                            Lang::Spanish,
                            format!("Clave incompatible en literal de mapa: se esperaba {:?}, se encontró {:?}", ek, kt),
                        ));
                    }
                } else if kt != ZenType::Unknown {
                    k_inferred = Some(kt);
                }
                if let Some(ref ev) = v_inferred {
                    if !types_compatible(ev, &vt) {
                        return Err(Diagnostic::new(
                            v.span(),
                            Lang::Spanish,
                            format!("Valor incompatible en literal de mapa: se esperaba {:?}, se encontró {:?}", ev, vt),
                        ));
                    }
                } else if vt != ZenType::Unknown {
                    v_inferred = Some(vt);
                }
            }
            let _ = span;
            Ok(ZenType::Map {
                key: Box::new(k_inferred.unwrap_or(ZenType::Unknown)),
                val: Box::new(v_inferred.unwrap_or(ZenType::Unknown)),
            })
        }
        Expr::Index { target, index, span } => {
            let tty = check_expr(target, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            let ity = check_expr(index, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            check_collection_index(&tty, &ity, *span)
        }
        Expr::FieldAccess {
            target,
            field,
            span,
            lang,
        } => {
            let t = check_expr(target, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            if let ZenType::Struct(sname) = t {
                if let Some(fields) = struct_defs.get(&sname) {
                    if let Some((_, fty)) = fields.iter().find(|(n, _)| n == field) {
                        return Ok(fty.clone());
                    }
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("La estructura '{}' no tiene el campo '{}'", sname, field)
                        }
                        Lang::English => format!("Struct '{}' has no field '{}'", sname, field),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            Ok(ZenType::Unknown)
        }
        Expr::Var(name, span) => {
            if freed.contains(name) {
                return Err(Diagnostic::new(
                    *span,
                    Lang::Spanish,
                    format!(
                        "Uso después de liberar (use-after-free) de la variable '{}'",
                        name
                    ),
                ));
            }
            if let Some(ty) = vars.get(name) {
                return Ok(ty.clone());
            }
            if let Some(sig) = fn_sigs.get(name) {
                return Ok(ZenType::Fn {
                    params: sig.params.clone(),
                    ret: Box::new(sig.ret.clone()),
                });
            }
            Err(Diagnostic::new(
                *span,
                Lang::Spanish,
                format!("Variable '{}' no definida en este ámbito", name),
            ))
        }
        Expr::Alloc { size, span, lang } => {
            if mem_mode != MemoryMode::Manual {
                let msg = match lang {
                    Lang::Spanish => "No puedes usar 'reservar' en modo Memoria \"auto\". Activa Memoria \"manual\" o un bloque 'manual:'",
                    Lang::English => "Cannot use 'alloc' in Memory \"auto\" mode. Enable Memory \"manual\" or a 'manual:' block",
                };
                return Err(Diagnostic::new(*span, *lang, msg));
            }
            check_expr(size, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            Ok(ZenType::Ptr)
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            check_expr(cond, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            let then_ty = check_expr(then_expr, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            let else_ty = check_expr(else_expr, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            if then_ty != ZenType::Unknown {
                Ok(then_ty)
            } else {
                Ok(else_ty)
            }
        }
        Expr::Unary { op, expr, .. } => {
            let t = check_expr(expr, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            match op {
                UnaryOp::Neg => Ok(t),
                UnaryOp::Not => Ok(ZenType::Bool),
                UnaryOp::BitNot => Ok(ZenType::Int),
            }
        }
        Expr::Binary {
            op,
            left,
            right,
            span,
        } => {
            let lt = check_expr(left, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            let rt = check_expr(right, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            match op {
                BinOp::Add => {
                    if lt == ZenType::Str || rt == ZenType::Str {
                        Ok(ZenType::Str)
                    } else if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else {
                        Ok(ZenType::Int)
                    }
                }
                BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                    if lt == ZenType::Float || rt == ZenType::Float {
                        Ok(ZenType::Float)
                    } else if (lt == ZenType::Int || lt == ZenType::Unknown)
                        && (rt == ZenType::Int || rt == ZenType::Unknown)
                    {
                        Ok(ZenType::Int)
                    } else {
                        Err(Diagnostic::new(
                            *span,
                            Lang::Spanish,
                            format!("Operación aritmética inválida entre {:?} y {:?}", lt, rt),
                        ))
                    }
                }
                BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                    if (lt == ZenType::Int || lt == ZenType::Unknown)
                        && (rt == ZenType::Int || rt == ZenType::Unknown)
                    {
                        Ok(ZenType::Int)
                    } else {
                        Err(Diagnostic::new(
                            *span,
                            Lang::Spanish,
                            format!("Operación bit a bit inválida entre {:?} y {:?}", lt, rt),
                        ))
                    }
                }
                BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    Ok(ZenType::Bool)
                }
                BinOp::And | BinOp::Or => Ok(ZenType::Bool),
            }
        }
        Expr::Call {
            callee,
            args,
            span,
            lang,
        } => {
            let mut arg_tys = Vec::with_capacity(args.len());
            for a in args {
                arg_tys.push(check_expr(a, fn_sigs, struct_defs, vars, freed, mem_mode)?);
            }
            if let Some(ret_ty) = check_collection_call(callee, &arg_tys, args, *span, *lang)? {
                return Ok(ret_ty);
            }
            if let Some(vty) = vars.get(callee) {
                match vty {
                    ZenType::Fn { params, ret } => {
                        if params.len() != args.len() {
                            let msg = match lang {
                                Lang::Spanish => format!(
                                    "La función '{}' espera {} argumentos, pero recibió {}",
                                    callee,
                                    params.len(),
                                    args.len()
                                ),
                                Lang::English => format!(
                                    "Function '{}' expects {} arguments, got {}",
                                    callee,
                                    params.len(),
                                    args.len()
                                ),
                            };
                            return Err(Diagnostic::new(*span, *lang, msg));
                        }
                        return Ok((**ret).clone());
                    }
                    ZenType::Unknown => return Ok(ZenType::Unknown),
                    _ => {}
                }
            }
            if let Some(sig) = fn_sigs.get(callee) {
                if sig.params.len() != args.len() {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "La función '{}' espera {} argumentos, pero recibió {}",
                            callee,
                            sig.params.len(),
                            args.len()
                        ),
                        Lang::English => format!(
                            "Function '{}' expects {} arguments, got {}",
                            callee,
                            sig.params.len(),
                            args.len()
                        ),
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                Ok(sig.ret.clone())
            } else {
                let msg = match lang {
                    Lang::Spanish => format!("Función '{}' no declarada", callee),
                    Lang::English => format!("Undeclared function '{}'", callee),
                };
                Err(Diagnostic::new(*span, *lang, msg))
            }
        }
        Expr::CallExpr {
            callee,
            args,
            span,
            lang,
        } => {
            let callee_ty = check_expr(callee, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            for a in args {
                check_expr(a, fn_sigs, struct_defs, vars, freed, mem_mode)?;
            }
            match callee_ty {
                ZenType::Fn { params, ret } => {
                    if params.len() != args.len() {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "La expresión de función espera {} argumentos, pero recibió {}",
                                params.len(),
                                args.len()
                            ),
                            Lang::English => format!(
                                "Function expression expects {} arguments, got {}",
                                params.len(),
                                args.len()
                            ),
                        };
                        return Err(Diagnostic::new(*span, *lang, msg));
                    }
                    Ok(*ret)
                }
                ZenType::Unknown => Ok(ZenType::Unknown),
                other => {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("No se puede invocar valor de tipo {:?}", other)
                        }
                        Lang::English => format!("Cannot call value of type {:?}", other),
                    };
                    Err(Diagnostic::new(*span, *lang, msg))
                }
            }
        }
        Expr::Closure {
            params,
            return_type,
            captures,
            body,
            span,
            lang,
            ..
        } => {
            let mut c_vars = HashMap::new();
            for (cname, cty) in captures {
                if freed.contains(cname) {
                    let msg = match lang {
                        Lang::Spanish => {
                            format!("Uso después de liberar al capturar '{}'", cname)
                        }
                        Lang::English => {
                            format!("Use-after-free while capturing '{}'", cname)
                        }
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
                if let Some(vt) = vars.get(cname) {
                    c_vars.insert(cname.clone(), vt.clone());
                } else if let Some(sig) = fn_sigs.get(cname) {
                    c_vars.insert(
                        cname.clone(),
                        ZenType::Fn {
                            params: sig.params.clone(),
                            ret: Box::new(sig.ret.clone()),
                        },
                    );
                } else if let Some(t) = cty {
                    c_vars.insert(cname.clone(), t.clone());
                } else {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "Variable '{}' capturada por el cierre no está definida",
                            cname
                        ),
                        Lang::English => {
                            format!("Variable '{}' captured by closure is not defined", cname)
                        }
                    };
                    return Err(Diagnostic::new(*span, *lang, msg));
                }
            }
            let param_tys: Vec<ZenType> = params
                .iter()
                .map(|p| {
                    let ty = p.ty.clone().unwrap_or(ZenType::Unknown);
                    c_vars.insert(p.name.clone(), ty.clone());
                    ty
                })
                .collect();
            let mut c_freed = freed.clone();
            let mut c_mem = mem_mode;
            for s in body {
                check_stmt(
                    s,
                    fn_sigs,
                    struct_defs,
                    &mut c_vars,
                    &mut c_freed,
                    &mut c_mem,
                    return_type.as_ref(),
                    false,
                )?;
            }
            let ret_ty = return_type.clone().unwrap_or(ZenType::Int);
            Ok(ZenType::Fn {
                params: param_tys,
                ret: Box::new(ret_ty),
            })
        }
    }
}
