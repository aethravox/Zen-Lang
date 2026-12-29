use std::collections::HashMap;

use super::super::ast::ZenType;
use super::builtins_io::insert_io_and_sys_builtins;
use super::FnSig;

pub fn builtin_fn_sigs() -> HashMap<String, FnSig> {
    let mut m = HashMap::new();
    // 3DZ
    m.insert(
        "crear_escena".into(),
        FnSig {
            params: vec![ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "spawn_cube".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // FZ
    m.insert(
        "paso_fisica".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "check_aabb".into(),
        FnSig {
            params: vec![ZenType::Int; 8],
            ret: ZenType::Bool,
        },
    );
    // VGZ
    m.insert(
        "abrir_ventana".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "open_window".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Str],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "dibujar_rect".into(),
        FnSig {
            params: vec![ZenType::Int; 7],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "draw_rect".into(),
        FnSig {
            params: vec![ZenType::Int; 7],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "renderizar_ventana".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "render_window".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "dibujar_texto".into(),
        FnSig {
            params: vec![
                ZenType::Int,
                ZenType::Int,
                ZenType::Str,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
            ],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "draw_text".into(),
        FnSig {
            params: vec![
                ZenType::Int,
                ZenType::Int,
                ZenType::Str,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
                ZenType::Int,
            ],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "limpiar_ventana".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "clear_window".into(),
        FnSig {
            params: vec![ZenType::Int, ZenType::Int, ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // SZ
    m.insert(
        "shader_basico".into(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    // RZ
    m.insert(
        "conectar_servidor".into(),
        FnSig {
            params: vec![ZenType::Int],
            ret: ZenType::Int,
        },
    );
    // Lists & Collections
    m.insert(
        "longitud".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "len".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "agregar_elemento".into(),
        FnSig {
            params: vec![ZenType::List, ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "list_push".into(),
        FnSig {
            params: vec![ZenType::List, ZenType::Unknown],
            ret: ZenType::Int,
        },
    );
    m.insert(
        "sacar_elemento".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Unknown,
        },
    );
    m.insert(
        "list_pop".into(),
        FnSig {
            params: vec![ZenType::List],
            ret: ZenType::Unknown,
        },
    );
    let hof_map = FnSig {
        params: vec![
            ZenType::List,
            ZenType::Fn {
                params: vec![ZenType::Unknown],
                ret: Box::new(ZenType::Unknown),
            },
        ],
        ret: ZenType::List,
    };
    m.insert("mapear".into(), hof_map.clone());
    m.insert("list_map".into(), hof_map);
    let hof_filter = FnSig {
        params: vec![
            ZenType::List,
            ZenType::Fn {
                params: vec![ZenType::Unknown],
                ret: Box::new(ZenType::Bool),
            },
        ],
        ret: ZenType::List,
    };
    m.insert("filtrar".into(), hof_filter.clone());
    m.insert("list_filter".into(), hof_filter);
    let hof_reduce = FnSig {
        params: vec![
            ZenType::List,
            ZenType::Unknown,
            ZenType::Fn {
                params: vec![ZenType::Unknown, ZenType::Unknown],
                ret: Box::new(ZenType::Unknown),
            },
        ],
        ret: ZenType::Unknown,
    };
    m.insert("reducir".into(), hof_reduce.clone());
    m.insert("list_reduce".into(), hof_reduce);
    let hof_each = FnSig {
        params: vec![
            ZenType::List,
            ZenType::Fn {
                params: vec![ZenType::Unknown],
                ret: Box::new(ZenType::Unknown),
            },
        ],
        ret: ZenType::Int,
    };
    m.insert("cada_uno".into(), hof_each.clone());
    m.insert("for_each".into(), hof_each);
    let contains_sig = FnSig {
        params: vec![ZenType::Unknown, ZenType::Unknown],
        ret: ZenType::Bool,
    };
    m.insert("contiene".into(), contains_sig.clone());
    m.insert("contains".into(), contains_sig.clone());
    m.insert("map_has".into(), contains_sig);
    let any_map = ZenType::Map {
        key: Box::new(ZenType::Unknown),
        val: Box::new(ZenType::Unknown),
    };
    for name in ["claves", "keys", "valores", "values"] {
        m.insert(
            name.into(),
            FnSig {
                params: vec![any_map.clone()],
                ret: ZenType::List,
            },
        );
    }
    for name in ["eliminar", "remove"] {
        m.insert(
            name.into(),
            FnSig {
                params: vec![any_map.clone(), ZenType::Unknown],
                ret: ZenType::Bool,
            },
        );
    }
    for name in ["obtener_o", "get_or"] {
        m.insert(
            name.into(),
            FnSig {
                params: vec![any_map.clone(), ZenType::Unknown, ZenType::Unknown],
                ret: ZenType::Unknown,
            },
        );
    }
    insert_io_and_sys_builtins(&mut m);
    m
}
