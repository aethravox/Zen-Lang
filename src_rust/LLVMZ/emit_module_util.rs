use super::ir_types::{IrCtx, IrValKind};

pub(super) fn is_builtin_intrinsic(name: &str) -> bool {
    matches!(
        name,
        "crear_escena"
            | "spawn_cube"
            | "paso_fisica"
            | "check_aabb"
            | "abrir_ventana"
            | "open_window"
            | "dibujar_rect"
            | "draw_rect"
            | "dibujar_texto"
            | "draw_text"
            | "limpiar_ventana"
            | "clear_window"
            | "renderizar_ventana"
            | "render_window"
            | "shader_basico"
            | "conectar_servidor"
            | "longitud"
            | "len"
            | "agregar_elemento"
            | "list_push"
            | "sacar_elemento"
            | "list_pop"
            | "mapear"
            | "list_map"
            | "filtrar"
            | "list_filter"
            | "reducir"
            | "list_reduce"
            | "cada_uno"
            | "for_each"
            | "contiene"
            | "contains"
            | "map_has"
            | "claves"
            | "keys"
            | "valores"
            | "values"
            | "eliminar"
            | "remove"
            | "obtener_o"
            | "get_or"
            | "leer_archivo"
            | "read_file"
            | "escribir_archivo"
            | "write_file"
            | "existe_archivo"
            | "file_exists"
            | "caracter_en"
            | "char_at"
            | "longitud_cadena"
            | "string_len"
            | "subcadena"
            | "substring"
            | "codigo_a_cadena"
            | "from_char_code"
            | "unir_textos"
            | "str_join"
            | "entero_a_cadena"
            | "int_to_str"
            | "convertir_entero"
            | "parse_int"
            | "decimal_a_cadena"
            | "float_to_str"
            | "convertir_decimal"
            | "parse_float"
            | "buscar_cadena"
            | "str_find"
            | "cantidad_args"
            | "argc"
            | "obtener_arg"
            | "argv"
            | "ejecutar_comando"
            | "run_command"
            | "salir"
            | "exit_process"
            | "es_directorio"
            | "is_dir"
            | "listar_dir"
            | "list_dir"
            | "crear_dir"
            | "create_dir"
            | "borrar_archivo"
            | "delete_file"
            | "tiempo_ms"
            | "now_ms"
            | "obtener_env"
            | "get_env"
            | "leer_linea"
            | "read_line"
            | "mostrar_error"
            | "eprint"
            | "llvm_compilar_ir_objeto"
            | "llvm_version_nativa"
    )
}

pub(super) fn sanitize_sym(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "sym".to_string()
    } else {
        out
    }
}

pub(super) fn coerce_val(
    reg: &str,
    from: IrValKind,
    to: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if from == to {
        return reg.to_string();
    }
    let tmp = ctx.next_tmp();
    match (from, to) {
        (IrValKind::Ptr, IrValKind::I64) => {
            out.push_str(&format!("  {} = ptrtoint ptr {} to i64\n", tmp, reg));
        }
        (IrValKind::I64, IrValKind::Ptr) => {
            out.push_str(&format!("  {} = inttoptr i64 {} to ptr\n", tmp, reg));
        }
        (IrValKind::I64, IrValKind::F64) => {
            out.push_str(&format!("  {} = sitofp i64 {} to double\n", tmp, reg));
        }
        (IrValKind::F64, IrValKind::I64) => {
            out.push_str(&format!("  {} = fptosi double {} to i64\n", tmp, reg));
        }
        (IrValKind::F64, IrValKind::Ptr) => {
            out.push_str(&format!("  {} = fptosi double {} to i64\n", tmp, reg));
            let tmp2 = ctx.next_tmp();
            out.push_str(&format!("  {} = inttoptr i64 {} to ptr\n", tmp2, tmp));
            return tmp2;
        }
        (IrValKind::Ptr, IrValKind::F64) => {
            out.push_str(&format!("  {} = ptrtoint ptr {} to i64\n", tmp, reg));
            let tmp2 = ctx.next_tmp();
            out.push_str(&format!("  {} = sitofp i64 {} to double\n", tmp2, tmp));
            return tmp2;
        }
        _ => return reg.to_string(),
    }
    tmp
}

pub(super) fn pack_slot_i64(
    reg: &str,
    from: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if from == IrValKind::F64 {
        let tmp = ctx.next_tmp();
        out.push_str(&format!("  {} = bitcast double {} to i64\n", tmp, reg));
        tmp
    } else {
        coerce_val(reg, from, IrValKind::I64, out, ctx)
    }
}

pub(super) fn unpack_slot_i64(
    reg: &str,
    to: IrValKind,
    out: &mut String,
    ctx: &mut IrCtx,
) -> String {
    if to == IrValKind::F64 {
        let tmp = ctx.next_tmp();
        out.push_str(&format!("  {} = bitcast i64 {} to double\n", tmp, reg));
        tmp
    } else {
        coerce_val(reg, IrValKind::I64, to, out, ctx)
    }
}
