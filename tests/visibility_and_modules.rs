use std::collections::HashMap;

use zen_lang::core::{
    builtin_fn_sigs, check_program, check_program_with_visibility, lex, parse, FnSig, Program,
    SourceMap, VisibilityRules, ZenType,
};

fn parse_module(name: &str, source: &str) -> Program {
    let mut sm = SourceMap::new();
    let fid = sm.add_file(name, source);
    let (tokens, _) = lex(fid, source).expect("Zen source should lex");
    parse(fid, name.to_string(), tokens).expect("Zen source should parse")
}

fn collect_exports(
    program: &Program,
) -> (
    HashMap<String, FnSig>,
    HashMap<String, Vec<(String, ZenType)>>,
    VisibilityRules,
) {
    let mut sigs = builtin_fn_sigs();
    let mut structs = HashMap::new();
    let mut vis = VisibilityRules::default();

    for s in &program.structs {
        let fields: Vec<(String, ZenType)> = s
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
            .collect();
        let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
        sigs.insert(
            s.name.clone(),
            FnSig {
                params,
                ret: ZenType::Struct(s.name.clone()),
            },
        );
        structs.insert(s.name.clone(), fields);
        if !s.is_pub {
            vis.private_structs.insert(s.name.clone());
        }
        if !s.private_fields.is_empty() {
            let entry = vis.private_fields.entry(s.name.clone()).or_default();
            for pf in &s.private_fields {
                entry.insert(pf.clone());
            }
        }
    }

    for f in &program.functions {
        let params = f
            .params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
            .collect();
        let ret = f.return_type.clone().unwrap_or(ZenType::Int);
        sigs.insert(f.name.clone(), FnSig { params, ret });
        if !f.is_pub {
            vis.private_fns.insert(f.name.clone());
        }
    }

    (sigs, structs, vis)
}

#[test]
fn parses_pub_priv_and_use_directives() {
    let source = r#"
Lenguaje "español"

usar Matematicas::sumar
use Util::*

pub estructura Cuenta {
    pub titular: texto,
    priv saldo: i64,
}

priv estructura Secreto {
    clave: i64,
}

implementar Cuenta {
    pub funcion leer_saldo(propio) -> i64 {
        retornar propio.saldo;
    }

    priv funcion ajustar(propio, delta: i64) -> i64 {
        propio.saldo = propio.saldo + delta;
        retornar propio.saldo;
    }
}

pub funcion publica() -> i64 {
    retornar 1;
}

priv funcion interna() -> i64 {
    retornar 2;
}

funcion por_defecto() -> i64 {
    retornar 3;
}
"#;
    let prog = parse_module("<vis_parse>", source);

    let import_names: Vec<&str> = prog
        .imports
        .iter()
        .map(|i| i.module_or_path.as_str())
        .collect();
    assert_eq!(import_names, vec!["Matematicas", "Util"]);

    let cuenta = prog
        .structs
        .iter()
        .find(|s| s.name == "Cuenta")
        .expect("Cuenta should exist");
    assert!(cuenta.is_pub);
    assert_eq!(cuenta.private_fields, vec!["saldo".to_string()]);

    let secreto = prog
        .structs
        .iter()
        .find(|s| s.name == "Secreto")
        .expect("Secreto should exist");
    assert!(!secreto.is_pub);

    let fn_vis = |name: &str| {
        prog.functions
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("missing fn {name}"))
            .is_pub
    };
    assert!(fn_vis("Cuenta__leer_saldo"));
    assert!(!fn_vis("Cuenta__ajustar"));
    assert!(fn_vis("publica"));
    assert!(!fn_vis("interna"));
    assert!(fn_vis("por_defecto"));
}

