use std::collections::HashMap;
use std::fs;

use zen_lang::core::{builtin_fn_sigs, check_program, lex, parse, SourceMap};
use zen_lang::vmz::execute_programs_with_args;

#[test]
fn vm_supports_the_primitives_needed_by_a_bootstrap_compiler() {
    let path = std::env::temp_dir().join(format!(
        "zen-self-hosting-primitives-{}.txt",
        std::process::id()
    ));
    let source = r#"
Lenguaje "español"

funcion principal():
    sea ruta: texto = obtener_arg(1)
    sea valores: lista = []
    agregar_elemento(valores, 42)
    mostrar longitud_cadena("Zen")
    mostrar caracter_en("Zen", 0)
    mostrar subcadena("self-host", 0, 4)
    mostrar buscar_cadena("self-host", "host", 0)
    mostrar sacar_elemento(valores)
    mostrar cantidad_args()
    escribir_archivo(ruta, "source-text")
    mostrar existe_archivo(ruta)
    mostrar leer_archivo(ruta)
    mostrar ejecutar_comando("echo zen")
    retornar 0
"#;

    let mut source_map = SourceMap::new();
    let file_id = source_map.add_file("<self-hosting-primitives>", source);
    let (tokens, _) = lex(file_id, source).expect("Zen source should lex");
    let program = parse(file_id, "<self-hosting-primitives>".to_string(), tokens)
        .expect("Zen source should parse");
    check_program(&program, &builtin_fn_sigs(), &HashMap::new())
        .expect("Zen source should type-check");

    let args = vec!["compiler.zen".to_string(), path.display().to_string()];
    let execution = execute_programs_with_args(&[program], &args);
    let _ = fs::remove_file(&path);
    let result = execution.expect("VM should execute the bootstrap primitives");

    assert_eq!(
        result.stdout,
        [
            "3",
            "90",
            "self",
            "5",
            "42",
            "2",
            "true",
            "source-text",
            "0"
        ]
    );
}
