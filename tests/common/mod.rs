use std::collections::HashMap;

use zen_lang::core::{builtin_fn_sigs, check_program, lex, parse, FnSig, SourceMap, ZenType};
use zen_lang::vmz::execute_programs_with_args;

pub fn run_zen(name: &str, source: &str) -> Vec<String> {
    let mut source_map = SourceMap::new();
    let file_id = source_map.add_file(name, source);
    let (tokens, _) = lex(file_id, source).expect("Zen source should lex");
    let program = parse(file_id, name.to_string(), tokens).expect("Zen source should parse");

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

    check_program(&program, &sigs, &structs).expect("Zen source should type-check");
    let result = execute_programs_with_args(&[program], &[name.to_string()])
        .expect("VM should execute Zen program");
    result.stdout
}
