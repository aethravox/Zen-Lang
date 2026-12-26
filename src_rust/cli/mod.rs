pub(crate) mod build;
pub(crate) mod check_mz;
pub(crate) mod flags;
pub(crate) mod pkg;
pub(crate) mod registry_cmds;
pub(crate) mod system_translate;

use zen_lang::llvmz::detect_jobs;

pub(crate) fn dispatch(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        flags::print_help();
        return Ok(());
    }

    let sub = args[0].as_str();
    let rest = &args[1..];

    match sub {
        "compilar" | "build" => build::cmd_build(rest, false),
        "ejecutar" | "run" => build::cmd_build(rest, true),
        "llvm-zen" | "backend-zen" => build::cmd_llvm_zen(rest),
        "check" | "revisar" | "verificar" | "comprobar" => check_mz::cmd_check(rest),
        "apk" => build::cmd_apk(rest),
        "vm" => build::cmd_vm(rest),
        "nuevo" | "new" => pkg::cmd_new(rest),
        "agregar" | "add" => pkg::cmd_add(rest),
        "instalar" | "install" => pkg::cmd_install(rest),
        "desinstalar" | "uninstall" => pkg::cmd_uninstall(rest),
        "instalados" | "list" => pkg::cmd_list(),
        "target" | "targets" | "plataforma" => pkg::cmd_target(rest),
        "czl" | "contar" => check_mz::cmd_czl(rest),
        "mz" | "make" => check_mz::cmd_mz(rest),
        "shader" | "sz" => check_mz::cmd_shader(rest),
        "limpiar" | "clean" => check_mz::cmd_clean(rest),
        "system" | "sistema" => system_translate::cmd_system(rest),
        "traducir" | "translate" => system_translate::cmd_translate(rest),
        "login" | "iniciar-sesion" => registry_cmds::cmd_login(rest),
        "logout" | "cerrar-sesion" => registry_cmds::cmd_logout(),
        "registro" | "registry" => registry_cmds::cmd_registry(rest),
        "publicar" | "publish" => registry_cmds::cmd_publish(rest),
        "buscar" | "search" => registry_cmds::cmd_search(rest),
        "version" | "--version" => {
            println!(
                "Zen Lang 0.1.0 — Backend: LLVM 23 | Núcleos detectados: {}",
                detect_jobs(None)
            );
            Ok(())
        }
        other => {
            if other.ends_with(".zen") {
                build::cmd_build(args, true)
            } else {
                Err(format!(
                    "Subcomando desconocido '{}'. Usa `zen --help`.",
                    other
                ))
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) fn dispatch_mazen(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        flags::print_mazen_help();
        return Ok(());
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    let has_manifest = zen_lang::hz::find_manifest(std::path::Path::new(".")).is_some()
        || rest
            .iter()
            .take_while(|a| a.as_str() != "--")
            .any(|a| !a.starts_with('-') && a.ends_with(".mz"));

    match sub {
        "build" | "compilar" => {
            if has_manifest {
                check_mz::cmd_mz_with_opts(rest, Some(false))
            } else {
                build::cmd_build(rest, false)
            }
        }
        "run" | "ejecutar" => {
            if has_manifest {
                check_mz::cmd_mz_with_opts(rest, Some(true))
            } else {
                build::cmd_build(rest, true)
            }
        }
        "check" | "revisar" | "verificar" | "comprobar" => check_mz::cmd_check(rest),
        "new" | "nuevo" => pkg::cmd_new(rest),
        "add" | "agregar" => pkg::cmd_add(rest),
        "install" | "instalar" => pkg::cmd_install(rest),
        "uninstall" | "desinstalar" => pkg::cmd_uninstall(rest),
        "list" | "instalados" => pkg::cmd_list(),
        "target" | "targets" | "plataforma" => pkg::cmd_target(rest),
        "clean" | "limpiar" => check_mz::cmd_clean(rest),
        "czl" | "contar" => check_mz::cmd_czl(rest),
        "apk" => build::cmd_apk(rest),
        "vm" => build::cmd_vm(rest),
        "shader" | "sz" => check_mz::cmd_shader(rest),
        "system" | "sistema" => system_translate::cmd_system_with_bin(rest, "mazen"),
        "login" | "iniciar-sesion" => registry_cmds::cmd_login(rest),
        "logout" | "cerrar-sesion" => registry_cmds::cmd_logout(),
        "registry" | "registro" => registry_cmds::cmd_registry(rest),
        "publish" | "publicar" => registry_cmds::cmd_publish(rest),
        "search" | "buscar" => registry_cmds::cmd_search(rest),
        "version" | "--version" | "-V" => {
            println!(
                "MaZen 0.1.0 (Zen Lang) — Backend: LLVM 23 | Núcleos detectados: {}",
                detect_jobs(None)
            );
            Ok(())
        }
        other => {
            if other.ends_with(".mz") {
                check_mz::cmd_mz_with_opts(args, None)
            } else {
                Err(format!(
                    "Subcomando desconocido '{}'. Usa `mazen --help`.",
                    other
                ))
            }
        }
    }
}
