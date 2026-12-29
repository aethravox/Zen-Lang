use std::collections::HashMap;

use super::super::ast::ZenType;
use super::FnSig;

pub(super) fn insert_io_and_sys_builtins(m: &mut HashMap<String, FnSig>) {
    // Self-Hosting Text, Conversion, IO, CLI & Process Primitives (ES / EN)
    m.insert(
        "leer_archivo".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "read_file".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "escribir_archivo".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "write_file".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "existe_archivo".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "file_exists".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "caracter_en".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "char_at".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "longitud_cadena".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "string_len".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "subcadena".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int, ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "substring".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Int, ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "codigo_a_cadena".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "from_char_code".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "unir_textos".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "str_join".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "entero_a_cadena".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "int_to_str".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "convertir_entero".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "parse_int".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "decimal_a_cadena".into(),
        FnSig {
            params: vec![ZenType::Float],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "float_to_str".into(),
        FnSig {
            params: vec![ZenType::Float],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "convertir_decimal".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Float,
        },
    );
    m.insert(
        "parse_float".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Float,
        },
    );
    m.insert(
        "buscar_cadena".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "str_find".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "cantidad_args".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "argc".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "obtener_arg".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "argv".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "obtener_env".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "get_env".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "leer_linea".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "read_line".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Str,
        },
    );
    m.insert(
        "mostrar_error".into(),
        FnSig {
            params: vec![ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "eprint".into(),
        FnSig {
            params: vec![ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "ejecutar_comando".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "run_command".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "salir".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "exit_process".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "es_directorio".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "is_dir".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Bool,
        },
    );
    m.insert(
        "listar_dir".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::ListOf(Box::new(ZenType::Str)),
        },
    );
    m.insert(
        "list_dir".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::ListOf(Box::new(ZenType::Str)),
        },
    );
    m.insert(
        "crear_dir".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "create_dir".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "borrar_archivo".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "delete_file".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "tiempo_ms".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "now_ms".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "llvm_compilar_ir_objeto".into(),
        FnSig {
            params: vec![ZenType::Str, ZenType::Str, ZenType::Str, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "llvm_version_nativa".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Str,
        },
    );
}
