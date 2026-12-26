mod common;
use common::run_zen;

#[test]
fn algebraic_types_tuples_try_and_lambdas() {
    let out = run_zen(
        "<phase12>",
        r#"
Lenguaje "español"

enumeracion Resultado {
    Ok(valor: i64),
    Err(msg: texto),
}

enumeracion Opcion {
    Alguno(i64),
    Ninguno,
}

funcion dividir(a: i64, b: i64) -> Resultado {
    si b == 0 {
        retornar Resultado::Err("division por cero");
    }
    retornar Resultado::Ok(a / b);
}

funcion duplicar_division(a: i64, b: i64) -> Resultado {
    sea base: i64 = dividir(a, b)?;
    retornar Resultado::Ok(base * 2);
}

funcion par_ordenado(x: i64, y: i64) -> (i64, i64) {
    retornar (x, y);
}

funcion principal() -> i32 {
    sea r1: Resultado = duplicar_division(20, 4);
    elegir r1 {
        Resultado::Ok(v) si v == 10 => mostrar v,
        Resultado::Ok(v) => mostrar v + 1,
        Resultado::Err(e) => mostrar e,
    }

    sea r2: Resultado = duplicar_division(10, 0);
    sea estado: texto = elegir r2 {
        Resultado::Ok(_) => "ok",
        Resultado::Err(e) => e,
        _ => "otro",
    };
    mostrar estado;

    sea opt: Opcion = Opcion::Ninguno;
    elegir opt {
        Opcion::Alguno(n) => mostrar n,
        Opcion::Ninguno => mostrar "vacio",
    }

    sea p: (i64, i64) = par_ordenado(3, 9);
    mostrar p.0 + p.1;

    sea doble = |x: i64| x * 2;
    sea sumar = |a: i64, b: i64| -> i64 { retornar a + b; };
    sea diez = || 10;
    sea alias = doble;
    mostrar alias(4);
    mostrar sumar(diez(), 5);
    mostrar (|x: i64| x * x)(5);
    retornar 0;
}
"#,
    );
    assert_eq!(
        out,
        vec!["10", "division por cero", "vacio", "12", "8", "15", "25"]
    );
}

#[test]
fn generics_traits_and_visibility() {
    let out = run_zen(
        "<phase5>",
        r#"
Lenguaje "español"

pub rasgo Descriptible {
    funcion etiqueta(propio) -> texto;
    funcion prioridad(propio) -> i64 {
        retornar 1;
    }
}

pub estructura Tarea {
    pub id: i64,
    pub titulo: texto,
}

implementar Descriptible para Tarea {
    pub funcion etiqueta(propio) -> texto {
        retornar propio.titulo;
    }
}

pub estructura Caja<T> {
    pub valor: T,
}

pub enumeracion Res<T, E> {
    Ok(T),
    Err(E),
}

pub funcion identidad<T>(x: T) -> T {
    retornar x;
}

pub funcion primero<T, U>(a: T, b: U) -> T {
    retornar a;
}

pub funcion principal() -> i32 {
    sea t: Tarea = Tarea(7, "fase5");
    mostrar t.etiqueta();
    mostrar t.prioridad();

    sea ci: Caja<i64> = Caja<i64>(42);
    sea ct: Caja<texto> = Caja<texto>(valor: "zen");
    mostrar ci.valor;
    mostrar ct.valor;

    sea ok: Res<i64, texto> = Res<i64, texto>::Ok(100);
    elegir ok {
        Res<i64, texto>::Ok(v) => mostrar v,
        Res<i64, texto>::Err(e) => mostrar e,
    }

    mostrar identidad<i64>(9);
    mostrar identidad::<texto>("turbo");
    mostrar primero(123, "ignorado");
    retornar 0;
}
"#,
    );
    assert_eq!(
        out,
        vec!["fase5", "1", "42", "zen", "100", "9", "turbo", "123"]
    );
}

#[test]
fn english_mode_modern_features() {
    let out = run_zen(
        "<phase6-en>",
        r#"
Language "english"

pub trait Summary {
    fn tag(self) -> str;
    fn rank(self) -> i64 {
        return 10;
    }
}

pub struct Boxed<T> {
    pub value: T,
}

impl Summary for Boxed<i64> {
    pub fn tag(self) -> str {
        return "boxed";
    }
}

pub enum Outcome<T, E> {
    Ok(T),
    Err(E),
}

pub fn unwrap_double(flag: bool) -> Outcome<i64, str> {
    if !flag {
        return Outcome<i64, str>::Err("failed");
    }
    return Outcome<i64, str>::Ok(21);
}

pub fn run_calc(flag: bool) -> Outcome<i64, str> {
    let v: i64 = unwrap_double(flag)?;
    return Outcome<i64, str>::Ok(v * 2);
}

pub fn pair(a: i64, b: i64 = 5) -> (i64, i64) {
    return (a, b);
}

pub fn main() -> i32 {
    let b: Boxed<i64> = Boxed<i64>(7);
    print b.tag();
    print b.rank();

    let res: Outcome<i64, str> = run_calc(true);
    let msg: str = match res {
        Outcome<i64, str>::Ok(n) if n == 42 => n as str,
        Outcome<i64, str>::Err(e) => e,
        _ => "other",
    };
    print msg;

    let p: (i64, i64) = pair(a: 3);
    print p.0 + p.1;

    let square = |x: i64| x * x;
    print square(6);

    let sum: i64 = 0;
    for (let i: i64 = 1; i <= 3; i++) {
        sum += i;
    }
    print if sum == 6 then "ok" else "bad";
    return 0;
}
"#,
    );
    assert_eq!(out, vec!["boxed", "10", "42", "8", "36", "ok"]);
}

