mod common;
use common::run_zen;
use std::collections::HashMap;
use zen_lang::core::{builtin_fn_sigs, check_program, lex, parse, FnSig, SourceMap, ZenType};

#[test]
fn typed_lists_and_higher_order_methods_es_and_en() {
    let out_es = run_zen(
        "<typed_lists_es>",
        r#"
Lenguaje "español"

funcion sumar_uno(n: entero) -> entero {
    retornar n + 1
}

funcion principal() -> entero {
    sea base: Lista<entero> = [1, 2, 3, 4]
    sea factor = 10
    sea escalados = base.mapear(|x| x * factor)
    sea grandes = escalados.filtrar(|x| x >= 25)
    sea total = grandes.reducir(0, |acc, x| acc + x)
    sea sig = base.mapear(sumar_uno)

    mostrar escalados[0]
    mostrar grandes.longitud()
    mostrar total
    mostrar base.contiene(3)
    mostrar base.contiene(9)
    mostrar sig[3]

    sea palabras: Lista<texto> = ["hola", "zen"]
    sea gritos = palabras.mapear(|w| w + "!")
    mostrar gritos[1]
    retornar 0
}
"#,
    );
    assert_eq!(out_es, vec!["10", "2", "70", "true", "false", "5", "zen!"]);

    let out_en = run_zen(
        "<typed_lists_en>",
        r#"
Language "english"

fn main() -> int {
    let nums: List<int> = [2, 4, 6]
    let doubled = nums.map(|n: int| n * 2)
    let filtered = doubled.filter(|n: int| n > 5)
    let sum = filtered.reduce(1, |acc: int, n: int| acc + n)
    print sum
    print nums.contains(4)
    return 0
}
"#,
    );
    assert_eq!(out_en, vec!["21", "true"]);
}

#[test]
fn typed_maps_literals_indexing_and_methods() {
    let out = run_zen(
        "<typed_maps>",
        r#"
Language "english"

fn main() -> int {
    let scores: Map<str, int> = { "Alice": 10, "Bob": 20 }
    scores["Cara"] = 30
    scores["Alice"] = 15

    print scores["Alice"]
    print scores.get_or("Unknown", 99)
    print scores.has("Bob")
    print scores.len()
    print scores.keys().len()
    print scores.values().reduce(0, |acc: int, v: int| acc + v)

    let removed = scores.remove("Bob")
    print removed
    print scores.has("Bob")
    print scores.len()

    let empty: Map<int, str> = {}
    empty[7] = "seven"
    print empty[7]
    return 0
}
"#,
    );
    assert_eq!(
        out,
        vec!["15", "99", "true", "3", "3", "65", "true", "false", "2", "seven"]
    );
}

fn check_src(src: &str) -> Result<(), String> {
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<col_err>", src);
    let (toks, _) = lex(fid, src).map_err(|d| d.message)?;
    let prog = parse(fid, "<col_err>".to_string(), toks).map_err(|d| d.message)?;
    let mut sigs = builtin_fn_sigs();
    sigs.insert(
        "principal".to_string(),
        FnSig {
            params: vec![],
            ret: ZenType::Int,
        },
    );
    check_program(&prog, &sigs, &HashMap::new()).map_err(|d| d.message)?;
    Ok(())
}

#[test]
fn rejects_invalid_typed_list_and_map_types() {
    let bad_push = r#"
Lenguaje "español"
funcion principal() -> entero {
    sea xs: Lista<entero> = [1, 2]
    xs.agregar("hola")
    retornar 0
}
"#;
    assert!(check_src(bad_push).is_err());

    let bad_map_key = r#"
Lenguaje "español"
funcion principal() -> entero {
    sea m: Mapa<texto, entero> = { "uno": 1 }
    retornar m[42]
}
"#;
    assert!(check_src(bad_map_key).is_err());

    let bad_map_val = r#"
Lenguaje "español"
funcion principal() -> entero {
    sea m: Mapa<texto, entero> = { "uno": 1 }
    m["dos"] = "mal"
    retornar 0
}
"#;
    assert!(check_src(bad_map_val).is_err());
}
