use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::Instant;

use zen_lang::core::color::{
    amber_bold, cyan_bold, green_bold, relative_path, stdout_color,
};
use zen_lang::llvmz::{assemble_link_target_with_opt, TargetPlatform};
use zen_lang::load_project_with_deps;
use zen_lang::vmz::{execute_programs_with_args, execute_programs_with_args_and_limit, Val};

use super::build::push_unique_path;
use super::flags::{find_std_root, parse_common_flags, resolve_entry_deps, resolve_zentarget_root};

fn zen_text_literal(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

fn zen_string_literal(value: &Path) -> String {
    zen_text_literal(&value.to_string_lossy())
}

pub(crate) fn cmd_llvm_zen(args: &[String]) -> Result<(), String> {
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| PathBuf::from("Main.zen"));
    let entry_canon = fs::canonicalize(&entry)
        .map_err(|e| format!("No se pudo abrir '{}': {}", entry.display(), e))?;
    let project_dir = entry_canon
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;

    let mut modules = Vec::new();
    let discovered = load_project_with_deps(&entry_canon, std_root.as_deref(), &dep_roots)
        .map_err(|e| format!("Error descubriendo módulos del proyecto: {}", e))?;
    for discovered_program in &discovered.programs {
        let module_path = PathBuf::from(&discovered_program.path);
        let module_canon = fs::canonicalize(&module_path).unwrap_or(module_path);
        if module_canon != entry_canon {
            push_unique_path(&mut modules, module_canon);
        }
    }
    for extra in &flags.extra_args {
        let module = PathBuf::from(extra);
        let module_canon = fs::canonicalize(&module)
            .map_err(|e| format!("No se pudo abrir el módulo '{}': {}", module.display(), e))?;
        push_unique_path(&mut modules, module_canon);
    }

    let output_ir = project_dir.join("target").join("GeneratedZenBackend.ll");
    fs::create_dir_all(output_ir.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| format!("No se pudo crear target/: {}", e))?;
    match fs::remove_file(&output_ir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "No se pudo quitar el IR anterior {}: {}",
                output_ir.display(),
                e
            ))
        }
    }

    let temp_entry = project_dir.join(format!(".zen-llvm-zen-{}.zen", process::id()));
    let mut wrapper = String::new();
    wrapper.push_str("Lenguaje \"español\"\n");
    if let Some(sr) = std_root.as_deref() {
        let llvm_zen = sr.join("core").join("backend").join("llvm.zen");
        if llvm_zen.is_file() {
            let llvm_zen_canon = fs::canonicalize(&llvm_zen).unwrap_or(llvm_zen);
            wrapper.push_str(&format!("importar {}\n\n", zen_string_literal(&llvm_zen_canon)));
        } else {
            wrapper.push_str("importar \"ZenLLVM\"\n\n");
        }
    } else {
        wrapper.push_str("importar \"ZenLLVM\"\n\n");
    }
    wrapper.push_str("funcion principal():\n");
    wrapper.push_str("    sea modulos: lista = []\n");
    for module in &modules {
        wrapper.push_str("    agregar_elemento(modulos, ");
        wrapper.push_str(&zen_string_literal(module));
        wrapper.push_str(")\n");
    }
    wrapper.push_str(if flags.bootstrap {
        "    sea resultado: lista = compilar_archivos_bootstrap_llvm("
    } else {
        "    sea resultado: lista = compilar_archivos_proyecto_llvm("
    });
    wrapper.push_str(&zen_string_literal(&entry_canon));
    wrapper.push_str(", modulos)\n");
    wrapper.push_str("    si longitud(resultado) != 1:\n");
    wrapper.push_str(
        "        mostrar \"Error: el backend LLVM escrito en Zen no produjo un resultado\"\n",
    );
    wrapper.push_str("        retornar 70\n");
    wrapper.push_str("    si resultado[0].tipo != 21:\n");
    wrapper.push_str("        mostrar resultado[0].detalle\n");
    wrapper.push_str("        retornar 71\n");
    wrapper.push_str("    si escribir_archivo(");
    wrapper.push_str(&zen_string_literal(&output_ir));
    wrapper.push_str(", resultado[0].valor) != 1:\n");
    wrapper.push_str("        mostrar \"Error: no se pudo escribir el LLVM IR generado\"\n");
    wrapper.push_str("        retornar 72\n");
    wrapper.push_str("    mostrar ");
    wrapper.push_str(&zen_text_literal(&format!(
        "LLVM IR generado: {}",
        output_ir.display()
    )));
    wrapper.push('\n');
    fs::write(&temp_entry, wrapper)
        .map_err(|e| format!("No se pudo crear el wrapper LLVM Zen: {}", e))?;

    let result = (|| {
        let project = load_project_with_deps(&temp_entry, std_root.as_deref(), &dep_roots)
            .map_err(|e| format!("Error cargando el backend LLVM escrito en Zen: {}", e))?;
        let vm_result = if flags.bootstrap {
            execute_programs_with_args_and_limit(&project.programs, &flags.native_args, 250_000_000)
        } else {
            execute_programs_with_args(&project.programs, &flags.native_args)
        }
        .map_err(|d| project.source_map.format_diagnostic(&d))?;
        for line in &vm_result.stdout {
            println!("{}", line);
        }
        if let Val::Int(code) = vm_result.exit_val {
            if code != 0 {
                return Err(format!(
                    "El wrapper del backend Zen terminó con código {}",
                    code
                ));
            }
        }
        Ok::<(), String>(())
    })();

    let _ = fs::remove_file(&temp_entry);
    result?;

    if output_ir.is_file() {
        println!("[Zen LLVM] {}", relative_path(&output_ir.display().to_string()));
        if flags.run_native {
            let host_target = TargetPlatform::host_default();
            let native_dir = project_dir.join("target").join("zen-backend-native");
            let binary = assemble_link_target_with_opt(&output_ir, &native_dir, host_target, flags.release)
                .map_err(|e| format!("No se pudo construir el binario LLVM Zen: {}", e))?;
            println!("[Zen LLVM Native] {}", relative_path(&binary.display().to_string()));
            let abs_binary = fs::canonicalize(&binary).unwrap_or_else(|_| binary.clone());
            let run = Command::new(&abs_binary)
                .current_dir(&project_dir)
                .args(&flags.native_args)
                .output()
                .map_err(|e| format!("Error ejecutando {}: {}", relative_path(&binary.display().to_string()), e))?;
            print!("{}", String::from_utf8_lossy(&run.stdout));
            if !run.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&run.stderr));
            }
            println!("[Zen LLVM Native Exit] {}", run.status.code().unwrap_or(-1));
        }
        Ok(())
    } else {
        Err(format!(
            "El backend LLVM escrito en Zen no generó {}",
            output_ir.display()
        ))
    }
}

