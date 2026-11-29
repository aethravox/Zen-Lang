// HZ — Herramientas internas de Zen:
// 1. CZL (Counter Zen Lines / Contador de Líneas de Zen)
// 2. MZ (Make Zen — manifiesto Make.mz / Zen.mz, Plataforma "..." y gestor de dependencias estilo Cargo con Zen.lock)
// 3. APK (Empaquetador nativo Android .apk + ZipAlign 4096B + Keystore + Firma v2)

pub mod apk;
pub mod manifest;
pub mod registry;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::core::{lex, parse, SourceMap};

#[derive(Debug, Clone)]
pub struct CzlFileReport {
    pub path: String,
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub spanish_tokens: usize,
    pub english_tokens: usize,
    pub language_switches: usize,
    pub functions: usize,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CzlSummary {
    pub files: Vec<CzlFileReport>,
    pub total_lines: usize,
    pub total_code: usize,
    pub total_comments: usize,
    pub total_blank: usize,
    pub total_functions: usize,
    pub total_spanish_tokens: usize,
    pub total_english_tokens: usize,
}

pub fn run_czl(paths: &[PathBuf]) -> Result<CzlSummary, String> {
    let mut zen_files = Vec::new();
    for p in paths {
        collect_zen_files(p, &mut zen_files)?;
    }
    zen_files.sort();
    zen_files.dedup();

    let mut sm = SourceMap::new();
    let mut reports = Vec::new();
    let mut summary = CzlSummary {
        files: Vec::new(),
        total_lines: 0,
        total_code: 0,
        total_comments: 0,
        total_blank: 0,
        total_functions: 0,
        total_spanish_tokens: 0,
        total_english_tokens: 0,
    };

    for path in zen_files {
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("CZL: No se pudo leer {}: {}", path.display(), e))?;
        let display_path = path.display().to_string();
        let fid = sm.add_file(display_path.clone(), content.clone());
        let total_lines = content.lines().count();

        let (tokens, stats) = lex(fid, &content).map_err(|d| sm.format_diagnostic(&d))?;
        let prog =
            parse(fid, display_path.clone(), tokens).map_err(|d| sm.format_diagnostic(&d))?;

        let report = CzlFileReport {
            path: display_path,
            total_lines,
            code_lines: stats.code_lines,
            comment_lines: stats.comment_lines,
            blank_lines: stats.blank_lines,
            spanish_tokens: stats.spanish_tokens,
            english_tokens: stats.english_tokens,
            language_switches: stats.language_switches,
            functions: prog.functions.len(),
            platforms: prog.platforms,
        };

        summary.total_lines += report.total_lines;
        summary.total_code += report.code_lines;
        summary.total_comments += report.comment_lines;
        summary.total_blank += report.blank_lines;
        summary.total_functions += report.functions;
        summary.total_spanish_tokens += report.spanish_tokens;
        summary.total_english_tokens += report.english_tokens;
        reports.push(report);
    }

    summary.files = reports;
    Ok(summary)
}

fn collect_zen_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("zen") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    if path.is_dir() {
        let entries = fs::read_dir(path)
            .map_err(|e| format!("No se pudo leer directorio {}: {}", path.display(), e))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "zentarget"
                || name == "target"
                || name == "node_modules"
                || name.starts_with('.')
            {
                continue;
            }
            collect_zen_files(&p, out)?;
        }
    }
    Ok(())
}

