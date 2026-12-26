mod common;
use common::run_zen;
use zen_lang::core::{builtin_fn_sigs, check_program, lex, parse, FnSig, SourceMap, ZenType};
use std::collections::HashMap;

#[test]
fn captures_outer_variables_and_returns_closures() {
    let out = run_zen(
        "<closure_capture>",
        r#"
Lenguaje "español"

funcion crear_sumador(base: entero) -> fn(entero) -> entero {
    retornar |x: entero| -> entero { retornar base + x }
}

funcion crear_afin(m: entero, b: entero) -> fn(entero) -> entero {
    retornar |x: entero| -> entero { retornar m * x + b }
}

funcion principal() -> entero {
    sea sum10: fn(entero) -> entero = crear_sumador(10)
    sea afin = crear_afin(3, 2)
    mostrar sum10(5)
    mostrar afin(4)
    mostrar (crear_sumador(100))(23)
    retornar 0
}
"#,
    );
    assert_eq!(out, vec!["15", "14", "123"]);
}

#[test]
fn passes_named_functions_and_closures_as_callbacks() {
    let out = run_zen(
        "<callbacks>",
        r#"
Language "english"

fn triple(n: int) -> int {
    return n * 3
}

fn apply(cb: fn(int) -> int, x: int) -> int {
    return cb(x)
}

fn compose(f: fn(int) -> int, g: fn(int) -> int) -> fn(int) -> int {
    return |x: int| -> int { return f(g(x)) }
}

fn main() -> int {
    let offset = 7
    let add_offset = |v: int| -> int { return v + offset }
    let pipeline = compose(add_offset, triple)
    print apply(triple, 4)
    print apply(add_offset, 5)
    print pipeline(3)
    return 0
}
"#,
    );
    assert_eq!(out, vec!["12", "12", "16"]);
}

#[test]
fn stores_closures_in_struct_fields_and_lists() {
    let out = run_zen(
        "<closure_containers>",
        r#"
Lenguaje "español"

estructura Boton {
    etiqueta: texto,
    al_pulsar: fn(entero) -> entero,
}

funcion multiplicar(k: entero) -> fn(entero) -> entero {
    retornar |n: entero| -> entero { retornar n * k }
}

funcion principal() -> entero {
    sea b = Boton("Enviar", |x: entero| -> entero { retornar x + 50 })
    mostrar b.etiqueta
    mostrar b.al_pulsar(8)

    sea ops: lista = [multiplicar(2), multiplicar(5)]
    mostrar ops[0](9)
    mostrar ops[1](9)
    retornar 0
}
"#,
    );
    assert_eq!(out, vec!["Enviar", "58", "18", "45"]);
}

#[test]
fn nested_closures_and_capture_shadowing() {
    let out = run_zen(
        "<nested_closures>",
        r#"
Lenguaje "español"

funcion acumulador(a: entero) -> fn(entero) -> fn(entero) -> entero {
    retornar |b: entero| -> fn(entero) -> entero {
        retornar |c: entero| -> entero {
            retornar a + b + c
        }
    }
}

funcion principal() -> entero {
    sea paso1 = acumulador(10)
    sea paso2 = paso1(20)
    mostrar paso2(30)
    mostrar ((acumulador(1))(2))(3)
    retornar 0
}
"#,
    );
    assert_eq!(out, vec!["60", "6"]);
}

#[test]
fn rejects_calling_non_function_and_arity_mismatch() {
    let src_non_fn = r#"
Lenguaje "español"
funcion principal() -> entero {
    sea x: entero = 42
    retornar x(1)
}
"#;
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<bad_call>", src_non_fn);
    let (toks, _) = lex(fid, src_non_fn).expect("lex");
    let prog = parse(fid, "<bad_call>".to_string(), toks).expect("parse");
    let mut sigs = builtin_fn_sigs();
    sigs.insert(
        "principal".to_string(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    assert!(check_program(&prog, &sigs, &HashMap::new()).is_err());

    let src_arity = r#"
Lenguaje "español"
funcion principal() -> entero {
    sea f: fn(entero, entero) -> entero = |a: entero, b: entero| a + b
    retornar f(1)
}
"#;
    let fid2 = sm.add_file("<bad_arity>", src_arity);
    let (toks2, _) = lex(fid2, src_arity).expect("lex");
    let prog2 = parse(fid2, "<bad_arity>".to_string(), toks2).expect("parse");
    assert!(check_program(&prog2, &sigs, &HashMap::new()).is_err());
}
