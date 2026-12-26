// HZ · Registry — Cliente para el Registro de Paquetes, Módulos Globales y Targets de Zen Lang
// Conecta la CLI `zen` con https://aethravoxstudios.duckdns.org (metadatos -> repo GitHub / toolchains).

mod client;
mod install;

pub use client::*;
pub use install::*;

use std::env;
use std::fs;
use std::path::PathBuf;

use super::sanitize_pkg_name;

pub const DEFAULT_REGISTRY_URL: &str = "https://aethravoxstudios.duckdns.org";

const RESERVED_OFFICIAL_MODULES: &[&str] = &[
    "3dz", "fz", "hz", "llvmz", "rz", "sz", "vgz", "vmz", "3dzl", "fzl", "hzl", "llvmzl", "rzl",
    "szl", "vgzl", "vmzl", "zen", "std", "core",
];

pub const ALL_TARGET_GROUPS: &[&str] = &["linux", "android", "windows", "macos", "wasm"];

#[derive(Debug, Clone)]
pub struct RegistryPackageInfo {
    pub name: String,
    pub version: String,
    pub git_url: String,
    pub git_ref: String,
}

#[derive(Debug, Clone)]
pub struct GlobalPackageInstall {
    pub name: String,
    pub version: String,
    pub module_dir: PathBuf,
    pub git_url: String,
    pub git_ref: String,
    pub cached: bool,
}

#[derive(Debug, Clone)]
pub struct InstalledSummary {
    pub host_target: &'static str,
    pub targets: Vec<(String, bool, String)>,
    pub modules: Vec<(String, String, PathBuf)>,
    pub bins: Vec<(String, PathBuf)>,
}

/// Valida si un nombre está reservado para librerías oficiales de Zen Lang:
/// cualquier paquete terminado en `zl` (ej: `VGZL`, `3DZL`) o módulos estándar base.
pub fn is_reserved_official_name(name: &str) -> bool {
    let norm = name.trim().to_lowercase();
    if norm.ends_with("zl") {
        return true;
    }
    RESERVED_OFFICIAL_MODULES.contains(&norm.as_str())
}

pub fn validate_publishable_name(name: &str) -> Result<String, String> {
    let safe = sanitize_pkg_name(name)?;
    if is_reserved_official_name(&safe) {
        return Err(format!(
            "HZ · Registro: El nombre '{}' está reservado para paquetes oficiales de Zen Lang (terminación 'ZL' o módulo estándar).",
            safe
        ));
    }
    Ok(safe)
}

pub fn zen_home_dir() -> Result<PathBuf, String> {
    if let Ok(custom) = env::var("ZEN_HOME") {
        if !custom.trim().is_empty() {
            return Ok(PathBuf::from(custom));
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return Ok(PathBuf::from(home).join(".zen"));
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return Ok(PathBuf::from(profile).join(".zen"));
        }
    }
    Err("No se pudo determinar el directorio de usuario ($HOME) para ~/.zen".to_string())
}

pub fn global_modules_dir() -> Result<PathBuf, String> {
    Ok(zen_home_dir()?.join("modules"))
}

pub fn global_bin_dir() -> Result<PathBuf, String> {
    Ok(zen_home_dir()?.join("bin"))
}

pub fn global_targets_dir() -> Result<PathBuf, String> {
    Ok(zen_home_dir()?.join("targets"))
}

pub fn global_llvm_dir() -> Result<PathBuf, String> {
    Ok(zen_home_dir()?.join("llvm"))
}

pub fn host_target_group() -> &'static str {
    #[cfg(target_os = "android")]
    {
        return "android";
    }
    #[cfg(target_os = "windows")]
    {
        return "windows";
    }
    #[cfg(target_os = "macos")]
    {
        return "macos";
    }
    #[allow(unreachable_code)]
    "linux"
}

