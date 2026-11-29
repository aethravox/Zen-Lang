// HZ · Registry — Cliente para el Registro de Paquetes, Módulos Globales y Targets de Zen Lang
// Conecta la CLI `zen` con https://aethravoxstudios.duckdns.org (metadatos -> repo GitHub / toolchains).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{
    collect_zen_files, find_manifest, parse_make_zen, resolve_project_dependencies,
    sanitize_pkg_name,
};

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

pub fn install_target_module(
    raw_group: &str,
    local_only: bool,
    explicit_url: Option<&str>,
) -> Result<PathBuf, String> {
    let group = normalize_target_group(raw_group).ok_or_else(|| {
        format!(
            "Plataforma '{}' desconocida. Opciones válidas: linux, android, windows, macos, wasm, all",
            raw_group
        )
    })?;

    let targets_dir = global_targets_dir()?;
    let dest = targets_dir.join(group);
    fs::create_dir_all(&dest).map_err(|e| format!("Error creando {}: {}", dest.display(), e))?;

    let mut mode = if group == host_target_group() {
        "host-builtin".to_string()
    } else if local_only {
        "local-llvm".to_string()
    } else {
        let base_url = get_registry_url(explicit_url);
        let endpoint = format!(
            "{}/api/zen/toolchains/{}?host={}-{}",
            base_url,
            group,
            env::consts::OS,
            env::consts::ARCH
        );
        match http_get(&endpoint, None) {
            Ok(body) => {
                if let Some(git_url) = extract_json_string(&body, "git_url")
                    .or_else(|| extract_json_string(&body, "repo_url"))
                {
                    let git_ref = extract_json_string(&body, "git_ref")
                        .or_else(|| extract_json_string(&body, "branch"))
                        .unwrap_or_else(|| "main".to_string());
                    let repo_dir = dest.join("bundle");
                    if repo_dir.exists() {
                        let _ = fs::remove_dir_all(&repo_dir);
                    }
                    clone_git_repo(&git_url, Some(&git_ref), &repo_dir)?;
                    format!("registry-git ({}#{})", git_url, git_ref)
                } else if let Some(dl_url) = extract_json_string(&body, "download_url")
                    .or_else(|| extract_json_string(&body, "archive_url"))
                    .or_else(|| extract_json_string(&body, "url"))
                {
                    download_and_extract_toolchain(&dl_url, &dest)?;
                    format!("registry-archive ({})", dl_url)
                } else {
                    return Err(format!(
                        "El servidor ({}) no devolvió 'git_url' ni 'download_url' para el módulo '{}'.\nRespuesta: {}",
                        endpoint, group, body
                    ));
                }
            }
            Err(err) => {
                let _ = fs::remove_dir_all(&dest);
                return Err(format!(
                    "No se pudo descargar el módulo de plataforma '{}' desde el registro:\n  {}\n  -> Si ya cuentas con LLVM multi-target local, puedes activarlo con: zen install target-{} --local",
                    group, err, group
                ));
            }
        }
    };

    if group == host_target_group() && !local_only {
        mode = "host-builtin".to_string();
    }

    let marker = format!(
        "{{\"group\":\"{}\",\"mode\":\"{}\",\"host\":\"{}-{}\"}}\n",
        group,
        json_escape(&mode),
        env::consts::OS,
        env::consts::ARCH
    );
    fs::write(dest.join("installed.json"), marker)
        .map_err(|e| format!("Error guardando estado de target '{}': {}", group, e))?;

    Ok(dest)
}

