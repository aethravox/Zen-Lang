mod common;
use std::collections::HashMap;

use common::run_zen;
use zen_lang::core::{
    builtin_fn_sigs, check_program, lex, parse, FnSig, Program, SourceMap, ZenType,
};

fn parse_and_check(name: &str, source: &str) -> Result<Program, String> {
    let mut sm = SourceMap::new();
    let fid = sm.add_file(name, source);
    let (tokens, _) = lex(fid, source).map_err(|d| d.message)?;
    let program = parse(fid, name.to_string(), tokens).map_err(|d| d.message)?;

    let mut sigs = builtin_fn_sigs();
    let mut structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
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
    }
    for f in &program.functions {
        let params = f
            .params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
            .collect();
        let ret = f.return_type.clone().unwrap_or(ZenType::Int);
        sigs.insert(f.name.clone(), FnSig { params, ret });
    }
    check_program(&program, &sigs, &structs).map_err(|d| d.message)?;
    Ok(program)
}

#[test]
fn allows_shared_borrows_and_lexical_release() {
    let out = run_zen(
        "<shared_borrows>",
        r#"
Lenguaje "español"

estructura Caja {
    valor: i64,
}

funcion leer_caja(c: &Caja) -> i64 {
    retornar c.valor;
}

funcion principal() -> i64 {
    sea c: Caja = Caja(10);
    si verdadero {
        sea r1: &Caja = &c;
        sea r2: &Caja = &c;
        mostrar leer_caja(r1) + leer_caja(r2);
    }
    si verdadero {
        sea m: &mut Caja = &mut c;
        m.valor = 25;
    }
    mostrar c.valor;
    retornar 0;
}
"#,
    );
    assert_eq!(out, vec!["20", "25"]);
}

#[test]
fn rejects_invalid_borrows_and_immutable_mutation() {
    let cases = [
        (
            "mutate_through_immut_ref",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion principal(r: &Caja) -> i64 {
    r.valor = 5;
    retornar 0;
}
"#,
            "inmutable",
        ),
        (
            "mut_borrow_while_shared",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion principal() -> i64 {
    sea c: Caja = Caja(1);
    sea r: &Caja = &c;
    sea m: &mut Caja = &mut c;
    retornar m.valor;
}
"#,
            "préstamo activo",
        ),
        (
            "shared_borrow_while_mut",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion principal() -> i64 {
    sea c: Caja = Caja(1);
    sea m: &mut Caja = &mut c;
    sea r: &Caja = &c;
    retornar r.valor;
}
"#,
            "préstamo mutable activo",
        ),
        (
            "double_mut_borrow",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion principal() -> i64 {
    sea c: Caja = Caja(1);
    sea m1: &mut Caja = &mut c;
    sea m2: &mut Caja = &mut c;
    retornar m2.valor;
}
"#,
            "préstamo activo",
        ),
        (
            "mutate_owner_while_borrowed",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion principal() -> i64 {
    sea c: Caja = Caja(1);
    sea r: &Caja = &c;
    c.valor = 9;
    retornar r.valor;
}
"#,
            "prestada",
        ),
        (
            "call_arg_alias_conflict",
            r#"
Lenguaje "español"
estructura Caja { valor: i64 }
funcion usar(a: &Caja, b: &mut Caja) -> i64 {
    retornar a.valor + b.valor;
}
funcion principal() -> i64 {
    sea c: Caja = Caja(1);
    retornar usar(&c, &mut c);
}
"#,
            "Conflicto de préstamos",
        ),
    ];

    for (name, src, expected) in cases {
        let err = parse_and_check(name, src)
            .expect_err(&format!("case '{name}' should fail borrow check"));
        assert!(
            err.contains(expected),
            "case '{name}' unexpected error: {err}"
        );
    }
}

#[test]
fn runs_raii_drop_in_lifo_order_and_skips_returned_value() {
    let out = run_zen(
        "<raii_drop>",
        r#"
Lenguaje "español"

estructura Recurso {
    nombre: texto,
}

implementar Recurso {
    funcion destruir(propio) -> i64 {
        mostrar "drop:" + propio.nombre;
        retornar 0;
    }
}

funcion crear_y_retornar() -> Recurso {
    sea temp: Recurso = Recurso("temp");
    sea devuelto: Recurso = Recurso("keep");
    retornar devuelto;
}

funcion principal() -> i64 {
    sea a: Recurso = Recurso("a");
    sea b: Recurso = Recurso("b");
    sea c: Recurso = crear_y_retornar();
    mostrar "body:" + c.nombre;
    retornar 0;
}
"#,
    );
    assert_eq!(
        out,
        vec![
            "drop:temp",
            "body:keep",
            "drop:keep",
            "drop:b",
            "drop:a"
        ]
    );
}