pub fn normalize_target_group(raw: &str) -> Option<&'static str> {
    let norm = raw
        .trim()
        .to_lowercase()
        .replace("target-", "")
        .replace("target_", "");
    match norm.as_str() {
        "linux" | "linux64" | "linux-x86_64" | "linux-x64" | "linux-arm64" => Some("linux"),
        "android" | "android64" | "android32" | "android-arm64" | "android-arm32"
        | "android-x86_64" | "apk" => Some("android"),
        "windows" | "win" | "win64" | "windows64" | "windows-x86_64" | "windows-x64" => {
            Some("windows")
        }
        "macos" | "mac" | "darwin" | "macos-arm64" | "macos-x86_64" => Some("macos"),
        "wasm" | "wasm32" | "webassembly" => Some("wasm"),
        _ => None,
    }
}

pub fn is_target_group_installed(group: &str) -> bool {
    if group == host_target_group() {
        return true;
    }
    if env::var("ZEN_ALL_TARGETS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return true;
    }
    if let Ok(tdir) = global_targets_dir() {
        let gdir = tdir.join(group);
        return gdir.join("installed.json").is_file() || gdir.is_dir();
    }
    false
}

pub fn ensure_target_installed(group: &str) -> Result<(), String> {
    if is_target_group_installed(group) {
        return Ok(());
    }
    Err(format!(
        "El módulo de plataforma '{}' no está instalado en este equipo (Zen incluye solo tu sistema actual '{}' por defecto).\n  -> Instálalo con: zen install target-{}\n  -> O si ya tienes LLVM multi-target en tu sistema: zen install target-{} --local",
        group,
        host_target_group(),
        group,
        group
    ))
}


pub fn get_registry_url(explicit: Option<&str>) -> String {
    if let Some(u) = explicit {
        let t = u.trim().trim_end_matches('/');
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Ok(env_url) = env::var("ZEN_REGISTRY_URL") {
        let t = env_url.trim().trim_end_matches('/');
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Ok(dir) = zen_home_dir() {
        if let Ok(saved) = fs::read_to_string(dir.join("registry")) {
            let t = saved.trim().trim_end_matches('/');
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    DEFAULT_REGISTRY_URL.to_string()
}

pub fn save_registry_url(url: &str) -> Result<PathBuf, String> {
    let cleaned = url.trim().trim_end_matches('/');
    if !cleaned.starts_with("https://") && !cleaned.starts_with("http://") {
        return Err(format!(
            "URL de registro inválida '{}'. Debe empezar con https:// o http://",
            url
        ));
    }
    let dir = zen_home_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando {}: {}", dir.display(), e))?;
    let path = dir.join("registry");
    fs::write(&path, format!("{}\n", cleaned))
        .map_err(|e| format!("Error guardando {}: {}", path.display(), e))?;
    Ok(path)
}

pub fn save_credentials(token: &str, registry_url: Option<&str>) -> Result<PathBuf, String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("El token no puede estar vacío.".to_string());
    }
    let dir = zen_home_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando {}: {}", dir.display(), e))?;
    if let Some(url) = registry_url {
        save_registry_url(url)?;
    }
    let cred_path = dir.join("credentials");
    fs::write(&cred_path, format!("{}\n", trimmed))
        .map_err(|e| format!("Error guardando credenciales: {}", e))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&cred_path, fs::Permissions::from_mode(0o600));
    }

    Ok(cred_path)
}

pub fn load_credentials() -> Result<String, String> {
    if let Ok(tok) = env::var("ZEN_REGISTRY_TOKEN") {
        if !tok.trim().is_empty() {
            return Ok(tok.trim().to_string());
        }
    }
    let dir = zen_home_dir()?;
    let cred_path = dir.join("credentials");
    let raw = fs::read_to_string(&cred_path).map_err(|_| {
        "No has iniciado sesión. Ejecuta `zen login --token <tu_token>` primero.".to_string()
    })?;
    let tok = raw.trim().to_string();
    if tok.is_empty() {
        return Err("El archivo de credenciales está vacío. Ejecuta `zen login`.".to_string());
    }
    Ok(tok)
}

pub fn clear_credentials() -> Result<bool, String> {
    let dir = zen_home_dir()?;
    let cred_path = dir.join("credentials");
    if cred_path.exists() {
        fs::remove_file(&cred_path).map_err(|e| format!("Error cerrando sesión: {}", e))?;
        Ok(true)
    } else {
        Ok(false)
    }
}
