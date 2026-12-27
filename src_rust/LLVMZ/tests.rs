use super::emit_module::emit_module_ir;
use super::list_hints::infer_project_list_types;
use super::TargetPlatform;
use crate::core::{lex, parse, FnSig, SourceMap, ZenType};
use std::collections::HashMap;

#[test]
fn resolves_overlapping_struct_fields_on_list_params_without_streq_inttoptr() {
    let source = r#"
Lenguaje "español"

estructura Simbolo:
    nombre: texto
    tipo: texto

estructura TokenPrueba:
    tipo: entero
    lexema: texto

funcion revisar_token(tokens: lista) -> entero:
    si tokens[0].tipo != 3:
        retornar 1
    retornar 0

funcion principal() -> entero:
    sea lista_tokens: lista = []
    agregar_elemento(lista_tokens, TokenPrueba(3, "hola"))
    retornar revisar_token(lista_tokens)
"#;
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<test>", source);
    let (toks, _) = lex(fid, source).expect("lex");
    let prog = parse(fid, "<test>".to_string(), toks).expect("parse");

    let mut all_sigs = crate::core::builtin_fn_sigs();
    let mut all_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
    for f in &prog.functions {
        all_sigs.insert(
            f.name.clone(),
            FnSig {
                params: f
                    .params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                    .collect(),
                ret: f.return_type.clone().unwrap_or(ZenType::Int),
            },
        );
    }
    for s in &prog.structs {
        let fields: Vec<(String, ZenType)> = s
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.ty.clone().unwrap_or(ZenType::Int)))
            .collect();
        let params: Vec<ZenType> = fields.iter().map(|(_, t)| t.clone()).collect();
        all_sigs.insert(
            s.name.clone(),
            FnSig {
                params,
                ret: ZenType::Struct(s.name.clone()),
            },
        );
        all_structs.insert(s.name.clone(), fields);
    }

    let programs = vec![prog];
    let (fn_ret, fn_param) = infer_project_list_types(&programs, &all_sigs, &all_structs);
    let ir = emit_module_ir(
        &programs[0],
        None,
        &all_sigs,
        &all_structs,
        &fn_ret,
        &fn_param,
        TargetPlatform::LinuxX64,
        true,
    );
    assert!(
        !ir.contains("inttoptr i64 3 to ptr"),
        "Expected TokenPrueba.tipo (i64), got string comparison:\n{}",
        ir
    );
    assert!(
        !ir.contains("call i64 @zen_rt_streq"),
        "Unexpected streq in integer field comparison:\n{}",
        ir
    );
}

#[test]
fn emits_closures_captures_and_indirect_calls_ir() {
    let source = r#"
Lenguaje "español"

funcion duplicar(n: entero) -> entero:
    retornar n * 2

funcion aplicar(f: fn(entero) -> entero, v: entero) -> entero:
    retornar f(v)

funcion crear_sumador(base: entero) -> fn(entero) -> entero:
    retornar |x: entero| -> entero { retornar base + x }

funcion principal() -> entero:
    sea sum5 = crear_sumador(5)
    sea a = sum5(10)
    sea b = aplicar(duplicar, 7)
    sea c = (crear_sumador(3))(4)
    retornar a + b + c
"#;
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<closure_ir>", source);
    let (toks, _) = lex(fid, source).expect("lex");
    let prog = parse(fid, "<closure_ir>".to_string(), toks).expect("parse");

    let mut all_sigs = crate::core::builtin_fn_sigs();
    let all_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
    for f in &prog.functions {
        all_sigs.insert(
            f.name.clone(),
            FnSig {
                params: f
                    .params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                    .collect(),
                ret: f.return_type.clone().unwrap_or(ZenType::Int),
            },
        );
    }

    let programs = vec![prog];
    let (fn_ret, fn_param) = infer_project_list_types(&programs, &all_sigs, &all_structs);
    let ir = emit_module_ir(
        &programs[0],
        None,
        &all_sigs,
        &all_structs,
        &fn_ret,
        &fn_param,
        TargetPlatform::LinuxX64,
        true,
    );
    assert!(
        ir.contains("@__zen_closure_"),
        "Expected lifted closure definition in IR:\n{}",
        ir
    );
    assert!(
        ir.contains("@__zen_fnwrap_duplicar"),
        "Expected first-class fn wrapper for duplicar in IR:\n{}",
        ir
    );
    assert!(
        ir.contains("ptrtoint ptr @__zen_closure_"),
        "Expected closure pointer boxing in IR:\n{}",
        ir
    );
    assert!(
        ir.contains("inttoptr i64 "),
        "Expected indirect function call dispatch in IR:\n{}",
        ir
    );
}

