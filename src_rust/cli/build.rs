use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use std::time::Instant;

use zen_lang::core::color::{
    amber_bold, bold, cargo_status, cargo_warn, cyan_bold, dim, green_bold, relative_path,
    stderr_color, stdout_color,
};
use zen_lang::hz::apk::build_android_apk_with_manifest;
use zen_lang::hz::manifest::{emit_platform_manifest, load_or_create_app_manifest};
use zen_lang::hz::registry::ensure_target_installed;
use zen_lang::hz::{find_manifest, parse_make_zen};
use zen_lang::llvmz::{
    assemble_link_linux_x64, assemble_link_linux_x64_with_opt, compile_target_with_progress,
    TargetPlatform,
};
use zen_lang::load_project_with_deps;
use zen_lang::vmz::{execute_programs_with_args, execute_programs_with_args_and_limit, Val};

use super::flags::{find_std_root, parse_common_flags, resolve_entry_deps, resolve_zentarget_root};

pub(crate) fn cmd_apk(args: &[String]) -> Result<(), String> {
    ensure_target_installed("android")?;
    let mut adjusted = args.to_vec();
    if !adjusted
        .iter()
        .any(|a| a == "--target" || a == "--plataforma")
    {
        adjusted.push("--target".to_string());
        adjusted.push("android".to_string());
    }
    cmd_build(&adjusted, false)
}

pub(crate) fn cmd_build(args: &[String], run_after: bool) -> Result<(), String> {
    cmd_build_with_summary(args, run_after, true)
}

pub(crate) fn cmd_build_from_mz(args: &[String], run_after: bool) -> Result<(), String> {
    cmd_build_with_summary(args, run_after, false)
}