fn download_and_extract_toolchain(url: &str, dest: &Path) -> Result<(), String> {
    let lower = url.to_lowercase();
    let ext = if lower.ends_with(".zip") {
        "zip"
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        "tar.gz"
    } else {
        "tar.gz"
    };
    let archive_path = dest.join(format!("toolchain.{}", ext));

    let dl_out = Command::new("curl")
        .arg("-sSL")
        .arg("--fail-with-body")
        .arg("--max-time")
        .arg("180")
        .arg("-o")
        .arg(&archive_path)
        .arg(url)
        .output()
        .map_err(|e| format!("No se pudo ejecutar curl para descargar toolchain: {}", e))?;

    if !dl_out.status.success() {
        let _ = fs::remove_file(&archive_path);
        return Err(format!(
            "Error descargando {}: {}",
            url,
            String::from_utf8_lossy(&dl_out.stderr)
        ));
    }

    let extract_res = if ext == "zip" {
        Command::new("unzip")
            .arg("-o")
            .arg(&archive_path)
            .arg("-d")
            .arg(dest)
            .output()
    } else {
        Command::new("tar")
            .arg("-xzf")
            .arg(&archive_path)
            .arg("-C")
            .arg(dest)
            .output()
    };

    let _ = fs::remove_file(&archive_path);

    let out = extract_res.map_err(|e| format!("Error extrayendo toolchain ({}): {}", ext, e))?;
    if !out.status.success() {
        return Err(format!(
            "Fallo extrayendo toolchain:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

pub fn install_global_package(
    spec: &str,
    explicit_ver: Option<&str>,
    explicit_url: Option<&str>,
    force_refresh: bool,
) -> Result<GlobalPackageInstall, String> {
    let (raw_name, inline_ver) = if let Some((n, v)) = spec.split_once('@') {
        (n, Some(v))
    } else {
        (spec, None)
    };
    let pkg_name = sanitize_pkg_name(raw_name)?;
    let requested_ver = explicit_ver
        .or(inline_ver)
        .map(|v| v.trim().trim_start_matches('v'))
        .filter(|v| !v.is_empty())
        .unwrap_or("latest");

    let modules_dir = global_modules_dir()?;
    fs::create_dir_all(&modules_dir)
        .map_err(|e| format!("Error creando {}: {}", modules_dir.display(), e))?;

    let dest = modules_dir.join(&pkg_name);
    let marker = dest.join(".zen_registry_version");

    if dest.exists()
        && !force_refresh
        && requested_ver != "latest"
        && dest.join(".git").exists()
        && fs::read_to_string(&marker)
            .map(|s| s.trim() == requested_ver)
            .unwrap_or(false)
    {
        return Ok(GlobalPackageInstall {
            name: pkg_name,
            version: requested_ver.to_string(),
            module_dir: dest,
            git_url: "cache".to_string(),
            git_ref: requested_ver.to_string(),
            cached: true,
        });
    }

    let info = resolve_registry_package(&pkg_name, requested_ver, explicit_url)?;
    if !info.git_url.starts_with("https://") && !info.git_url.starts_with("http://") {
        return Err(format!(
            "HZ · Registro: URL git inválida '{}'",
            info.git_url
        ));
    }

    if dest.exists() {
        fs::remove_dir_all(&dest)
            .map_err(|e| format!("Error limpiando {}: {}", dest.display(), e))?;
    }

    clone_git_repo(&info.git_url, Some(&info.git_ref), &dest)?;
    let resolved_ver = if requested_ver == "latest" {
        info.git_ref.clone()
    } else {
        info.version.clone()
    };
    let _ = fs::write(&marker, format!("{}\n", resolved_ver));

    // Resolver dependencias transitivas del paquete instalado dentro de su propio zentarget
    let pkg_zentarget = dest.join("zentarget");
    let _ = resolve_project_dependencies(&dest, &pkg_zentarget, force_refresh)?;

    Ok(GlobalPackageInstall {
        name: pkg_name,
        version: resolved_ver,
        module_dir: dest,
        git_url: info.git_url,
        git_ref: info.git_ref,
        cached: false,
    })
}

pub fn uninstall_global_item(raw_name: &str) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.starts_with("target-") || trimmed.starts_with("target_") {
        let group = normalize_target_group(trimmed)
            .ok_or_else(|| format!("Target '{}' desconocido.", trimmed))?;
        let dir = global_targets_dir()?.join(group);
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .map_err(|e| format!("Error eliminando {}: {}", dir.display(), e))?;
            return Ok(format!("Módulo de plataforma '{}' desinstalado.", group));
        }
        return Ok(format!("El módulo '{}' no estaba instalado.", group));
    }

    let safe = sanitize_pkg_name(trimmed)?;
    let mut removed_any = false;
    let mod_dir = global_modules_dir()?.join(&safe);
    if mod_dir.exists() {
        fs::remove_dir_all(&mod_dir)
            .map_err(|e| format!("Error eliminando {}: {}", mod_dir.display(), e))?;
        removed_any = true;
    }
    let bin_name = if cfg!(windows) {
        format!("{}.exe", safe)
    } else {
        safe.clone()
    };
    let bin_path = global_bin_dir()?.join(&bin_name);
    if bin_path.exists() {
        let _ = fs::remove_file(&bin_path);
        removed_any = true;
    }
    if removed_any {
        Ok(format!("Paquete global '{}' desinstalado.", safe))
    } else {
        Ok(format!("El paquete '{}' no estaba instalado.", safe))
    }
}

pub fn list_installed_summary() -> InstalledSummary {
    let host = host_target_group();
    let mut targets = Vec::new();
    let tdir = global_targets_dir().ok();
    for &g in ALL_TARGET_GROUPS {
        let installed = is_target_group_installed(g);
        let note = if g == host {
            "incluido (sistema actual)".to_string()
        } else if installed {
            if let Some(ref td) = tdir {
                let meta =
                    fs::read_to_string(td.join(g).join("installed.json")).unwrap_or_default();
                extract_json_string(&meta, "mode").unwrap_or_else(|| "instalado".to_string())
            } else {
                "instalado".to_string()
            }
        } else {
            "no instalado".to_string()
        };
        targets.push((g.to_string(), installed, note));
    }

    let mut modules = Vec::new();
    if let Ok(mdir) = global_modules_dir() {
        if let Ok(entries) = fs::read_dir(mdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let ver = fs::read_to_string(p.join(".zen_registry_version"))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| "dev".to_string());
                    modules.push((name, ver, p));
                }
            }
        }
    }
    modules.sort_by(|a, b| a.0.cmp(&b.0));

    let mut bins = Vec::new();
    if let Ok(bdir) = global_bin_dir() {
        if let Ok(entries) = fs::read_dir(bdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    bins.push((name, p));
                }
            }
        }
    }
    bins.sort_by(|a, b| a.0.cmp(&b.0));

    InstalledSummary {
        host_target: host,
        targets,
        modules,
        bins,
    }
}