#[test]
fn emits_typed_collections_maps_and_hof_ir() {
    let source = r#"
Lenguaje "español"

funcion principal() -> entero {
    sea xs: Lista<entero> = [1, 2, 3]
    sea ys = xs.mapear(|n| n * 2)
    sea zs = ys.filtrar(|n| n > 2)
    sea sum = zs.reducir(0, |acc, n| acc + n)

    sea nombres: Lista<texto> = ["zen", "rust"]
    sea saludos = nombres.mapear(|s| "Hola " + s)

    sea edades: Mapa<texto, entero> = { "Ana": 30, "Luis": 25 }
    edades["Marta"] = 28
    sea ana = edades["Ana"]
    sea ok_map = edades.contiene("Luis")
    sea ok_list = xs.contiene(2)
    sea ks = edades.claves()
    sea vs = edades.valores()
    sea def = edades.obtener_o("Nadie", 7)
    retornar sum + ana + ok_map + ok_list + longitud(ks) + longitud(vs) + def + longitud(saludos)
}
"#;
    let mut sm = SourceMap::new();
    let fid = sm.add_file("<collections_ir>", source);
    let (toks, _) = lex(fid, source).expect("lex");
    let prog = parse(fid, "<collections_ir>".to_string(), toks).expect("parse");

    let mut all_sigs = crate::core::builtin_fn_sigs();
    let all_structs: HashMap<String, Vec<(String, ZenType)>> = HashMap::new();
    for f in &prog.functions {
        all_sigs.insert(
            f.name.clone(),
            FnSig {
                params: f
                    .params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(ZenType::Int))
                    .collect(),
                ret: f.return_type.clone().unwrap_or(ZenType::Int),
            },
        );
    }

    let programs = vec![prog];
    let (fn_ret, fn_param) = infer_project_list_types(&programs, &all_sigs, &all_structs);
    let ir = emit_module_ir(
        &programs[0],
        None,
        &all_sigs,
        &all_structs,
        &fn_ret,
        &fn_param,
        TargetPlatform::LinuxX64,
        true,
    );
    assert!(ir.contains("call ptr @zen_rt_map_new(i64 8, i64 1)"), "{}", ir);
    assert!(ir.contains("call i64 @zen_rt_map_set("), "{}", ir);
    assert!(ir.contains("call i64 @zen_rt_map_get("), "{}", ir);
    assert!(ir.contains("call i64 @zen_rt_map_has("), "{}", ir);
    assert!(ir.contains("call ptr @zen_rt_map_keys("), "{}", ir);
    assert!(ir.contains("call ptr @zen_rt_map_values("), "{}", ir);
    assert!(ir.contains("call i64 @zen_rt_map_get_or("), "{}", ir);
    assert!(ir.contains("call i64 @zen_rt_list_contains("), "{}", ir);
    assert!(ir.contains("@__zen_closure_"), "{}", ir);
    assert!(
        ir.contains("define internal ptr @__zen_closure_"),
        "Expected typed str closure definition in mapear:\n{}",
        ir
    );
    assert!(
        ir.contains("call ptr %"),
        "Expected typed ptr closure dispatch call in mapear:\n{}",
        ir
    );
}