fn cmd_build_with_summary(
    args: &[String],
    run_after: bool,
    show_summary: bool,
) -> Result<(), String> {
    let build_timer = Instant::now();
    let flags = parse_common_flags(args);
    let entry = flags.file.unwrap_or_else(|| {
        find_manifest(Path::new("."))
            .and_then(|p| parse_make_zen(&p).ok())
            .map(|cfg| cfg.entry)
            .unwrap_or_else(|| PathBuf::from("Main.zen"))
    });
    let std_root = find_std_root(&entry);
    let zentarget_root = resolve_zentarget_root(&entry);
    let dep_roots = resolve_entry_deps(&entry, &zentarget_root, false)?;

    let project = load_project_with_deps(&entry, std_root.as_deref(), &dep_roots)?;

    let entry_dir = entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let project_dir = if entry_dir.join("Make.mz").is_file() || entry_dir.join("Manifest.zm").is_file() {
        entry_dir
    } else if Path::new("Make.mz").is_file() || Path::new("Manifest.zm").is_file() {
        Path::new(".")
    } else {
        entry_dir
    };
    let manifest_cfg = find_manifest(project_dir)
        .or_else(|| find_manifest(Path::new(".")))
        .and_then(|p| parse_make_zen(&p).ok());
    let fallback_name = manifest_cfg
        .as_ref()
        .map(|c| c.name.as_str())
        .or_else(|| entry.file_stem().and_then(|s| s.to_str()))
        .unwrap_or("zen_app");
    let app_manifest = load_or_create_app_manifest(project_dir, fallback_name, true)?;
    let zm_origin = if app_manifest.auto_created {
        "creado por defecto"
    } else {
        "leído"
    };
    let zm_path_disp = app_manifest
        .source_path
        .as_ref()
        .map(|p| relative_path(&p.display().to_string()))
        .unwrap_or_else(|| "Manifest.zm (memoria)".to_string());
    let color = stdout_color();
    let err_color = stderr_color();
    if flags.verbose {
        println!(
            "{} {} ({}) | App: \"{}\" ({}) | v{} ({}) | Orientación: {} | Permisos: {}",
            cyan_bold("[HZ · Manifest]", color),
            zm_path_disp,
            dim(zm_origin, color),
            bold(&app_manifest.name, color),
            app_manifest.package_id,
            app_manifest.version,
            app_manifest.version_code,
            app_manifest.orientation,
            app_manifest.permissions.len()
        );
    }

    let target_strings = if !flags.targets.is_empty() {
        let mut expanded = Vec::new();
        for t in &flags.targets {
            let norm = t.trim().to_lowercase();
            if matches!(
                norm.as_str(),
                "declared" | "declaradas" | "declarados" | "manifiesto" | "manifest"
            ) {
                if !project.platforms.is_empty() {
                    expanded.extend(project.platforms.clone());
                } else if let Some(ref cfg) = manifest_cfg {
                    if !cfg.platforms.is_empty() {
                        expanded.extend(cfg.platforms.clone());
                    } else {
                        expanded.push(TargetPlatform::host_default().name().to_string());
                    }
                } else {
                    expanded.push(TargetPlatform::host_default().name().to_string());
                }
            } else {
                expanded.push(t.clone());
            }
        }
        expanded
    } else {
        vec![TargetPlatform::host_default().name().to_string()]
    };

    let targets = TargetPlatform::parse_list(&target_strings);
    fs::create_dir_all(&zentarget_root)
        .map_err(|e| format!("No se pudo crear {}: {}", zentarget_root.display(), e))?;

    let mut host_bin: Option<String> = None;
    let mut android_abis: Vec<(&'static str, PathBuf)> = Vec::new();
    for t in targets {
        let pkg_name = manifest_cfg
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or(&app_manifest.name);
        let pkg_ver = manifest_cfg
            .as_ref()
            .map(|c| c.version.as_str())
            .unwrap_or(&app_manifest.version);
        let res = compile_target_with_progress(
            &project.programs,
            &project.checked_map,
            &entry,
            &zentarget_root,
            t,
            flags.jobs,
            flags.rebuild,
            flags.release,
            Some(pkg_name),
            Some(pkg_ver),
        )?;
        if flags.verbose {
            let profile_label = if flags.release { "release (-O3)" } else { "dev (-O2)" };
            println!(
                "{} Target {} ({}) | {} | {} | -j{} | {} ms",
                cyan_bold("[LLVMZ]", color),
                bold(res.target.name(), color),
                res.target.triple(),
                profile_label,
                res.llvm_version,
                res.jobs_used,
                res.total_ms
            );
            for m in &res.modules {
                let state = if m.cached {
                    cyan_bold("[CACHED]", color)
                } else {
                    green_bold("[COMPILED]", color)
                };
                println!(
                    "  {} {} -> {} ({} ms)",
                    state,
                    relative_path(&m.source_path),
                    relative_path(&m.obj_path),
                    m.elapsed_ms
                );
            }
        }

        if t.android_abi().is_none() {
            let target_dir = if flags.release {
                zentarget_root.join("release").join(t.name())
            } else {
                zentarget_root.join(t.name())
            };
            if let Some(mpath) = emit_platform_manifest(t.name(), &target_dir, &app_manifest) {
                if flags.verbose {
                    println!(
                        "  {} => {}",
                        dim("[HZ · Manifest]", color),
                        relative_path(&mpath.display().to_string())
                    );
                }
            }
        }

        if let Some(abi) = t.android_abi() {
            android_abis.push((abi, PathBuf::from(&res.output_artifact)));
        }
        if can_run_native(t, res.is_executable) {
            host_bin = Some(res.output_artifact);
        }
    }

    if !android_abis.is_empty() && !flags.no_apk {
        let explicit_ks = flags.keystore.or_else(|| {
            manifest_cfg
                .as_ref()
                .and_then(|c| c.keystore.as_ref().map(PathBuf::from))
        });
        let ks_pass = flags
            .keystore_pass
            .or_else(|| manifest_cfg.as_ref().and_then(|c| c.keystore_pass.clone()));

        let report = build_android_apk_with_manifest(
            project_dir,
            &zentarget_root,
            &app_manifest,
            &android_abis,
            explicit_ks.as_deref(),
            ks_pass.as_deref(),
        )?;

        let ks_status = if report.keystore_auto_created {
            "Creado automáticamente".to_string()
        } else if report.keystore_matches_count > 1 {
            format!(
                "{} keystores idénticos verificados",
                report.keystore_matches_count
            )
        } else {
            "Keystore existente verificado".to_string()
        };
        println!(
            "{} => {} ({} bytes) | ABIs: {} | ZipAlign: 16KB | Firma: APK v2",
            green_bold("[HZ · APK]", color),
            bold(&report.apk_path.display().to_string(), color),
            report.apk_size,
            report.abis.join(", ")
        );
        if report.permissions_count > 0 {
            println!(
                "  [Permisos] {} permiso(s) inyectados en AndroidManifest.xml ({})",
                report.permissions_count, app_manifest.package_id
            );
        }
        println!(
            "  [Keystore] {} ({}) | SHA-256: {}",
            report.keystore_path.display(),
            ks_status,
            report.keystore_fingerprint
        );
        println!("  [DEX] {}", report.dex_mode);
    }

    if show_summary {
        let profile_short = if flags.release {
            "release (optimizado -O3)"
        } else {
            "dev (sin optimizar)"
        };
        let ms = build_timer.elapsed().as_millis();
        let elapsed_txt = if ms < 1000 {
            format!("{} ms", ms)
        } else {
            format!("{:.2}s", ms as f64 / 1000.0)
        };
        println!(
            "{}",
            cargo_status(
                "Terminado",
                &format!("`{}` en {}", profile_short, elapsed_txt),
                color
            )
        );
    }

    if run_after {
        let mut run_args = flags.extra_args.clone();
        run_args.extend(flags.native_args.clone());
        if let Some(bin_path) = host_bin {
            println!(
                "{}",
                cyan_bold(
                    &format!("--- Ejecución nativa no_std ({}) ---", relative_path(&bin_path)),
                    color
                )
            );
            let abs_bin = fs::canonicalize(&bin_path).unwrap_or_else(|_| PathBuf::from(&bin_path));
            let run_dir = entry
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let out = Command::new(&abs_bin)
                .args(&run_args)
                .current_dir(run_dir)
                .output()
                .map_err(|e| format!("Error ejecutando {}: {}", bin_path, e))?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if !out.status.success() {
                return Err(format!(
                    "El binario salió con código {:?}",
                    out.status.code()
                ));
            }
        } else {
            eprintln!(
                "{}",
                cargo_warn(
                    "no se generó un ejecutable nativo para este host; ejecutando en VMZ",
                    err_color
                )
            );
            let mut vm_args = vec![entry.to_string_lossy().into_owned()];
            vm_args.extend(run_args);
            let vm_res = execute_programs_with_args(&project.programs, &vm_args)
                .map_err(|d| project.source_map.format_diagnostic(&d))?;
            for line in vm_res.stdout {
                println!("{}", line);
            }
        }
    }

    Ok(())
}

pub(crate) fn can_run_native(target: TargetPlatform, is_executable: bool) -> bool {
    target.is_host_linux_x64() && is_executable
}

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

pub(crate) fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.contains(&path) {
        paths.push(path);
    }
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
            wrapper.push_str(&format!(
                "importar {}\n\n",
                zen_string_literal(&llvm_zen_canon)
            ));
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
            let native_dir = project_dir.join("target").join("zen-backend-native");
            let binary = assemble_link_linux_x64(&output_ir, &native_dir)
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
    let mut positional: Vec<&String> = Vec::new();
    for arg in args {
        if arg == "--release" || arg == "-O3" {
            release = true;
        } else {
            positional.push(arg);
        }
    }
    if positional.is_empty() {
        return Err("Uso: zen enlazar-ir <archivo.ll> [directorio_salida] [--release]".to_string());
    }
    let ir_path = PathBuf::from(positional[0]);
    if !ir_path.is_file() {
        return Err(format!("No existe el archivo LLVM IR '{}'", ir_path.display()));
    }
    let out_dir = positional
        .get(1)
        .map(|s| PathBuf::from(s.as_str()))
        .unwrap_or_else(|| PathBuf::from("zentarget/linux-x86_64"));
    let t0 = Instant::now();
    let binary = assemble_link_linux_x64_with_opt(&ir_path, &out_dir, release)
        .map_err(|e| format!("Error ensamblando/enlazando {}: {}", ir_path.display(), e))?;
    let color = stdout_color();
    println!(
        "{} {} -> {} [{}] ({} ms)",
        green_bold("[LLVMZ · IR]", color),
        ir_path.display(),
        cyan_bold(&relative_path(&binary.display().to_string()), color),
        if release { "-O3" } else { "-O2" },
        t0.elapsed().as_millis()
    );
    Ok(())
}