fn clone_git_repo(url: &str, git_ref: Option<&str>, dest: &Path) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("-c")
        .arg("protocol.ext.allow=never")
        .arg("clone")
        .arg("--depth")
        .arg("1");
    if let Some(r) = git_ref {
        if !r.is_empty() && !r.starts_with('-') {
            cmd.arg("--branch").arg(r);
        }
    }
    cmd.arg("--").arg(url).arg(dest);
    let out = cmd
        .output()
        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "HZ: Error clonando {}:\n{}",
            url,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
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

pub fn resolve_registry_package(
    name: &str,
    version: &str,
    explicit_url: Option<&str>,
) -> Result<RegistryPackageInfo, String> {
    let safe_name = sanitize_pkg_name(name)?;
    let clean_ver = version.trim().trim_start_matches('v');
    if clean_ver.is_empty() {
        return Err(format!("HZ: Versión inválida para '{}'", name));
    }

    let base_url = get_registry_url(explicit_url);
    let endpoint = format!("{}/api/zen/packages/{}/{}", base_url, safe_name, clean_ver);
    let body = http_get(&endpoint, None)?;

    let git_url = extract_json_string(&body, "git_url")
        .or_else(|| extract_json_string(&body, "repo_url"))
        .or_else(|| extract_json_string(&body, "url"))
        .ok_or_else(|| {
            format!(
                "HZ · Registro: El servidor ({}) no devolvió 'git_url' para {} v{}.\nRespuesta: {}",
                endpoint, safe_name, clean_ver, body
            )
        })?;

    let git_ref = extract_json_string(&body, "git_ref")
        .or_else(|| extract_json_string(&body, "branch"))
        .or_else(|| extract_json_string(&body, "tag"))
        .unwrap_or_else(|| clean_ver.to_string());

    let resolved_ver =
        extract_json_string(&body, "version").unwrap_or_else(|| clean_ver.to_string());

    Ok(RegistryPackageInfo {
        name: safe_name,
        version: resolved_ver,
        git_url,
        git_ref,
    })
}

pub fn search_registry(query: &str, explicit_url: Option<&str>) -> Result<String, String> {
    let base_url = get_registry_url(explicit_url);
    let encoded = url_encode(query.trim());
    let endpoint = format!("{}/api/zen/packages/search?q={}", base_url, encoded);
    http_get(&endpoint, None)
}