// ============================================================================
// Make Zen (MZ) + Gestor de Paquetes / Dependencias estilo Cargo
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencySource {
    Path(String),
    Git {
        url: String,
        git_ref: Option<String>,
    },
    Registry {
        version: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencySpec {
    pub name: String,
    pub source: DependencySource,
}

#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    pub name: String,
    pub root_dir: PathBuf,
    pub source_kind: String,
    pub source_spec: String,
    pub lock_hash: String,
    pub cached: bool,
}

#[derive(Debug, Clone)]
pub struct MakeZenConfig {
    pub name: String,
    pub version: String,
    pub entry: PathBuf,
    pub platforms: Vec<String>,
    pub jobs: Option<usize>,
    pub run_vm: bool,
    pub run_czl: bool,
    pub emit_shaders: bool,
    pub keystore: Option<String>,
    pub keystore_pass: Option<String>,
    pub dependencies: Vec<DependencySpec>,
    pub workspace_members: Vec<String>,
}

pub fn find_manifest(dir: &Path) -> Option<PathBuf> {
    for name in ["Make.mz", "Zen.mz", "make.mz", "zen.mz"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn parse_make_zen(mz_path: &Path) -> Result<MakeZenConfig, String> {
    let raw = fs::read_to_string(mz_path)
        .map_err(|e| format!("MZ: No se pudo leer {}: {}", mz_path.display(), e))?;
    let base_dir = mz_path.parent().unwrap_or_else(|| Path::new("."));

    let default_name = base_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .unwrap_or("proyecto_zen")
        .to_string();

    let mut cfg = MakeZenConfig {
        name: default_name,
        version: "0.1.0".to_string(),
        entry: base_dir.join("Main.zen"),
        platforms: Vec::new(),
        jobs: None,
        run_vm: false,
        run_czl: true,
        emit_shaders: false,
        keystore: None,
        keystore_pass: None,
        dependencies: Vec::new(),
        workspace_members: Vec::new(),
    };

    let mut in_deps_section = false;
    let mut in_workspace_section = false;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim().to_lowercase();
            in_deps_section = matches!(section.as_str(), "dependencias" | "dependencies" | "deps");
            in_workspace_section = matches!(
                section.as_str(),
                "workspace" | "espacio" | "espacio_trabajo" | "miembros" | "members"
            );
            continue;
        }

        let lower = line.to_lowercase();
        if lower.starts_with("dep ")
            || lower.starts_with("dependencia ")
            || lower.starts_with("dependency ")
        {
            let rest = line
                .splitn(2, char::is_whitespace)
                .nth(1)
                .unwrap_or("")
                .trim();
            if let Some(dep) = parse_dependency_entry(rest)? {
                upsert_dep(&mut cfg.dependencies, dep);
            }
            continue;
        }

        if in_deps_section {
            if let Some(dep) = parse_dependency_entry(line)? {
                upsert_dep(&mut cfg.dependencies, dep);
            }
            continue;
        }

        if in_workspace_section {
            let (k_raw, v_raw) = split_key_value(line);
            let k_low = k_raw.to_lowercase();
            let list_src = if matches!(
                k_low.as_str(),
                "miembros" | "miembro" | "members" | "member" | "paquetes" | "packages" | "rutas"
            ) {
                v_raw
            } else {
                line
            };
            push_workspace_members(&mut cfg.workspace_members, list_src);
            continue;
        }

        let (key, val) = split_key_value(line);
        let key_lower = key.to_lowercase();
        let val_clean = strip_quotes(val);

        match key_lower.as_str() {
            "nombre" | "name" | "paquete" | "package" => {
                if !val_clean.is_empty() {
                    cfg.name = val_clean.to_string();
                }
            }
            "version" | "versión" => {
                if !val_clean.is_empty() {
                    cfg.version = val_clean.to_string();
                }
            }
            "entrada" | "entry" => {
                cfg.entry = base_dir.join(val_clean);
            }
            "plataforma" | "plataformas" | "platform" | "platforms" => {
                cfg.platforms = val_clean
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "nucleos" | "núcleos" | "jobs" | "j" => {
                if let Ok(n) = val_clean.parse::<usize>() {
                    cfg.jobs = Some(n.max(1));
                }
            }
            "ejecutar" | "run" | "vm" => {
                cfg.run_vm = val_clean.is_empty()
                    || val_clean == "si"
                    || val_clean == "sí"
                    || val_clean == "true"
                    || val_clean == "vm";
            }
            "czl" | "contar" => {
                cfg.run_czl = val_clean != "no" && val_clean != "false";
            }
            "shaders" | "sz" => {
                cfg.emit_shaders = val_clean == "si" || val_clean == "sí" || val_clean == "true";
            }
            "keystore" | "jks" | "llave" => {
                if !val_clean.is_empty() {
                    cfg.keystore = Some(base_dir.join(val_clean).display().to_string());
                }
            }
            "keystore_pass" | "clave_keystore" | "password" => {
                if !val_clean.is_empty() {
                    cfg.keystore_pass = Some(val_clean.to_string());
                }
            }
            "workspace" | "miembros" | "members" => {
                push_workspace_members(&mut cfg.workspace_members, val);
            }
            _ => {}
        }
    }

    Ok(cfg)
}

fn split_key_value(line: &str) -> (&str, &str) {
    if let Some((k, v)) = line.split_once('=') {
        return (k.trim(), v.trim());
    }
    let mut parts = line.splitn(2, char::is_whitespace);
    let k = parts.next().unwrap_or("").trim();
    let v = parts.next().unwrap_or("").trim();
    (k, v)
}

fn strip_quotes(s: &str) -> &str {
    s.trim().trim_matches('"').trim_matches('\'')
}

fn upsert_dep(list: &mut Vec<DependencySpec>, dep: DependencySpec) {
    if let Some(existing) = list.iter_mut().find(|d| d.name == dep.name) {
        *existing = dep;
    } else {
        list.push(dep);
    }
}

fn parse_dependency_entry(raw: &str) -> Result<Option<DependencySpec>, String> {
    let tokens = tokenize_manifest_line(raw);
    if tokens.is_empty() {
        return Ok(None);
    }
    let name = tokens[0].trim().to_string();
    if name.is_empty() {
        return Ok(None);
    }
    let mut idx = 1usize;
    if tokens.get(idx).map(|s| s.as_str()) == Some("=") {
        idx += 1;
    }
    if idx >= tokens.len() {
        return Err(format!(
            "MZ: Falta la ruta o URL git para la dependencia '{}'",
            name
        ));
    }

    let first_kw = tokens[idx].to_lowercase();
    let source = if first_kw == "ruta" || first_kw == "path" {
        let p = tokens
            .get(idx + 1)
            .ok_or_else(|| format!("MZ: Falta ruta entre comillas para '{}'", name))?;
        DependencySource::Path(p.clone())
    } else if first_kw == "version"
        || first_kw == "versión"
        || first_kw == "registro"
        || first_kw == "registry"
    {
        let ver = tokens
            .get(idx + 1)
            .ok_or_else(|| format!("MZ: Falta versión entre comillas para '{}'", name))?;
        DependencySource::Registry {
            version: ver.trim().trim_start_matches('v').to_string(),
        }
    } else if first_kw == "git" {
        let url = tokens
            .get(idx + 1)
            .ok_or_else(|| format!("MZ: Falta URL git para '{}'", name))?;
        let mut git_ref = None;
        let mut j = idx + 2;
        while j + 1 < tokens.len() {
            let k = tokens[j].to_lowercase();
            if matches!(k.as_str(), "rama" | "branch" | "tag" | "etiqueta" | "rev") {
                git_ref = Some(tokens[j + 1].clone());
                j += 2;
            } else {
                j += 1;
            }
        }
        DependencySource::Git {
            url: url.clone(),
            git_ref,
        }
    } else {
        // Shorthand: `dep extra "../extra"`, `extra = "https://..."`, or `dep extra "1.1.0"`
        let val = tokens[idx].clone();
        if is_git_url(&val) {
            DependencySource::Git {
                url: val,
                git_ref: None,
            }
        } else if is_version_spec(&val) {
            DependencySource::Registry {
                version: val.trim().trim_start_matches('v').to_string(),
            }
        } else {
            DependencySource::Path(val)
        }
    };

    Ok(Some(DependencySpec { name, source }))
}

fn tokenize_manifest_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
            continue;
        }
        if c == '#' {
            break;
        }
        if c == '=' {
            out.push("=".to_string());
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            let q = c;
            i += 1;
            let mut buf = String::new();
            while i < chars.len() && chars[i] != q {
                buf.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            out.push(buf);
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' && chars[i] != ',' {
            i += 1;
        }
        out.push(chars[start..i].iter().collect());
    }
    out
}

