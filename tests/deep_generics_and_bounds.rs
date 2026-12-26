mod common;
use common::run_zen;
use zen_lang::core::{lex, parse, SourceMap};

#[test]
fn parses_and_runs_nested_generics() {
    let out = run_zen(
        "<nested_generics>",
        r#"
Lenguaje "español"

estructura Caja<T> {
    valor: T,
}

enumeracion Res<T, E> {
    Ok(T),
    Err(E),
}

funcion leer_ok(c: Caja<Res<i64, texto>>) -> i64 {
    elegir c.valor {
        Res<i64, texto>::Ok(n) => retornar n,
        Res<i64, texto>::Err(_) => retornar -1,
    }
}

funcion principal() -> i64 {
    sea ok: Res<i64, texto> = Res<i64, texto>::Ok(77);
    sea caja: Caja<Res<i64, texto>> = Caja<Res<i64, texto>>(ok);
    mostrar leer_ok(caja);
    retornar 0;
}
"#,
    );
    assert_eq!(out, vec!["77"]);
}

#[test]
fn supports_generic_methods_inside_impl() {
    let out = run_zen(
        "<generic_methods>",
        r#"
Language "english"

struct Wrapper {
    id: int,
}

impl Wrapper {
    fn pass<U>(self, value: U) -> U {
        return value;
    }

    fn tag<U>(value: U) -> U {
        return value;
    }
}

fn main() -> int {
    let w: Wrapper = Wrapper(1);
    print w.pass<str>("explicit");
    print w.pass::<int>(12);
    print w.pass(34);
    print Wrapper::tag<int>(56);
    print Wrapper::tag::<str>("assoc");
    return 0;
}
"#,
    );
    assert_eq!(out, vec!["explicit", "12", "34", "56", "assoc"]);
}

#[test]
fn enforces_trait_bounds_on_generic_instantiation() {
    let ok_out = run_zen(
        "<trait_bound_ok>",
        r#"
Lenguaje "español"

rasgo Mostrable {
    funcion texto_corto(propio) -> texto;
}

estructura Ficha {
    nombre: texto,
}

implementar Mostrable para Ficha {
    funcion texto_corto(propio) -> texto {
        retornar propio.nombre;
    }
}

funcion imprimir_etiqueta<T: Mostrable>(item: T) -> texto {
    retornar item.texto_corto();
}

funcion principal() -> i64 {
    sea f: Ficha = Ficha("ok");
    mostrar imprimir_etiqueta<Ficha>(f);
    retornar 0;
}
"#,
    );
    assert_eq!(ok_out, vec!["ok"]);

    let bad_source = r#"
Lenguaje "español"

rasgo Mostrable {
    funcion texto_corto(propio) -> texto;
}

estructura SinRasgo {
    x: i64,
}

funcion imprimir_etiqueta<T: Mostrable>(item: T) -> texto {
    retornar item.texto_corto();
}

funcion principal() -> i64 {
    sea s: SinRasgo = SinRasgo(5);
    mostrar imprimir_etiqueta<SinRasgo>(s);
    retornar 0;
}
"#;
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<trait_bound_err>", bad_source);
    let (tokens, _) = lex(fid, bad_source).expect("should lex");
    let err = parse(fid, "<trait_bound_err>".to_string(), tokens)
        .expect_err("expected trait bound violation diagnostic");
    assert!(
        err.message.contains("Mostrable"),
        "unexpected error: {}",
        err.message
    );
}