pub(crate) fn cmd_vm(args: &[String]) -> Result<(), String> {
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| PathBuf::from("Main.zen"));
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;
    let project = load_project_with_deps(&entry, std_root.as_deref(), &dep_roots)?;

    let mut vm_args = vec![entry.to_string_lossy().into_owned()];
    vm_args.extend(flags.extra_args.clone());
    let res = execute_programs_with_args(&project.programs, &vm_args)
        .map_err(|d| project.source_map.format_diagnostic(&d))?;
    for line in &res.stdout {
        println!("{}", line);
    }
    let color = stdout_color();
    println!(
        "{} Finalizado en {} pasos | Memoria manual: {} allocs, {} frees, {}",
        green_bold("[VMZ]", color),
        res.steps,
        res.manual_allocs,
        res.manual_frees,
        if res.leaks_detected > 0 {
            amber_bold(&format!("{} fugas", res.leaks_detected), color)
        } else {
            green_bold("0 fugas", color)
        }
    );
    Ok(())
}

pub(crate) fn cmd_link_ir(args: &[String]) -> Result<(), String> {
    let mut release = false;
    let mut target = TargetPlatform::host_default();
    let mut positional: Vec<&String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--release" || arg == "-O3" {
            release = true;
        } else if (arg == "--target" || arg == "--plataforma") && i + 1 < args.len() {
            let parsed = TargetPlatform::parse_list(&[args[i + 1].clone()]);
            if let Some(first) = parsed.first() {
                target = *first;
            }
            i += 1;
        } else {
            positional.push(&args[i]);
        }
        i += 1;
    }
    if positional.is_empty() {
        return Err("Uso: zen enlazar-ir <archivo.ll> [directorio_salida] [--target <plataforma>] [--release]".to_string());
    }
    let ir_path = PathBuf::from(positional[0]);
    if !ir_path.is_file() {
        return Err(format!("No existe el archivo LLVM IR '{}'", ir_path.display()));
    }
    let out_dir = positional
        .get(1)
        .map(|s| PathBuf::from(s.as_str()))
        .unwrap_or_else(|| PathBuf::from("zentarget").join(target.name()));
    let t0 = Instant::now();
    let binary = assemble_link_target_with_opt(&ir_path, &out_dir, target, release)
        .map_err(|e| format!("Error ensamblando/enlazando {}: {}", ir_path.display(), e))?;
    let color = stdout_color();
    println!(
        "{} {} ({}) -> {} [{}] ({} ms)",
        green_bold("[LLVMZ · IR]", color),
        ir_path.display(),
        target.name(),
        cyan_bold(&relative_path(&binary.display().to_string()), color),
        if release { "-O3" } else { "-O2" },
        t0.elapsed().as_millis()
    );
    Ok(())
}