#[test]
fn allows_private_access_within_same_module() {
    let source = r#"
Lenguaje "español"

pub estructura Cuenta {
    pub titular: texto,
    priv saldo: i64,
}

priv estructura Secreto {
    clave: i64,
}

priv funcion helper(n: i64) -> i64 {
    retornar n + 1;
}

funcion principal() -> i64 {
    sea c: Cuenta = Cuenta("Ana", 10);
    c.saldo = helper(c.saldo);
    sea s: Secreto = Secreto(c.saldo);
    mostrar s.clave;
    retornar 0;
}
"#;
    let prog = parse_module("<same_mod>", source);
    let (sigs, structs, _) = collect_exports(&prog);
    check_program(&prog, &sigs, &structs)
        .expect("private items must remain accessible inside their own module");
}

#[test]
fn enforces_visibility_rules_across_modules() {
    let lib_source = r#"
Lenguaje "español"

pub estructura Cuenta {
    pub titular: texto,
    priv clave: i64,
}

priv estructura CajaInterna {
    valor: i64,
}

implementar Cuenta {
    pub funcion ver_clave(propio) -> i64 {
        retornar propio.clave;
    }

    priv funcion ajuste_interno(propio) -> i64 {
        retornar propio.clave + 1;
    }
}

pub funcion sumar_pub(a: i64, b: i64) -> i64 {
    retornar a + b;
}

priv funcion ayudante_privado(x: i64) -> i64 {
    retornar x * 2;
}

funcion visible_por_defecto() -> i64 {
    retornar 42;
}
"#;
    let lib_prog = parse_module("<lib>", lib_source);
    let (ext_sigs, ext_structs, ext_vis) = collect_exports(&lib_prog);

    // Allowed: public struct, public field read/write, public fn, public method, default-visibility fn
    let ok_caller = parse_module(
        "<caller_ok>",
        r#"
Lenguaje "español"

funcion principal() -> i64 {
    sea c: Cuenta = Cuenta("Luz", 7);
    c.titular = "Sol";
    mostrar c.titular;
    mostrar Cuenta::ver_clave(c);
    mostrar sumar_pub(1, 2);
    mostrar visible_por_defecto();
    retornar 0;
}
"#,
    );
    check_program_with_visibility(&ok_caller, &ext_sigs, &ext_structs, &ext_vis)
        .expect("public and default-visibility items should be accessible across modules");

    // Rejected cases
    let cases = [
        (
            "private_fn_call",
            r#"
Lenguaje "español"
funcion principal() -> i64 {
    mostrar ayudante_privado(3);
    retornar 0;
}
"#,
            "privado",
        ),
        (
            "private_fn_ref",
            r#"
Lenguaje "español"
funcion principal() -> i64 {
    sea f = ayudante_privado;
    retornar 0;
}
"#,
            "privada",
        ),
        (
            "private_struct_ctor",
            r#"
Lenguaje "español"
funcion principal() -> i64 {
    sea x: CajaInterna = CajaInterna(1);
    retornar 0;
}
"#,
            "privada",
        ),
        (
            "private_field_read",
            r#"
Lenguaje "español"
funcion principal(c: Cuenta) -> i64 {
    retornar c.clave;
}
"#,
            "privado",
        ),
        (
            "private_field_write",
            r#"
Lenguaje "español"
funcion principal(c: Cuenta) -> i64 {
    c.clave = 99;
    retornar 0;
}
"#,
            "privado",
        ),
        (
            "private_method_call",
            r#"
Lenguaje "español"
funcion principal(c: Cuenta) -> i64 {
    retornar Cuenta::ajuste_interno(c);
}
"#,
            "privado",
        ),
    ];

    for (name, src, expected_substr) in cases {
        let caller = parse_module(name, src);
        let err = check_program_with_visibility(&caller, &ext_sigs, &ext_structs, &ext_vis)
            .expect_err(&format!("case '{name}' should be rejected by visibility rules"));
        assert!(
            err.message.contains(expected_substr),
            "case '{name}' unexpected message: {}",
            err.message
        );
    }
}