#[test]
fn heterogeneous_tuples_and_exhaustive_match() {
    let out = run_zen(
        "<phase-1-tuples-exhaustive>",
        r#"
Lenguaje "español"

enumeracion Estado:
    Inactivo
    Activo
    Pausado

enumeracion ResultadoOp<T, E>:
    Ok(T)
    Err(E)

funcion crear_registro(id: i64) -> (i64, texto, booleano):
    si id > 0:
        retornar (id, "valido", verdadero)
    retornar (0, "nulo", falso)

funcion evaluar(res: ResultadoOp<i64, texto>) -> texto:
    sea msg: texto = elegir res:
        ResultadoOp<i64, texto>::Ok(n) => "ok:" + (n como texto)
        ResultadoOp<i64, texto>::Err(e) => "err:" + e
    retornar msg

funcion estado_codigo(est: Estado) -> i64:
    sea out: i64 = 0
    elegir est:
        Estado::Inactivo => out = 0
        Estado::Activo | Estado::Pausado => out = 1
    retornar out

funcion principal() -> i64:
    sea reg: (i64, texto, booleano) = crear_registro(42)
    mostrar reg.0
    mostrar reg.1
    mostrar reg.2

    reg.0 = 100
    mostrar reg.0

    sea anidada: ((i64, texto), booleano) = ((5, "sub"), verdadero)
    mostrar anidada.0.1

    sea (cod, etiqueta, _) = crear_registro(7)
    mostrar cod
    mostrar etiqueta

    sea r1: ResultadoOp<i64, texto> = ResultadoOp<i64, texto>::Ok(99)
    sea r2: ResultadoOp<i64, texto> = ResultadoOp<i64, texto>::Err("fallo")
    mostrar evaluar(r1)
    mostrar evaluar(r2)

    sea est: Estado = Estado::Pausado
    mostrar estado_codigo(est)
    retornar 0
"#,
    );
    assert_eq!(
        out,
        vec!["42", "valido", "true", "100", "sub", "7", "valido", "ok:99", "err:fallo", "1"]
    );
}

#[test]
fn non_exhaustive_match_and_tuple_arity_errors() {
    let parse_src = |src: &str| {
        let (tokens, _) = zen_lang::core::lex(zen_lang::core::FileId(0), src).expect("lex");
        zen_lang::core::parse(zen_lang::core::FileId(0), "<neg>".to_string(), tokens)
    };

    // 1. Missing variant in match expression on tagged generic enum
    let err_data = parse_src(
        r#"
Language "english"
enum Res<T, E> {
    Ok(T),
    Err(E),
}
fn test(r: Res<i64, str>) -> i64 {
    let v: i64 = match r {
        Res<i64, str>::Ok(x) => x,
    };
    return v;
}
"#,
    )
    .expect_err("expected non-exhaustive match error on Res<i64, str>");
    assert!(err_data.message.contains("Err"), "got: {}", err_data.message);

    // 2. Missing variant in match statement on plain enum
    let err_plain = parse_src(
        r#"
Lenguaje "español"
enumeracion Estado:
    Inactivo
    Activo
    Pausado

funcion test(e: Estado) -> i64:
    elegir e:
        Estado::Inactivo => retornar 0
        Estado::Activo => retornar 1
    retornar 2
"#,
    )
    .expect_err("expected non-exhaustive match error on Estado");
    assert!(err_plain.message.contains("Pausado"), "got: {}", err_plain.message);

    // 3. Guarded arm alone does not satisfy exhaustiveness
    let err_guarded = parse_src(
        r#"
Lenguaje "español"
enumeracion Estado:
    Inactivo
    Activo

funcion test(e: Estado, n: i64) -> i64:
    elegir e:
        Estado::Inactivo => retornar 0
        Estado::Activo si n > 0 => retornar 1
    retornar 2
"#,
    )
    .expect_err("expected guarded arm not to satisfy exhaustiveness");
    assert!(err_guarded.message.contains("Activo"), "got: {}", err_guarded.message);

    // 4. Tuple destructuring arity mismatch
    let err_arity = parse_src(
        r#"
Language "english"
fn main() -> i64 {
    let t: (i64, str, bool) = (1, "ok", true);
    let (a, b) = t;
    return a;
}
"#,
    )
    .expect_err("expected tuple destructuring arity error");
    assert!(
        err_arity.message.contains("3") && err_arity.message.contains("2"),
        "got: {}",
        err_arity.message
    );
}



