mod common;
use common::run_zen;

#[test]
fn bitwise_compound_and_radix_literals() {
    let out = run_zen(
        "<bitwise>",
        r#"
Lenguaje "español"

funcion principal() -> i32:
    sea flags: i64 = 0b0001
    flags |= 1 << 2
    flags ^= 0o3
    si flags & 0x0F != 0:
        mostrar flags
    sea x: i64 = 10
    x += 5
    x *= 2
    x -= 4
    x /= 2
    x %= 10
    x <<= 2
    x >>= 1
    mostrar x
    mostrar ~0
    retornar 0
"#,
    );
    assert_eq!(out, vec!["6", "6", "-1"]);
}

#[test]
fn enums_match_alias_and_const() {
    let out = run_zen(
        "<enums-match>",
        r#"
Lenguaje "español"

tipo Codigo = entero

enumeracion Estado:
    Inactivo
    Activo = 10
    Recuperando
    Error = -1

funcion principal() -> Codigo:
    constante E: Estado = Estado::Activo
    elegir E:
        Estado::Inactivo => mostrar "inactivo"
        Estado::Activo | Estado::Recuperando:
            mostrar "operativo"
        Estado.Error => mostrar "error"
        _:
            mostrar "otro"
    elegir 7:
        1 => mostrar "uno"
        defecto:
            mostrar "defecto"
    retornar 0
"#,
    );
    assert_eq!(out, vec!["operativo", "defecto"]);
}

#[test]
fn impl_methods_chaining_and_default_params() {
    let out = run_zen(
        "<impl-methods>",
        r#"
Lenguaje "español"

estructura Vector2:
    x: i64
    y: i64

implementar Vector2:
    funcion nuevo(x: i64 = 0, y: i64 = 0) -> Vector2:
        retornar Vector2(x, y)

    funcion sumar(propio, otro: Vector2) -> Vector2:
        retornar Self::nuevo(propio.x + otro.x, propio.y + otro.y)

    funcion mag2(propio) -> i64:
        retornar propio.x * propio.x + propio.y * propio.y

funcion principal() -> i32:
    sea a: Vector2 = Vector2::nuevo(3, 4)
    sea b: Vector2 = Vector2::nuevo(1)
    mostrar a.mag2()
    mostrar a.sumar(b).mag2()
    retornar 0
"#,
    );
    assert_eq!(out, vec!["25", "32"]);
}

#[test]
fn loops_comments_casts_and_modern_ops() {
    let out = run_zen(
        "<modern-syntax>",
        r#"
Lenguaje "español"
/* comentario /* anidado */ de bloque */

funcion principal() -> i32:
    sea suma: i64 = 0
    para i en 1..=5:
        suma += i
    mostrar suma como texto

    sea vals: lista = [10, 20, 30]
    para v en vals:
        si v == 20 && !(v == 10):
            continuar
        si v == 10 || v == 30:
            mostrar v

    sea c: i64 = 0
    bucle:
        c++
        si c == 2:
            ++c
            romper
    mostrar c

    sea n: i64 = 0
    hacer:
        n++
        si n == 2:
            continuar
        mostrar n
    mientras n < 3

    retornar 0
"#,
    );
    assert_eq!(out, vec!["15", "10", "30", "3", "1", "3"]);
}

#[test]
fn destructuring_cfor_semicolons_and_scientific_floats() {
    let out = run_zen(
        "<phase8>",
        r#"
Lenguaje "español"

funcion principal() -> i32:
    sea a: i64 = 0; sea b: i64 = 0;
    (a, b) = (10, 20);
    (a, b) = (b, a);
    mostrar a; mostrar b;

    sea nums: lista = [100, 200, 300];
    sea (primero, _, tercero) = nums;
    mostrar primero + tercero;

    sea suma: i64 = 0;
    para (sea i: i64 = 0; i < 6; i++):
        si i % 2 == 0:
            continuar;
        suma += i;
    mostrar suma;

    sea big: f64 = 1.5e2;
    si big > 1.4e2 && 2e-1 < 1.0:
        mostrar "sci-ok";

    retornar 0;
"#,
    );
    assert_eq!(out, vec!["20", "10", "400", "9", "sci-ok"]);
}

#[test]
fn expressions_guards_and_named_args() {
    let out = run_zen(
        "<phase9>",
        r#"
Lenguaje "español"

estructura Punto:
    x: i64
    y: i64

funcion calcular(base: i64, factor: i64 = 2, offset: i64 = 0) -> i64:
    retornar base * factor + offset

funcion principal() -> i32:
    sea n: i64 = 7
    sea paridad: texto = n % 2 == 0 ? "par" : "impar"
    mostrar paridad
    mostrar n > 10 ? 100 : n == 7 ? 77 : 0
    mostrar si n > 5 entonces "grande" sino "pequeno"

    sea codigo: i64 = 2
    sea activo: booleano = verdadero
    sea desc: texto = elegir codigo:
        1 => "uno"
        2 | 3 si activo => "activo"
        _ si n > 10 => "alto"
        _ => "otro"
    mostrar desc

    elegir 9:
        _ si n == 7 => mostrar "guardia-stmt"
        _ => mostrar "no"

    mostrar calcular(offset: 5, base: 10)
    sea p: Punto = Punto(y: 9, x: 4)
    mostrar p.x * 10 + p.y
    retornar 0
"#,
    );
    assert_eq!(
        out,
        vec!["impar", "77", "grande", "activo", "guardia-stmt", "25", "49"]
    );
}

#[test]
fn brace_blocks_and_mixed_syntax() {
    let out = run_zen(
        "<phase10>",
        r#"
Lenguaje "español"

enumeracion Modo { Inicio, Activo = 5, Fin }

estructura Contador {
    valor: i64,
}

implementar Contador {
    funcion nuevo(valor: i64 = 0) -> Contador {
        retornar Contador(valor);
    }
    funcion sumar(propio, delta: i64) -> i64 {
        retornar propio.valor + delta;
    }
}

funcion principal() -> i32 {
    sea c: Contador = Contador::nuevo(10);
    sea suma: i64 = 0;
    para (sea i: i64 = 1; i <= 4; i++) {
        si i % 2 == 0 { suma += i; } sino { suma += 1; }
    }
    sea m: Modo = Modo::Activo;
    sea etiqueta: texto = elegir m {
        Modo::Inicio => "inicio",
        Modo::Activo => "activo",
        _ => "otro",
    };
    elegir c.sumar(suma) {
        18 => { mostrar "dieciocho"; }
        _ => { mostrar "otro"; }
    }
    mostrar etiqueta;
    retornar 0;
}
"#,
    );
    assert_eq!(out, vec!["dieciocho", "activo"]);
}