pub fn publish_project(project_dir: &Path, explicit_url: Option<&str>) -> Result<String, String> {
    let manifest_path = find_manifest(project_dir).ok_or_else(|| {
        "No se encontró Make.mz en la carpeta actual. Crea un proyecto con `zen nuevo` primero."
            .to_string()
    })?;
    let cfg = parse_make_zen(&manifest_path)?;
    let pkg_name = validate_publishable_name(&cfg.name)?;
    let version = cfg.version.trim().trim_start_matches('v').to_string();
    if version.is_empty() {
        return Err("Make.mz debe definir una versión válida (ej: version \"1.0.0\").".to_string());
    }

    let token = load_credentials()?;
    let files = collect_publishable_files(project_dir)?;
    if files.is_empty() {
        return Err("No se encontraron archivos .zen ni manifiestos para publicar.".to_string());
    }

    let mut payload = String::new();
    payload.push('{');
    payload.push_str(&format!("\"name\":\"{}\",", json_escape(&pkg_name)));
    payload.push_str(&format!("\"version\":\"{}\",", json_escape(&version)));
    payload.push_str("\"files\":[");
    for (idx, (rel_path, content)) in files.iter().enumerate() {
        if idx > 0 {
            payload.push(',');
        }
        payload.push_str(&format!(
            "{{\"path\":\"{}\",\"content\":\"{}\"}}",
            json_escape(rel_path),
            json_escape(content)
        ));
    }
    payload.push_str("]}");

    let base_url = get_registry_url(explicit_url);
    let endpoint = format!("{}/api/zen/packages/publish", base_url);
    http_post_json(&endpoint, &payload, Some(&token))
}

fn collect_publishable_files(project_dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut zen_paths = Vec::new();
    collect_zen_files(project_dir, &mut zen_paths)?;

    let mut all_paths = zen_paths;
    for extra in ["Make.mz", "Zen.mz", "Manifest.zm", "README.md"] {
        let p = project_dir.join(extra);
        if p.is_file() {
            all_paths.push(p);
        }
    }
    all_paths.sort();
    all_paths.dedup();

    let mut out = Vec::new();
    for p in all_paths {
        let rel = p
            .strip_prefix(project_dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let content = fs::read_to_string(&p)
            .map_err(|e| format!("Error leyendo {} para publicar: {}", p.display(), e))?;
        out.push((rel, content));
    }
    Ok(out)
}

fn http_get(url: &str, token: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--fail-with-body")
        .arg("-L")
        .arg("--max-time")
        .arg("20");
    if let Some(tok) = token {
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", tok));
    }
    cmd.arg(url);

    let out = cmd.output().map_err(|e| {
        format!(
            "No se pudo ejecutar 'curl' para contactar al registro ({}): {}",
            url, e
        )
    })?;
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        let err_txt = String::from_utf8_lossy(&out.stderr);
        let detail = if body.trim().is_empty() {
            err_txt.trim().to_string()
        } else {
            body
        };
        return Err(format!("Error consultando {}: {}", url, detail));
    }
    Ok(body)
}

fn http_post_json(url: &str, json_body: &str, token: Option<&str>) -> Result<String, String> {
    let temp_dir = env::temp_dir();
    let payload_file = temp_dir.join(format!("zen_pub_{}.json", std::process::id()));
    fs::write(&payload_file, json_body)
        .map_err(|e| format!("Error creando payload temporal: {}", e))?;

    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--fail-with-body")
        .arg("-X")
        .arg("POST")
        .arg("--max-time")
        .arg("60")
        .arg("-H")
        .arg("Content-Type: application/json");
    if let Some(tok) = token {
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", tok));
    }
    cmd.arg("--data-binary")
        .arg(format!("@{}", payload_file.display()))
        .arg(url);

    let out = cmd.output();
    let _ = fs::remove_file(&payload_file);

    let out =
        out.map_err(|e| format!("No se pudo ejecutar 'curl' para publicar en {}: {}", url, e))?;
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        let err_txt = String::from_utf8_lossy(&out.stderr);
        let detail = if body.trim().is_empty() {
            err_txt.trim().to_string()
        } else {
            body
        };
        return Err(format!("Error publicando en {}: {}", url, detail));
    }
    Ok(body)
}

pub fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut search_from = 0usize;
    while let Some(rel_idx) = json[search_from..].find(&needle) {
        let key_end = search_from + rel_idx + needle.len();
        let rest = json[key_end..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_rest = after_colon.trim_start();
            if let Some(inner) = val_rest.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = inner.chars();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        match chars.next() {
                            Some('n') => out.push('\n'),
                            Some('r') => out.push('\r'),
                            Some('t') => out.push('\t'),
                            Some('"') => out.push('"'),
                            Some('\\') => out.push('\\'),
                            Some('/') => out.push('/'),
                            Some(other) => out.push(other),
                            None => break,
                        }
                    } else if c == '"' {
                        return Some(out);
                    } else {
                        out.push(c);
                    }
                }
            }
        }
        search_from = key_end;
    }
    None
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}
