// HZ · MZ Parser — Parser de Make.mz / Zen.mz y especificaciones de dependencias

use std::fs;
use std::path::{Path, PathBuf};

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
        run_czl: false,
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

fn push_workspace_members(out: &mut Vec<String>, raw: &str) {
    let clean = raw.trim().trim_start_matches('[').trim_end_matches(']');
    for part in clean.split(',') {
        let item = strip_quotes(part).trim();
        if !item.is_empty() && !out.iter().any(|e| e == item) {
            out.push(item.to_string());
        }
    }
}