pub fn is_git_url(spec: &str) -> bool {
    let s = spec.trim().to_lowercase();
    s.starts_with("https://")
        || s.starts_with("http://")
        || s.starts_with("ssh://")
        || s.starts_with("git://")
        || s.starts_with("file://")
        || s.ends_with(".git")
}

pub fn is_version_spec(spec: &str) -> bool {
    let s = spec.trim();
    if s.is_empty() || s.contains('/') || s.contains('\\') || s.starts_with('.') {
        return false;
    }
    let clean = s
        .strip_prefix('v')
        .or_else(|| s.strip_prefix('V'))
        .unwrap_or(s);
    let mut parts = clean.split('.');
    let Some(major) = parts.next() else {
        return false;
    };
    let Some(minor) = parts.next() else {
        return false;
    };
    !major.is_empty()
        && major.chars().all(|c| c.is_ascii_digit())
        && !minor.is_empty()
        && minor
            .chars()
            .take_while(|c| *c != '-' && *c != '+')
            .all(|c| c.is_ascii_digit())
}

pub fn resolve_project_dependencies(
    project_dir: &Path,
    zentarget_root: &Path,
    force_refresh: bool,
) -> Result<Vec<ResolvedPackage>, String> {
    let Some(manifest_path) = find_manifest(project_dir) else {
        return Ok(Vec::new());
    };
    let cfg = parse_make_zen(&manifest_path)?;
    if cfg.dependencies.is_empty() {
        return Ok(Vec::new());
    }

    let deps_dir = zentarget_root.join("deps");
    fs::create_dir_all(&deps_dir)
        .map_err(|e| format!("HZ: Error creando {}: {}", deps_dir.display(), e))?;

    let sandbox_root = std::env::var("ZEN_WORKSPACE_SANDBOX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| fs::canonicalize(s).ok());

    let mut resolved_map: HashMap<String, ResolvedPackage> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();

    resolve_recursive_deps(
        project_dir,
        &cfg.dependencies,
        &deps_dir,
        sandbox_root.as_deref(),
        force_refresh,
        &mut visited,
        &mut resolved_map,
    )?;

    let mut packages: Vec<ResolvedPackage> = resolved_map.into_values().collect();
    packages.sort_by(|a, b| a.name.cmp(&b.name));

    write_zen_lock(project_dir, &cfg.name, &cfg.version, &packages)?;
    Ok(packages)
}

fn resolve_recursive_deps(
    base_dir: &Path,
    deps: &[DependencySpec],
    deps_dir: &Path,
    sandbox_root: Option<&Path>,
    force_refresh: bool,
    visited: &mut HashSet<String>,
    resolved_map: &mut HashMap<String, ResolvedPackage>,
) -> Result<(), String> {
    for dep in deps {
        if !visited.insert(dep.name.clone()) {
            continue;
        }
        let safe_name = sanitize_pkg_name(&dep.name)?;

        let pkg = match &dep.source {
            DependencySource::Path(rel_path) => {
                let candidate = if Path::new(rel_path).is_absolute() {
                    PathBuf::from(rel_path)
                } else {
                    base_dir.join(rel_path)
                };
                let canon = fs::canonicalize(&candidate).map_err(|_| {
                    format!(
                        "HZ: No se encontró la dependencia local '{}' en '{}'",
                        dep.name,
                        candidate.display()
                    )
                })?;
                if !canon.is_dir() {
                    return Err(format!(
                        "HZ: La ruta de dependencia '{}' ({}) no es una carpeta",
                        dep.name,
                        canon.display()
                    ));
                }
                if let Some(sb) = sandbox_root {
                    if !canon.starts_with(sb) {
                        return Err(format!(
                            "HZ: Ruta fuera del espacio de trabajo permitido para '{}'",
                            dep.name
                        ));
                    }
                }
                let hash = hash_zen_dir(&canon);
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: canon,
                    source_kind: "ruta".to_string(),
                    source_spec: rel_path.clone(),
                    lock_hash: hash,
                    cached: true,
                }
            }
            DependencySource::Git { url, git_ref } => {
                validate_git_url(url, sandbox_root.is_some())?;
                let dest = deps_dir.join(&safe_name);
                let mut cached = false;

                if dest.exists() && !force_refresh && dest.join(".git").exists() {
                    cached = true;
                } else {
                    if dest.exists() {
                        fs::remove_dir_all(&dest).map_err(|e| {
                            format!("HZ: Error limpiando {}: {}", dest.display(), e)
                        })?;
                    }
                    let mut cmd = Command::new("git");
                    cmd.arg("-c")
                        .arg("protocol.ext.allow=never")
                        .arg("clone")
                        .arg("--depth")
                        .arg("1");
                    if let Some(r) = git_ref {
                        if r.starts_with('-') {
                            return Err(format!("HZ: Referencia git inválida '{}'", r));
                        }
                        cmd.arg("--branch").arg(r);
                    }
                    cmd.arg("--").arg(url).arg(&dest);
                    let out = cmd
                        .output()
                        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
                    if !out.status.success() {
                        return Err(format!(
                            "HZ: Error descargando '{}' desde {}:\n{}",
                            dep.name,
                            url,
                            String::from_utf8_lossy(&out.stderr)
                        ));
                    }
                }

                let rev = read_git_head(&dest).unwrap_or_else(|| hash_zen_dir(&dest));
                let spec_desc = match git_ref {
                    Some(r) => format!("{}#{}", url, r),
                    None => url.clone(),
                };
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: dest,
                    source_kind: "git".to_string(),
                    source_spec: spec_desc,
                    lock_hash: rev,
                    cached,
                }
            }
            DependencySource::Registry { version } => {
                let dest = deps_dir.join(&safe_name);
                let marker_path = dest.join(".zen_registry_version");
                let cached_matches = dest.exists()
                    && !force_refresh
                    && dest.join(".git").exists()
                    && fs::read_to_string(&marker_path)
                        .map(|s| s.trim() == version.as_str())
                        .unwrap_or(false);

                let mut cached = false;
                let source_spec: String;

                if cached_matches {
                    cached = true;
                    source_spec = format!("{}@{}", dep.name, version);
                } else {
                    let info = registry::resolve_registry_package(&dep.name, version, None)?;
                    validate_git_url(&info.git_url, sandbox_root.is_some())?;

                    if dest.exists() {
                        fs::remove_dir_all(&dest).map_err(|e| {
                            format!("HZ: Error limpiando {}: {}", dest.display(), e)
                        })?;
                    }
                    let mut cmd = Command::new("git");
                    cmd.arg("-c")
                        .arg("protocol.ext.allow=never")
                        .arg("clone")
                        .arg("--depth")
                        .arg("1");
                    if !info.git_ref.is_empty() && !info.git_ref.starts_with('-') {
                        cmd.arg("--branch").arg(&info.git_ref);
                    }
                    cmd.arg("--").arg(&info.git_url).arg(&dest);
                    let out = cmd
                        .output()
                        .map_err(|e| format!("HZ: No se pudo ejecutar git: {}", e))?;
                    if !out.status.success() {
                        return Err(format!(
                            "HZ: Error clonando '{}' v{} desde {} (rama {}):\n{}",
                            dep.name,
                            version,
                            info.git_url,
                            info.git_ref,
                            String::from_utf8_lossy(&out.stderr)
                        ));
                    }
                    let _ = fs::write(&marker_path, format!("{}\n", version));
                    source_spec = format!(
                        "{}@{} ({}#{})",
                        dep.name, version, info.git_url, info.git_ref
                    );
                }

                let rev = read_git_head(&dest).unwrap_or_else(|| hash_zen_dir(&dest));
                ResolvedPackage {
                    name: dep.name.clone(),
                    root_dir: dest,
                    source_kind: "registro".to_string(),
                    source_spec,
                    lock_hash: rev,
                    cached,
                }
            }
        };

        let child_root = pkg.root_dir.clone();
        resolved_map.insert(dep.name.clone(), pkg);

        if let Some(child_manifest) = find_manifest(&child_root) {
            let child_cfg = parse_make_zen(&child_manifest)?;
            if !child_cfg.dependencies.is_empty() {
                resolve_recursive_deps(
                    &child_root,
                    &child_cfg.dependencies,
                    deps_dir,
                    sandbox_root,
                    force_refresh,
                    visited,
                    resolved_map,
                )?;
            }
        }
    }
    Ok(())
}

