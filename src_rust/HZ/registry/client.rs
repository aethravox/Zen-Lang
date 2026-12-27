use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::hz::{collect_zen_files, find_manifest, parse_make_zen, sanitize_pkg_name};

use super::{
    get_registry_url, load_credentials, validate_publishable_name, RegistryPackageInfo,
};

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

#[derive(Debug, Clone)]
pub struct PublishPackage {
    pub name: String,
    pub version: String,
    pub files: Vec<(String, String)>,
    pub skipped_zen: Vec<String>,
}

impl PublishPackage {
    pub fn total_bytes(&self) -> usize {
        self.files.iter().map(|(_, c)| c.len()).sum()
    }
}

fn validate_semver(raw: &str) -> Result<String, String> {
    let clean = raw.trim().trim_start_matches('v').to_string();
    if clean.is_empty() {
        return Err("Make.mz debe definir una versión válida (ej: version \"1.0.0\").".to_string());
    }
    let core = clean
        .split(['-', '+'])
        .next()
        .unwrap_or(clean.as_str());
    let parts: Vec<&str> = core.split('.').collect();
    if !(2..=3).contains(&parts.len())
        || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(format!(
            "Versión '{}' inválida en Make.mz (usa formato semántico, ej: \"0.1.0\" o \"1.0.0\").",
            raw
        ));
    }
    Ok(clean)
}

pub fn prepare_publish_package(
    project_dir: &Path,
    included_zen_files: Option<&[std::path::PathBuf]>,
) -> Result<PublishPackage, String> {
    let manifest_path = find_manifest(project_dir).ok_or_else(|| {
        "No se encontró Make.mz en la carpeta actual. Crea un proyecto con `zen nuevo` primero."
            .to_string()
    })?;
    let cfg = parse_make_zen(&manifest_path)?;
    let pkg_name = validate_publishable_name(&cfg.name)?;
    let version = validate_semver(&cfg.version)?;

    let (files, skipped_zen) = collect_publishable_files(project_dir, included_zen_files)?;
    if files.is_empty() {
        return Err("No se encontraron archivos .zen ni manifiestos para publicar.".to_string());
    }
    Ok(PublishPackage {
        name: pkg_name,
        version,
        files,
        skipped_zen,
    })
}

pub fn upload_publish_package(
    pkg: &PublishPackage,
    explicit_url: Option<&str>,
) -> Result<String, String> {
    let token = load_credentials()?;

    let mut payload = String::new();
    payload.push('{');
    payload.push_str(&format!("\"name\":\"{}\",", json_escape(&pkg.name)));
    payload.push_str(&format!("\"version\":\"{}\",", json_escape(&pkg.version)));
    payload.push_str("\"files\":[");
    for (idx, (rel_path, content)) in pkg.files.iter().enumerate() {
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

pub fn publish_project(project_dir: &Path, explicit_url: Option<&str>) -> Result<String, String> {
    let pkg = prepare_publish_package(project_dir, None)?;
    upload_publish_package(&pkg, explicit_url)
}

fn collect_publishable_files(
    project_dir: &Path,
    included_zen_files: Option<&[std::path::PathBuf]>,
) -> Result<(Vec<(String, String)>, Vec<String>), String> {
    let canon_root = fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let mut disk_zen_paths = Vec::new();
    collect_zen_files(project_dir, &mut disk_zen_paths)?;

    let mut selected_paths = Vec::new();
    let mut skipped_zen = Vec::new();
    if let Some(included) = included_zen_files {
        let mut allowed_canon = std::collections::HashSet::new();
        for p in included {
            if let Ok(c) = fs::canonicalize(p) {
                if c.starts_with(&canon_root) {
                    allowed_canon.insert(c);
                }
            }
        }
        for p in disk_zen_paths {
            let c = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if allowed_canon.contains(&c) {
                selected_paths.push(p);
            } else {
                let rel = p
                    .strip_prefix(project_dir)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                skipped_zen.push(rel);
            }
        }
    } else {
        selected_paths = disk_zen_paths;
    }

    for extra in [
        "Make.mz",
        "Zen.mz",
        "Manifest.zm",
        "README.md",
        "LICENSE",
        "LICENCIA",
        "LICENSE.md",
        "LICENSE-MIT",
        "LICENSE-APACHE",
    ] {
        let p = project_dir.join(extra);
        if p.is_file() {
            selected_paths.push(p);
        }
    }
    selected_paths.sort();
    selected_paths.dedup();
    skipped_zen.sort();
    skipped_zen.dedup();

    let mut out = Vec::new();
    for p in selected_paths {
        let rel = p
            .strip_prefix(project_dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let content = fs::read_to_string(&p)
            .map_err(|e| format!("Error leyendo {} para publicar: {}", p.display(), e))?;
        out.push((rel, content));
    }
    Ok((out, skipped_zen))
}

pub(super) fn http_get(url: &str, token: Option<&str>) -> Result<String, String> {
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

pub(super) fn json_escape(s: &str) -> String {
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
