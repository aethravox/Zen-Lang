pub(crate) mod build;
pub(crate) mod build_llvm_zen;
pub(crate) mod check_cmd;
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

    let mazen_mode = std::env::var("ZEN_MAZEN").ok().as_deref() == Some("1");
    let mentions_mz = rest
        .iter()
        .take_while(|a| a.as_str() != "--")
        .any(|a| !a.starts_with('-') && a.ends_with(".mz"));

    let has_manifest = mazen_mode
        && (zen_lang::hz::find_manifest(std::path::Path::new(".")).is_some() || mentions_mz);

    if !mazen_mode && (mentions_mz || matches!(sub, "mz" | "make")) {
        return Err(
            "Los archivos .mz son gestionados exclusivamente por 'mazen'. Usa: mazen build / mazen run / mazen check"
                .to_string(),
        );
    }

    match sub {
        "compilar" | "build" => {
            if has_manifest {
                check_mz::cmd_mz_with_opts(rest, Some(false))
            } else {
                build::cmd_build(rest, false)
            }
        }
        "ejecutar" | "run" => {
            if has_manifest {
                check_mz::cmd_mz_with_opts(rest, Some(true))
            } else {
                build::cmd_build(rest, true)
            }
        }
        "llvm-zen" | "backend-zen" => build_llvm_zen::cmd_llvm_zen(rest),
        "enlazar-ir" | "link-ir" | "emit-ir" => build_llvm_zen::cmd_link_ir(rest),
        "check" | "revisar" | "verificar" | "comprobar" => check_mz::cmd_check(rest),
        "apk" => build::cmd_apk(rest),
        "vm" => build_llvm_zen::cmd_vm(rest),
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
