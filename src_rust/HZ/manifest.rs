// HZ · Manifest — Manifiesto universal de aplicación (Manifest.zm)
// - Lee Manifest.zm / ZenManifest.zm / App.zm para configurar nombre, paquete, versión, orientación y permisos
// - Si no existe ningún manifest al compilar o empaquetar, crea Manifest.zm por defecto automáticamente
// - Emite manifiestos nativos por plataforma: Windows (.exe.manifest), macOS (Info.plist), Linux (.desktop), WASM (manifest.webmanifest) y Android (AXML)

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ZenAppManifest {
    pub name: String,
    pub package_id: String,
    pub version: String,
    pub version_code: u32,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub orientation: String,
    pub permissions: Vec<String>,
    pub source_path: Option<PathBuf>,
    pub auto_created: bool,
}

impl ZenAppManifest {
    pub fn default_for(name: &str) -> Self {
        let clean_name = if name.trim().is_empty() {
            "zen_app".to_string()
        } else {
            name.trim().to_string()
        };
        let pkg = sanitize_android_pkg(&clean_name);
        Self {
            name: clean_name,
            package_id: pkg,
            version: "1.0".to_string(),
            version_code: 1,
            min_sdk: 21,
            target_sdk: 34,
            orientation: "auto".to_string(),
            permissions: Vec::new(),
            source_path: None,
            auto_created: false,
        }
    }

    pub fn android_screen_orientation(&self) -> Option<u32> {
        match self.orientation.to_lowercase().as_str() {
            "portrait" | "vertical" => Some(1),
            "landscape" | "horizontal" => Some(0),
            "sensor" => Some(4),
            "sensor_landscape" | "horizontal_sensor" => Some(6),
            "sensor_portrait" | "vertical_sensor" => Some(7),
            _ => None,
        }
    }
}

pub fn find_app_manifest(dir: &Path) -> Option<PathBuf> {
    for name in [
        "Manifest.zm",
        "ZenManifest.zm",
        "App.zm",
        "manifest.zm",
        "app.zm",
    ] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn load_or_create_app_manifest(
    project_dir: &Path,
    fallback_name: &str,
    create_if_missing: bool,
) -> Result<ZenAppManifest, String> {
    if let Some(existing) = find_app_manifest(project_dir) {
        return parse_app_manifest(&existing, fallback_name);
    }

    let mut manifest = ZenAppManifest::default_for(fallback_name);
    if create_if_missing && project_dir.is_dir() {
        let dest = project_dir.join("Manifest.zm");
        let content = render_default_manifest_zm(&manifest.name, &manifest.package_id);
        if fs::write(&dest, content).is_ok() {
            manifest.source_path = Some(dest);
            manifest.auto_created = true;
        }
    }
    Ok(manifest)
}

pub fn render_default_manifest_zm(app_name: &str, pkg_id: &str) -> String {
    format!(
        "# Zen Manifest (ZM) — Metadatos multiplataforma y permisos de la aplicación\n\
         # Si este archivo no existe al compilar, Zen genera uno por defecto automáticamente.\n\
         nombre \"{}\"\n\
         paquete \"{}\"\n\
         version \"1.0\"\n\
         codigo_version 1\n\
         orientacion \"auto\"\n\
         sdk_min 21\n\
         sdk_destino 34\n\
         \n\
         [permisos]\n\
         # Descomenta los permisos que necesite tu app (alias bilingües o nombres Android completos):\n\
         # internet\n\
         # camara\n\
         # microfono\n\
         # almacenamiento\n\
         # ubicacion\n\
         # vibracion\n\
         # bluetooth\n\
         # notificaciones\n",
        app_name, pkg_id
    )
}

pub fn parse_app_manifest(path: &Path, fallback_name: &str) -> Result<ZenAppManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("ZM: No se pudo leer {}: {}", path.display(), e))?;
    let mut cfg = ZenAppManifest::default_for(fallback_name);
    cfg.source_path = Some(path.to_path_buf());
    cfg.auto_created = false;

    let mut custom_pkg = false;
    let mut in_perms_section = false;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim().to_lowercase();
            in_perms_section = matches!(sec.as_str(), "permisos" | "permissions" | "android");
            continue;
        }

        if in_perms_section && !line.contains('=') && !line.contains(' ') {
            for p in normalize_permission(strip_quotes(line)) {
                push_unique_perm(&mut cfg.permissions, p);
            }
            continue;
        }

        let (key, val) = split_kv(line);
        let key_lower = key.to_lowercase();
        let val_clean = strip_quotes(val);

        match key_lower.as_str() {
            "nombre" | "name" | "titulo" | "title" | "app" => {
                if !val_clean.is_empty() {
                    cfg.name = val_clean.to_string();
                    if !custom_pkg {
                        cfg.package_id = sanitize_android_pkg(val_clean);
                    }
                }
            }
            "paquete" | "package" | "id" | "bundle_id" => {
                if !val_clean.is_empty() {
                    cfg.package_id = sanitize_explicit_pkg(val_clean);
                    custom_pkg = true;
                }
            }
            "version" | "versión" | "version_name" => {
                if !val_clean.is_empty() {
                    cfg.version = val_clean.to_string();
                }
            }
            "codigo_version" | "código_versión" | "version_code" => {
                if let Ok(n) = val_clean.parse::<u32>() {
                    cfg.version_code = n.max(1);
                }
            }
            "sdk_min" | "min_sdk" | "min_sdk_version" => {
                if let Ok(n) = val_clean.parse::<u32>() {
                    cfg.min_sdk = n.clamp(16, 36);
                }
            }
            "sdk_destino" | "target_sdk" | "target_sdk_version" => {
                if let Ok(n) = val_clean.parse::<u32>() {
                    cfg.target_sdk = n.clamp(21, 36);
                }
            }
            "orientacion" | "orientación" | "orientation" => {
                if !val_clean.is_empty() {
                    cfg.orientation = val_clean.to_lowercase();
                }
            }
            "permiso" | "permisos" | "permission" | "permissions" => {
                for item in val_clean.split(',') {
                    for p in normalize_permission(strip_quotes(item)) {
                        push_unique_perm(&mut cfg.permissions, p);
                    }
                }
            }
            _ => {
                if in_perms_section {
                    for item in line.split(',') {
                        for p in normalize_permission(strip_quotes(item)) {
                            push_unique_perm(&mut cfg.permissions, p);
                        }
                    }
                }
            }
        }
    }

    if cfg.target_sdk < cfg.min_sdk {
        cfg.target_sdk = cfg.min_sdk;
    }

    Ok(cfg)
}

