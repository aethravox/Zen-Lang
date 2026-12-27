use std::io::{self, Write};
use std::path::PathBuf;

use zen_lang::hz::registry::{
    clear_credentials, extract_json_string, get_registry_url, publish_project, save_credentials,
    save_registry_url, search_registry,
};

use super::flags::parse_url_flag;

pub(crate) fn cmd_login(args: &[String]) -> Result<(), String> {
    let mut token: Option<String> = None;
    let url = parse_url_flag(args);
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--token" || args[i] == "-t") && i + 1 < args.len() {
            token = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        if args[i] == "--url" || args[i] == "--registry" || args[i] == "--registro" {
            i += 2;
            continue;
        }
        if !args[i].starts_with('-') && token.is_none() {
            token = Some(args[i].clone());
        }
        i += 1;
    }

    let final_token = match token {
        Some(t) => t,
        None => {
            print!("Pega tu token de acceso del registro Zen: ");
            io::stdout().flush().map_err(|e| e.to_string())?;
            let mut buf = String::new();
            io::stdin()
                .read_line(&mut buf)
                .map_err(|e| format!("Error leyendo token: {}", e))?;
            buf.trim().to_string()
        }
    };

    let cred_path = save_credentials(&final_token, url.as_deref())?;
    println!(
        "[HZ · Registro] Sesión guardada en {}\n  -> Servidor activo: {}",
        cred_path.display(),
        get_registry_url(url.as_deref())
    );
    Ok(())
}

pub(crate) fn cmd_logout() -> Result<(), String> {
    if clear_credentials()? {
        println!("[HZ · Registro] Sesión cerrada correctamente.");
    } else {
        println!("[HZ · Registro] No había ninguna sesión guardada.");
    }
    Ok(())
}

pub(crate) fn cmd_registry(args: &[String]) -> Result<(), String> {
    if let Some(new_url) = args.first() {
        let p = save_registry_url(new_url)?;
        println!(
            "[HZ · Registro] URL configurada en {} -> {}",
            p.display(),
            get_registry_url(None)
        );
    } else {
        println!("Registro Zen actual: {}", get_registry_url(None));
    }
    Ok(())
}

pub(crate) fn cmd_publish(args: &[String]) -> Result<(), String> {
    let url = parse_url_flag(args);
    let project_dir = PathBuf::from(".");
    println!(
        "[HZ · Registro] Publicando paquete en {} ...",
        get_registry_url(url.as_deref())
    );
    let resp = publish_project(&project_dir, url.as_deref())?;
    let repo_url = extract_json_string(&resp, "git_url")
        .or_else(|| extract_json_string(&resp, "repo_url"))
        .or_else(|| extract_json_string(&resp, "url"));
    let git_ref = extract_json_string(&resp, "git_ref")
        .or_else(|| extract_json_string(&resp, "branch"))
        .or_else(|| extract_json_string(&resp, "version"));

    if let Some(r) = repo_url {
        println!(
            "[HZ · Registro] ¡Publicado con éxito!\n  -> Repositorio: {}\n  -> Versión/Rama: {}",
            r,
            git_ref.unwrap_or_else(|| "publicada".to_string())
        );
    } else {
        println!("[HZ · Registro] Respuesta del servidor:\n{}", resp);
    }
    Ok(())
}

pub(crate) fn cmd_search(args: &[String]) -> Result<(), String> {
    let url = parse_url_flag(args);
    let query = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
        .unwrap_or("");
    let resp = search_registry(query, url.as_deref())?;
    println!("{}", resp);
    Ok(())
}