fn sanitize_pkg_name(name: &str) -> Result<String, String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "HZ: Nombre de paquete inválido '{}' (usa letras, números, '_' o '-')",
            name
        ));
    }
    Ok(name.to_string())
}

fn validate_git_url(url: &str, sandboxed: bool) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains(char::is_whitespace)
        || trimmed.to_lowercase().contains("ext::")
    {
        return Err(format!("HZ: URL git no permitida: '{}'", url));
    }
    let lower = trimmed.to_lowercase();
    if sandboxed {
        if !lower.starts_with("https://") && !lower.starts_with("http://") {
            return Err(format!(
                "HZ: En modo web solo se permiten repositorios git https:// o http:// ('{}')",
                url
            ));
        }
    } else if !is_git_url(trimmed) {
        return Err(format!("HZ: URL git inválida: '{}'", url));
    }
    Ok(())
}

fn read_git_head(repo_dir: &Path) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .arg("rev-parse")
        .arg("--short=12")
        .arg("HEAD")
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

fn hash_zen_dir(dir: &Path) -> String {
    let mut files = Vec::new();
    let _ = collect_zen_files(dir, &mut files);
    files.sort();
    let mut hash: u64 = 0xcbf29ce484222325;
    for f in files {
        if let Ok(rel) = f.strip_prefix(dir) {
            for b in rel.to_string_lossy().as_bytes() {
                hash ^= *b as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        if let Ok(bytes) = fs::read(&f) {
            for b in bytes {
                hash ^= b as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    format!("{:016x}", hash)
}

fn write_zen_lock(
    project_dir: &Path,
    pkg_name: &str,
    pkg_version: &str,
    packages: &[ResolvedPackage],
) -> Result<(), String> {
    let mut buf = String::new();
    buf.push_str("# Zen.lock — Archivo generado automáticamente por HZ (no editar a mano)\n");
    buf.push_str(&format!("paquete = \"{}\"\n", pkg_name));
    buf.push_str(&format!("version = \"{}\"\n\n", pkg_version));
    for p in packages {
        buf.push_str("[[dependencia]]\n");
        buf.push_str(&format!("nombre = \"{}\"\n", p.name));
        buf.push_str(&format!("origen = \"{}\"\n", p.source_kind));
        buf.push_str(&format!("fuente = \"{}\"\n", p.source_spec));
        buf.push_str(&format!("hash = \"{}\"\n\n", p.lock_hash));
    }
    let lock_path = project_dir.join("Zen.lock");
    if let Ok(existing) = fs::read_to_string(&lock_path) {
        if existing == buf {
            return Ok(());
        }
    }
    fs::write(&lock_path, buf)
        .map_err(|e| format!("HZ: Error escribiendo {}: {}", lock_path.display(), e))
}

pub fn add_dependency_to_manifest(
    project_dir: &Path,
    dep_name: &str,
    target_spec: &str,
    git_ref: Option<&str>,
) -> Result<PathBuf, String> {
    let safe_name = sanitize_pkg_name(dep_name)?;
    let manifest_path = find_manifest(project_dir).unwrap_or_else(|| project_dir.join("Make.mz"));

    let mut content = if manifest_path.exists() {
        fs::read_to_string(&manifest_path)
            .map_err(|e| format!("HZ: Error leyendo {}: {}", manifest_path.display(), e))?
    } else {
        let pkg = project_dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("proyecto_zen");
        format!(
            "# Make Zen (MZ) — Proyecto Zen\nnombre \"{}\"\nversion \"0.1.0\"\nentrada \"Main.zen\"\nplataforma \"Linux\"\nejecutar si\nczl si\n",
            pkg
        )
    };

    let new_line = if is_git_url(target_spec) {
        match git_ref {
            Some(r) => format!("dep {} git \"{}\" rama \"{}\"", safe_name, target_spec, r),
            None => format!("dep {} git \"{}\"", safe_name, target_spec),
        }
    } else if is_version_spec(target_spec) {
        let ver = target_spec.trim().trim_start_matches('v');
        format!("dep {} \"{}\"", safe_name, ver)
    } else {
        format!("dep {} ruta \"{}\"", safe_name, target_spec)
    };

    let mut replaced = false;
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    for line in &mut lines {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.starts_with("dep ")
            || lower.starts_with("dependencia ")
            || lower.starts_with("dependency ")
        {
            let rest = trimmed
                .splitn(2, char::is_whitespace)
                .nth(1)
                .unwrap_or("")
                .trim();
            let existing_name = rest.split([' ', '\t', '=']).next().unwrap_or("");
            if existing_name == safe_name {
                *line = new_line.clone();
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        lines.push(new_line);
    }

    content = lines.join("\n");
    if !content.ends_with('\n') {
        content.push('\n');
    }
    fs::write(&manifest_path, content)
        .map_err(|e| format!("HZ: Error guardando {}: {}", manifest_path.display(), e))?;
    Ok(manifest_path)
}

pub fn scaffold_new_project(dir: &Path, pkg_name: &str) -> Result<(), String> {
    let safe_name = sanitize_pkg_name(pkg_name)?;
    fs::create_dir_all(dir)
        .map_err(|e| format!("HZ: Error creando carpeta {}: {}", dir.display(), e))?;

    let main_path = dir.join("Main.zen");
    if !main_path.exists() {
        let main_zen = format!(
            "Lenguaje \"español\"\nPlataforma \"Linux\"\n\nfuncion principal():\n    mostrar \"¡Hola desde {} en Zen Lang!\"\n    retornar 0\n",
            safe_name
        );
        fs::write(&main_path, main_zen)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", main_path.display(), e))?;
    }

    let make_path = dir.join("Make.mz");
    if !make_path.exists() {
        let make_mz = format!(
            "# Make Zen (MZ) — Proyecto {}\nnombre \"{}\"\nversion \"0.1.0\"\nentrada \"Main.zen\"\nplataforma \"Linux\"\nejecutar si\nczl si\n\n# Dependencias estilo Cargo (descomenta o usa `zen agregar`):\n# dep mi_lib ruta \"../mi_lib\"\n# dep red_extra git \"https://github.com/usuario/repo.git\"\n",
            safe_name, safe_name
        );
        fs::write(&make_path, make_mz)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", make_path.display(), e))?;
    }

    let zm_path = dir.join("Manifest.zm");
    if !zm_path.exists() {
        let pkg_id = manifest::sanitize_android_pkg(&safe_name);
        let zm = manifest::render_default_manifest_zm(&safe_name, &pkg_id);
        fs::write(&zm_path, zm)
            .map_err(|e| format!("HZ: Error escribiendo {}: {}", zm_path.display(), e))?;
    }

    Ok(())
}

fn push_workspace_members(out: &mut Vec<String>, raw: &str) {
    let clean = raw.trim().trim_start_matches('[').trim_end_matches(']');
    for part in clean.split(',') {
        let item = strip_quotes(part).trim();
        if !item.is_empty() && !out.iter().any(|e| e == item) {
            out.push(item.to_string());
        }
    }
}

pub fn expand_workspace_members(ws_root: &Path, specs: &[String]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    for spec in specs {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(prefix) = trimmed
            .strip_suffix("/*")
            .or_else(|| trimmed.strip_suffix("\\*"))
        {
            let parent = ws_root.join(prefix);
            if let Ok(entries) = fs::read_dir(&parent) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                children.sort();
                for child in children {
                    if let Ok(canon) = fs::canonicalize(&child) {
                        if seen.insert(canon.clone()) {
                            dirs.push(canon);
                        }
                    }
                }
            }
        } else {
            let p = ws_root.join(trimmed);
            if p.is_dir() {
                if let Ok(canon) = fs::canonicalize(&p) {
                    if seen.insert(canon.clone()) {
                        dirs.push(canon);
                    }
                }
            }
        }
    }
    dirs
}

/// Busca hacia arriba un `Make.mz` con `[workspace]` (si existe) o el `Make.mz` más cercano,
/// devolviendo `(raíz, carpetas_miembro)`.
pub fn discover_workspace_roots(start_dir: &Path) -> (PathBuf, Vec<PathBuf>) {
    let base = fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
    let mut nearest_manifest_dir: Option<PathBuf> = None;
    let mut cursor = Some(base.as_path());

    while let Some(dir) = cursor {
        if let Some(mpath) = find_manifest(dir) {
            if nearest_manifest_dir.is_none() {
                nearest_manifest_dir = Some(dir.to_path_buf());
            }
            if let Ok(cfg) = parse_make_zen(&mpath) {
                if !cfg.workspace_members.is_empty() {
                    let members = expand_workspace_members(dir, &cfg.workspace_members);
                    return (dir.to_path_buf(), members);
                }
            }
        }
        cursor = dir.parent();
    }

    let root = nearest_manifest_dir.unwrap_or(base);
    (root, Vec::new())
}