pub fn sanitize_android_pkg(name: &str) -> String {
    let clean: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = clean.trim_matches('_');
    let suffix = if trimmed.is_empty() || trimmed.chars().next().unwrap().is_ascii_digit() {
        format!("app_{}", trimmed)
    } else {
        trimmed.to_string()
    };
    format!("com.zen.{}", suffix)
}

fn sanitize_explicit_pkg(raw: &str) -> String {
    let segs: Vec<String> = raw
        .split('.')
        .filter_map(|seg| {
            let clean: String = seg
                .trim()
                .to_lowercase()
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let t = clean.trim_matches('_');
            if t.is_empty() {
                None
            } else if t.chars().next().unwrap().is_ascii_digit() {
                Some(format!("p_{}", t))
            } else {
                Some(t.to_string())
            }
        })
        .collect();
    if segs.len() >= 2 {
        segs.join(".")
    } else if segs.len() == 1 {
        format!("com.zen.{}", segs[0])
    } else {
        "com.zen.app".to_string()
    }
}

fn normalize_permission(token: &str) -> Vec<String> {
    let t = token.trim();
    if t.is_empty() {
        return Vec::new();
    }
    if t.contains('.') {
        return vec![t.to_string()];
    }
    match t.to_lowercase().as_str() {
        "internet" | "red" | "network" => vec!["android.permission.INTERNET".to_string()],
        "red_estado" | "estado_red" | "network_state" => {
            vec!["android.permission.ACCESS_NETWORK_STATE".to_string()]
        }
        "wifi" | "wifi_state" => vec!["android.permission.ACCESS_WIFI_STATE".to_string()],
        "camara" | "cámara" | "camera" => vec!["android.permission.CAMERA".to_string()],
        "microfono" | "micrófono" | "microphone" | "audio" => {
            vec!["android.permission.RECORD_AUDIO".to_string()]
        }
        "almacenamiento" | "storage" | "archivos" | "files" => vec![
            "android.permission.READ_EXTERNAL_STORAGE".to_string(),
            "android.permission.WRITE_EXTERNAL_STORAGE".to_string(),
        ],
        "ubicacion" | "ubicación" | "location" | "gps" => {
            vec!["android.permission.ACCESS_FINE_LOCATION".to_string()]
        }
        "vibracion" | "vibración" | "vibrate" => vec!["android.permission.VIBRATE".to_string()],
        "bluetooth" => vec!["android.permission.BLUETOOTH".to_string()],
        "notificaciones" | "notifications" => {
            vec!["android.permission.POST_NOTIFICATIONS".to_string()]
        }
        "despertar" | "wakelock" | "wake_lock" => {
            vec!["android.permission.WAKE_LOCK".to_string()]
        }
        other => vec![format!(
            "android.permission.{}",
            other.to_uppercase().replace('-', "_")
        )],
    }
}

fn push_unique_perm(out: &mut Vec<String>, perm: String) {
    if !out.iter().any(|p| p == &perm) {
        out.push(perm);
    }
}

