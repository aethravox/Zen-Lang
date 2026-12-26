use super::super::ast::{Expr, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::types_compatible;

pub(super) fn check_collection_index(
    target_ty: &ZenType,
    index_ty: &ZenType,
    span: Span,
) -> Result<ZenType, Diagnostic> {
    match target_ty {
        ZenType::ListOf(elem) => {
            if !types_compatible(&ZenType::Int, index_ty) {
                return Err(Diagnostic::new(
                    span,
                    Lang::Spanish,
                    format!("Índice de lista debe ser entero, se encontró {:?}", index_ty),
                ));
            }
            Ok((**elem).clone())
        }
        ZenType::List | ZenType::Unknown => Ok(ZenType::Unknown),
        ZenType::Map { key, val } => {
            if !types_compatible(key, index_ty) {
                return Err(Diagnostic::new(
                    span,
                    Lang::Spanish,
                    format!(
                        "Clave de mapa incompatible: se esperaba {:?}, se encontró {:?}",
                        key, index_ty
                    ),
                ));
            }
            Ok((**val).clone())
        }
        other => Err(Diagnostic::new(
            span,
            Lang::Spanish,
            format!("No se puede indexar un valor de tipo {:?}", other),
        )),
    }
}

pub(super) fn check_collection_index_assign(
    target_ty: &ZenType,
    index_ty: &ZenType,
    val_ty: &ZenType,
    span: Span,
    lang: Lang,
) -> Result<(), Diagnostic> {
    match target_ty {
        ZenType::ListOf(elem) => {
            if !types_compatible(&ZenType::Int, index_ty) {
                let msg = match lang {
                    Lang::Spanish => {
                        format!("Índice de lista debe ser entero, se encontró {:?}", index_ty)
                    }
                    Lang::English => format!("List index must be int, found {:?}", index_ty),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            if !types_compatible(elem, val_ty) {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "Tipo incompatible en asignación de lista: se esperaba {:?}, se encontró {:?}",
                        elem, val_ty
                    ),
                    Lang::English => format!(
                        "Type mismatch in list assignment: expected {:?}, found {:?}",
                        elem, val_ty
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            Ok(())
        }
        ZenType::Map { key, val } => {
            if !types_compatible(key, index_ty) {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "Clave incompatible en mapa: se esperaba {:?}, se encontró {:?}",
                        key, index_ty
                    ),
                    Lang::English => format!(
                        "Map key type mismatch: expected {:?}, found {:?}",
                        key, index_ty
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            if !types_compatible(val, val_ty) {
                let msg = match lang {
                    Lang::Spanish => format!(
                        "Valor incompatible en mapa: se esperaba {:?}, se encontró {:?}",
                        val, val_ty
                    ),
                    Lang::English => format!(
                        "Map value type mismatch: expected {:?}, found {:?}",
                        val, val_ty
                    ),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            Ok(())
        }
        ZenType::List | ZenType::Unknown => Ok(()),
        other => {
            let msg = match lang {
                Lang::Spanish => format!("No se puede asignar por índice en {:?}", other),
                Lang::English => format!("Cannot index-assign into {:?}", other),
            };
            Err(Diagnostic::new(span, lang, msg))
        }
    }
}

pub(super) fn check_collection_call(
    callee: &str,
    arg_tys: &[ZenType],
    _args: &[Expr],
    span: Span,
    lang: Lang,
) -> Result<Option<ZenType>, Diagnostic> {
    let check_arity = |expected: usize| -> Result<(), Diagnostic> {
        if arg_tys.len() != expected {
            let msg = match lang {
                Lang::Spanish => format!(
                    "La función '{}' espera {} argumentos, pero recibió {}",
                    callee,
                    expected,
                    arg_tys.len()
                ),
                Lang::English => format!(
                    "Function '{}' expects {} arguments, got {}",
                    callee,
                    expected,
                    arg_tys.len()
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        Ok(())
    };

    match callee {
        "longitud" | "len" => {
            check_arity(1)?;
            let t = &arg_tys[0];
            if !t.is_list() && !t.is_map() && !matches!(t, ZenType::Str | ZenType::Unknown) {
                let msg = match lang {
                    Lang::Spanish => format!("'{}' no soporta tipo {:?}", callee, t),
                    Lang::English => format!("'{}' does not support type {:?}", callee, t),
                };
                return Err(Diagnostic::new(span, lang, msg));
            }
            Ok(Some(ZenType::Int))
        }
        "agregar_elemento" | "list_push" => {
            check_arity(2)?;
            if let ZenType::ListOf(elem) = &arg_tys[0] {
                if !types_compatible(elem, &arg_tys[1]) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede agregar {:?} a lista de {:?}",
                            arg_tys[1], elem
                        ),
                        Lang::English => {
                            format!("Cannot push {:?} into list of {:?}", arg_tys[1], elem)
                        }
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            }
            Ok(Some(ZenType::Int))
        }
        "sacar_elemento" | "list_pop" => {
            check_arity(1)?;
            if let ZenType::ListOf(elem) = &arg_tys[0] {
                Ok(Some((**elem).clone()))
            } else {
                Ok(Some(ZenType::Unknown))
            }
        }
        "mapear" | "list_map" => {
            check_arity(2)?;
            let elem_ty = arg_tys[0].list_elem().cloned().unwrap_or(ZenType::Unknown);
            match &arg_tys[1] {
                ZenType::Fn { params, ret } => {
                    if params.len() != 1 || !types_compatible(&params[0], &elem_ty) {
                        let msg = match lang {
                            Lang::Spanish => {
                                format!("Función en '{}' incompatible con elemento {:?}", callee, elem_ty)
                            }
                            Lang::English => {
                                format!("Mapper in '{}' incompatible with element {:?}", callee, elem_ty)
                            }
                        };
                        return Err(Diagnostic::new(span, lang, msg));
                    }
                    if **ret == ZenType::Unknown {
                        Ok(Some(ZenType::List))
                    } else {
                        Ok(Some(ZenType::ListOf(ret.clone())))
                    }
                }
                ZenType::Unknown => Ok(Some(ZenType::List)),
                other => {
                    let msg = match lang {
                        Lang::Spanish => format!("'{}' espera una función, recibió {:?}", callee, other),
                        Lang::English => format!("'{}' expects a function, got {:?}", callee, other),
                    };
                    Err(Diagnostic::new(span, lang, msg))
                }
            }
        }
        "filtrar" | "list_filter" => {
            check_arity(2)?;
            let elem_ty = arg_tys[0].list_elem().cloned().unwrap_or(ZenType::Unknown);
            match &arg_tys[1] {
                ZenType::Fn { params, .. } => {
                    if params.len() != 1 || !types_compatible(&params[0], &elem_ty) {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "Predicado en '{}' incompatible con elemento {:?}",
                                callee, elem_ty
                            ),
                            Lang::English => format!(
                                "Predicate in '{}' incompatible with element {:?}",
                                callee, elem_ty
                            ),
                        };
                        return Err(Diagnostic::new(span, lang, msg));
                    }
                    Ok(Some(arg_tys[0].clone()))
                }
                ZenType::Unknown => Ok(Some(arg_tys[0].clone())),
                other => {
                    let msg = match lang {
                        Lang::Spanish => format!("'{}' espera un predicado fn, recibió {:?}", callee, other),
                        Lang::English => format!("'{}' expects a predicate fn, got {:?}", callee, other),
                    };
                    Err(Diagnostic::new(span, lang, msg))
                }
            }
        }
        "reducir" | "list_reduce" => {
            check_arity(3)?;
            let elem_ty = arg_tys[0].list_elem().cloned().unwrap_or(ZenType::Unknown);
            let init_ty = arg_tys[1].clone();
            match &arg_tys[2] {
                ZenType::Fn { params, ret } => {
                    if params.len() != 2
                        || !types_compatible(&params[0], &init_ty)
                        || !types_compatible(&params[1], &elem_ty)
                    {
                        let msg = match lang {
                            Lang::Spanish => format!(
                                "Reductor en '{}' incompatible con ({:?}, {:?})",
                                callee, init_ty, elem_ty
                            ),
                            Lang::English => format!(
                                "Reducer in '{}' incompatible with ({:?}, {:?})",
                                callee, init_ty, elem_ty
                            ),
                        };
                        return Err(Diagnostic::new(span, lang, msg));
                    }
                    if **ret != ZenType::Unknown {
                        Ok(Some((**ret).clone()))
                    } else {
                        Ok(Some(init_ty))
                    }
                }
                ZenType::Unknown => Ok(Some(init_ty)),
                other => {
                    let msg = match lang {
                        Lang::Spanish => format!("'{}' espera una función reductora, recibió {:?}", callee, other),
                        Lang::English => format!("'{}' expects a reducer fn, got {:?}", callee, other),
                    };
                    Err(Diagnostic::new(span, lang, msg))
                }
            }
        }
        "cada_uno" | "for_each" => {
            check_arity(2)?;
            let elem_ty = arg_tys[0].list_elem().cloned().unwrap_or(ZenType::Unknown);
            match &arg_tys[1] {
                ZenType::Fn { params, .. } if params.len() == 1 && types_compatible(&params[0], &elem_ty) => {
                    Ok(Some(ZenType::Int))
                }
                ZenType::Unknown => Ok(Some(ZenType::Int)),
                other => {
                    let msg = match lang {
                        Lang::Spanish => format!("'{}' espera una función de 1 parámetro, recibió {:?}", callee, other),
                        Lang::English => format!("'{}' expects a 1-arg fn, got {:?}", callee, other),
                    };
                    Err(Diagnostic::new(span, lang, msg))
                }
            }
        }
        "contiene" | "contains" | "map_has" => {
            check_arity(2)?;
            match &arg_tys[0] {
                ZenType::Map { key, .. } if !types_compatible(key, &arg_tys[1]) => {
                    let msg = match lang {
                        Lang::Spanish => format!("Clave incompatible en '{}': se esperaba {:?}, se encontró {:?}", callee, key, arg_tys[1]),
                        Lang::English => format!("Incompatible key in '{}': expected {:?}, found {:?}", callee, key, arg_tys[1]),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                ZenType::ListOf(elem) if !types_compatible(elem, &arg_tys[1]) => {
                    let msg = match lang {
                        Lang::Spanish => format!("Elemento incompatible en '{}': se esperaba {:?}, se encontró {:?}", callee, elem, arg_tys[1]),
                        Lang::English => format!("Incompatible element in '{}': expected {:?}, found {:?}", callee, elem, arg_tys[1]),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                _ => {}
            }
            Ok(Some(ZenType::Bool))
        }
        "claves" | "keys" => {
            check_arity(1)?;
            match &arg_tys[0] {
                ZenType::Map { key, .. } if **key != ZenType::Unknown => {
                    Ok(Some(ZenType::ListOf(key.clone())))
                }
                _ => Ok(Some(ZenType::List)),
            }
        }
        "valores" | "values" => {
            check_arity(1)?;
            match &arg_tys[0] {
                ZenType::Map { val, .. } if **val != ZenType::Unknown => {
                    Ok(Some(ZenType::ListOf(val.clone())))
                }
                _ => Ok(Some(ZenType::List)),
            }
        }
        "eliminar" | "remove" => {
            check_arity(2)?;
            if let ZenType::Map { key, .. } = &arg_tys[0] {
                if !types_compatible(key, &arg_tys[1]) {
                    let msg = match lang {
                        Lang::Spanish => format!("Clave incompatible en '{}': se esperaba {:?}", callee, key),
                        Lang::English => format!("Incompatible key in '{}': expected {:?}", callee, key),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            }
            Ok(Some(ZenType::Bool))
        }
        "obtener_o" | "get_or" => {
            check_arity(3)?;
            if let ZenType::Map { key, val } = &arg_tys[0] {
                if !types_compatible(key, &arg_tys[1]) {
                    let msg = match lang {
                        Lang::Spanish => format!("Clave incompatible en '{}': se esperaba {:?}", callee, key),
                        Lang::English => format!("Incompatible key in '{}': expected {:?}", callee, key),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                if !types_compatible(val, &arg_tys[2]) {
                    let msg = match lang {
                        Lang::Spanish => format!("Valor por defecto incompatible en '{}': se esperaba {:?}", callee, val),
                        Lang::English => format!("Default value mismatch in '{}': expected {:?}", callee, val),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
                if **val != ZenType::Unknown {
                    return Ok(Some((**val).clone()));
                }
            }
            Ok(Some(arg_tys[2].clone()))
        }
        _ => Ok(None),
    }
}
