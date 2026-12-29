use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use zen_lang::core::color::{
    bold, cargo_status, cargo_warn, cyan_bold, dim, green_bold, relative_path,
    stderr_color, stdout_color,
};
use zen_lang::hz::apk::build_android_apk_with_manifest;
use zen_lang::hz::manifest::{emit_platform_manifest, load_or_create_app_manifest};
use zen_lang::hz::registry::ensure_target_installed;
use zen_lang::hz::{find_manifest, parse_make_zen};
use zen_lang::llvmz::{compile_target_with_profile, TargetPlatform};
use zen_lang::load_project_with_deps;
use zen_lang::vmz::execute_programs_with_args;

use super::flags::{find_std_root, parse_common_flags, resolve_entry_deps, resolve_zentarget_root};

pub(crate) fn cmd_apk(args: &[String]) -> Result<(), String> {
    ensure_target_installed("android")?;
    let mut adjusted = args.to_vec();
    if !adjusted.iter().any(|a| a == "--target" || a == "--plataforma") {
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

fn find_wasm_runner() -> Option<&'static str> {
    for tool in ["wasmtime", "wasmer"] {
        if Command::new(tool).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return Some(tool);
        }
    }
    None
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
    let zm_origin = if app_manifest.auto_created { "creado por defecto" } else { "leído" };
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
            if matches!(norm.as_str(), "declared" | "declaradas" | "declarados" | "manifiesto" | "manifest") {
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
    let mut wasm_bin: Option<String> = None;
    let mut android_abis: Vec<(&'static str, PathBuf)> = Vec::new();
    for t in targets {
        let res = compile_target_with_profile(
            &project.programs,
            &project.checked_map,
            &entry,
            &zentarget_root,
            t,
            flags.jobs,
            flags.rebuild,
            flags.release,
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
                let state = if m.cached { cyan_bold("[CACHED]", color) } else { green_bold("[COMPILED]", color) };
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
        } else if t == TargetPlatform::Wasm32 && res.output_artifact.ends_with(".wasm") {
            wasm_bin = Some(res.output_artifact);
        }
    }

    if !android_abis.is_empty() && !flags.no_apk {
        let explicit_ks = flags.keystore.or_else(|| {
            manifest_cfg.as_ref().and_then(|c| c.keystore.as_ref().map(PathBuf::from))
        });
        let ks_pass = flags.keystore_pass.or_else(|| manifest_cfg.as_ref().and_then(|c| c.keystore_pass.clone()));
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
            format!("{} keystores idénticos verificados", report.keystore_matches_count)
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
        let profile_short = if flags.release { "release (optimizado -O3)" } else { "dev (sin optimizar)" };
        let ms = build_timer.elapsed().as_millis();
        let elapsed_txt = if ms < 1000 { format!("{} ms", ms) } else { format!("{:.2}s", ms as f64 / 1000.0) };
        println!("{}", cargo_status("Terminado", &format!("`{}` en {}", profile_short, elapsed_txt), color));
    }

    if run_after {
        let mut run_args = flags.extra_args.clone();
        run_args.extend(flags.native_args.clone());
        let run_dir = entry.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        if let Some(bin_path) = host_bin {
            println!("{}", cyan_bold(&format!("--- Ejecución nativa no_std ({}) ---", relative_path(&bin_path)), color));
            let abs_bin = fs::canonicalize(&bin_path).unwrap_or_else(|_| PathBuf::from(&bin_path));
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
                return Err(format!("El binario salió con código {:?}", out.status.code()));
            }
        } else if let Some((wasm_path, runner)) = wasm_bin.zip(find_wasm_runner()) {
            println!("{}", cyan_bold(&format!("--- Ejecución WASI ({}: {}) ---", runner, relative_path(&wasm_path)), color));
            let abs_wasm = fs::canonicalize(&wasm_path).unwrap_or_else(|_| PathBuf::from(&wasm_path));
            let out = Command::new(runner)
                .arg(&abs_wasm)
                .args(&run_args)
                .current_dir(run_dir)
                .output()
                .map_err(|e| format!("Error ejecutando {} con {}: {}", wasm_path, runner, e))?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if !out.status.success() {
                return Err(format!("El módulo WASM salió con código {:?}", out.status.code()));
            }
        } else {
            eprintln!("{}", cargo_warn("no se generó un ejecutable nativo para este host; ejecutando en VMZ", err_color));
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
    target.is_host_native() && is_executable
}

pub(crate) fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.contains(&path) {
        paths.push(path);
    }
}