fn split_kv(line: &str) -> (&str, &str) {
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

pub fn emit_platform_manifest(
    target_name: &str,
    target_dir: &Path,
    manifest: &ZenAppManifest,
) -> Option<PathBuf> {
    let _ = fs::create_dir_all(target_dir);
    let safe_bin: String = manifest
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let safe_bin = if safe_bin.is_empty() { "zen_app" } else { safe_bin.as_str() };
    match target_name {
        "windows-x86_64" => {
            let p = target_dir.join(format!("{}.exe.manifest", safe_bin));
            let win_ver = normalize_win32_version(&manifest.version);
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
                 <assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">\n\
                   <assemblyIdentity version=\"{}\" processorArchitecture=\"amd64\" name=\"{}\" type=\"win32\"/>\n\
                   <description>{}</description>\n\
                   <trustInfo xmlns=\"urn:schemas-microsoft-com:asm.v3\">\n\
                     <security>\n\
                       <requestedPrivileges>\n\
                         <requestedExecutionLevel level=\"asInvoker\" uiAccess=\"false\"/>\n\
                       </requestedPrivileges>\n\
                     </security>\n\
                   </trustInfo>\n\
                   <application xmlns=\"urn:schemas-microsoft-com:asm.v3\">\n\
                     <windowsSettings>\n\
                       <dpiAwareness xmlns=\"http://schemas.microsoft.com/SMI/2016/WindowsSettings\">PerMonitorV2</dpiAwareness>\n\
                       <activeCodePage xmlns=\"http://schemas.microsoft.com/SMI/2019/WindowsSettings\">UTF-8</activeCodePage>\n\
                     </windowsSettings>\n\
                   </application>\n\
                 </assembly>\n",
                win_ver, manifest.package_id, escape_xml(&manifest.name)
            );
            fs::write(&p, xml).ok().map(|_| p)
        }
        "macos-arm64" | "macos-x86_64" => {
            let p = target_dir.join("Info.plist");
            let mut extra_keys = String::new();
            if manifest.permissions.iter().any(|x| x.ends_with(".CAMERA")) {
                extra_keys.push_str("  <key>NSCameraUsageDescription</key>\n  <string>Acceso a cámara solicitado en Manifest.zm</string>\n");
            }
            if manifest
                .permissions
                .iter()
                .any(|x| x.ends_with(".RECORD_AUDIO"))
            {
                extra_keys.push_str("  <key>NSMicrophoneUsageDescription</key>\n  <string>Acceso a micrófono solicitado en Manifest.zm</string>\n");
            }
            if manifest.permissions.iter().any(|x| x.contains("LOCATION")) {
                extra_keys.push_str("  <key>NSLocationWhenInUseUsageDescription</key>\n  <string>Acceso a ubicación solicitado en Manifest.zm</string>\n");
            }
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n\
                 <dict>\n\
                   <key>CFBundleName</key>\n\
                   <string>{}</string>\n\
                   <key>CFBundleDisplayName</key>\n\
                   <string>{}</string>\n\
                   <key>CFBundleIdentifier</key>\n\
                   <string>{}</string>\n\
                   <key>CFBundleShortVersionString</key>\n\
                   <string>{}</string>\n\
                   <key>CFBundleVersion</key>\n\
                   <string>{}</string>\n\
                   <key>NSHighResolutionCapable</key>\n\
                   <true/>\n\
                 {}</dict>\n\
                 </plist>\n",
                escape_xml(&manifest.name),
                escape_xml(&manifest.name),
                escape_xml(&manifest.package_id),
                escape_xml(&manifest.version),
                manifest.version_code,
                extra_keys
            );
            fs::write(&p, plist).ok().map(|_| p)
        }
        "linux-x86_64" | "linux-arm64" => {
            let p = target_dir.join(format!("{}.desktop", safe_bin));
            let desktop = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name={}\n\
                 Comment=Compilado con Zen Lang ({})\n\
                 Exec=./{}\n\
                 Terminal=false\n\
                 Categories=Utility;Development;\n",
                manifest.name, manifest.version, safe_bin
            );
            fs::write(&p, desktop).ok().map(|_| p)
        }
        "wasm32" => {
            let p = target_dir.join("manifest.webmanifest");
            let perms_json: Vec<String> = manifest
                .permissions
                .iter()
                .map(|s| format!("\"{}\"", escape_json(s)))
                .collect();
            let json = format!(
                "{{\n\
                   \"name\": \"{}\",\n\
                   \"short_name\": \"{}\",\n\
                   \"version\": \"{}\",\n\
                   \"display\": \"standalone\",\n\
                   \"background_color\": \"#0B0F17\",\n\
                   \"theme_color\": \"#10B981\",\n\
                   \"permissions\": [{}]\n\
                 }}\n",
                escape_json(&manifest.name),
                escape_json(&manifest.name),
                escape_json(&manifest.version),
                perms_json.join(", ")
            );
            fs::write(&p, json).ok().map(|_| p)
        }
        _ => None,
    }
}

fn normalize_win32_version(v: &str) -> String {
    let mut parts: Vec<u16> = v
        .split('.')
        .filter_map(|p| p.trim().parse::<u16>().ok())
        .take(4)
        .collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    format!("{}.{}.{}.{}", parts[0], parts[1], parts[2], parts[3])
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
