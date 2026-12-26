// Keystore (.keystore / .jks / .p12) Discovery, Comparison & Auto-Creation

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::crypto::{format_hex_colon, sha256};
use super::jks::{extract_spki_der_from_cert_der, parse_jks_identity, pem_cert_to_der};
use super::{collect_files_with_exts, KeystoreIdentity};

pub(super) fn resolve_or_create_keystore(
    project_dir: &Path,
    explicit: Option<&Path>,
    pass_opt: Option<&str>,
) -> Result<(KeystoreIdentity, bool, usize), String> {
    if let Some(p) = explicit {
        if !p.is_file() {
            return Err(format!(
                "APK: No existe el keystore especificado: {}",
                p.display()
            ));
        }
        if let Ok(sb) = std::env::var("ZEN_WORKSPACE_SANDBOX") {
            if !sb.trim().is_empty() {
                if let (Ok(sb_canon), Ok(p_canon)) = (fs::canonicalize(sb), fs::canonicalize(p)) {
                    if !p_canon.starts_with(sb_canon) {
                        return Err(
                            "APK: Keystore fuera del espacio de trabajo permitido".to_string()
                        );
                    }
                }
            }
        }
        let id = load_keystore_identity(p, pass_opt)?;
        return Ok((id, false, 1));
    }

    let mut found = Vec::new();
    collect_files_with_exts(project_dir, &["keystore", "jks", "p12"], &mut found);
    found.sort();

    if found.is_empty() {
        let auto_path = project_dir.join("zen_debug.keystore");
        let id = create_auto_keystore(&auto_path, pass_opt.unwrap_or("android"))?;
        return Ok((id, true, 0));
    }

    let mut loaded = Vec::with_capacity(found.len());
    for p in &found {
        loaded.push(load_keystore_identity(p, pass_opt)?);
    }

    let first_fp = loaded[0].fingerprint_sha256.clone();
    let mut distinct_fps = HashSet::new();
    for item in &loaded {
        distinct_fps.insert(item.fingerprint_sha256.clone());
    }

    if distinct_fps.len() > 1 {
        let mut msg = String::from(
            "APK: Se encontraron múltiples keystores distintos en el proyecto y no coinciden en su firma:\n",
        );
        for item in &loaded {
            let rel = item
                .path
                .strip_prefix(project_dir)
                .unwrap_or(&item.path)
                .display();
            msg.push_str(&format!(
                "  - {} (SHA-256: {})\n",
                rel, item.fingerprint_sha256
            ));
        }
        msg.push_str(
            "Deja un único keystore, asegúrate de que sean idénticos o indica cuál usar con `--keystore <ruta>`.",
        );
        return Err(msg);
    }

    let count = loaded.len();
    let chosen = loaded.into_iter().next().unwrap();
    let _ = first_fp;
    Ok((chosen, false, count))
}

fn create_auto_keystore(dest_path: &Path, password: &str) -> Result<KeystoreIdentity, String> {
    let temp_dir = dest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("zentarget")
        .join(".tmp_ks");
    fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("APK: Error creando temp keystore: {}", e))?;

    let key_pem = temp_dir.join("key.pem");
    let cert_pem = temp_dir.join("cert.pem");

    let req_out = Command::new("openssl")
        .arg("req")
        .arg("-x509")
        .arg("-newkey")
        .arg("rsa:2048")
        .arg("-nodes")
        .arg("-keyout")
        .arg(&key_pem)
        .arg("-out")
        .arg(&cert_pem)
        .arg("-days")
        .arg("10000")
        .arg("-subj")
        .arg("/CN=Zen Lang App/O=ZenLang/C=ES")
        .output()
        .map_err(|e| {
            format!(
                "APK: Se requiere openssl para generar keystore automático: {}",
                e
            )
        })?;
    if !req_out.status.success() {
        return Err(format!(
            "APK: Error generando certificado X.509 con openssl:\n{}",
            String::from_utf8_lossy(&req_out.stderr)
        ));
    }

    let pass_arg = format!("pass:{}", password);
    let p12_out = Command::new("openssl")
        .arg("pkcs12")
        .arg("-export")
        .arg("-out")
        .arg(dest_path)
        .arg("-inkey")
        .arg(&key_pem)
        .arg("-in")
        .arg(&cert_pem)
        .arg("-name")
        .arg("zenkey")
        .arg("-passout")
        .arg(&pass_arg)
        .output()
        .map_err(|e| format!("APK: Error creando PKCS#12 keystore: {}", e))?;
    if !p12_out.status.success() {
        return Err(format!(
            "APK: Error exportando .keystore PKCS#12:\n{}",
            String::from_utf8_lossy(&p12_out.stderr)
        ));
    }

    let _ = fs::remove_dir_all(&temp_dir);
    load_keystore_identity(dest_path, Some(password))
}

fn load_keystore_identity(path: &Path, pass_opt: Option<&str>) -> Result<KeystoreIdentity, String> {
    let raw = fs::read(path)
        .map_err(|e| format!("APK: No se pudo leer keystore {}: {}", path.display(), e))?;

    if raw.len() >= 8 && raw[0..4] == [0xFE, 0xED, 0xFE, 0xED] {
        return parse_jks_identity(path, &raw, pass_opt);
    }

    let candidates: Vec<&str> = match pass_opt {
        Some(p) => vec![p],
        None => vec!["android", "", "zen", "changeit"],
    };

    for pass in candidates {
        if let Ok(id) = parse_pkcs12_with_openssl(path, pass) {
            return Ok(id);
        }
    }

    Err(format!(
        "APK: No se pudo abrir el keystore PKCS#12 '{}' (verifica la contraseña con `--keystore-pass`)",
        path.display()
    ))
}

fn parse_pkcs12_with_openssl(path: &Path, pass: &str) -> Result<KeystoreIdentity, String> {
    let pass_arg = format!("pass:{}", pass);
    let cert_out = Command::new("openssl")
        .arg("pkcs12")
        .arg("-in")
        .arg(path)
        .arg("-clcerts")
        .arg("-nokeys")
        .arg("-passin")
        .arg(&pass_arg)
        .output()
        .map_err(|e| format!("openssl pkcs12 cert error: {}", e))?;
    if !cert_out.status.success() {
        return Err("bad pass".to_string());
    }

    let key_out = Command::new("openssl")
        .arg("pkcs12")
        .arg("-in")
        .arg(path)
        .arg("-nocerts")
        .arg("-nodes")
        .arg("-passin")
        .arg(&pass_arg)
        .output()
        .map_err(|e| format!("openssl pkcs12 key error: {}", e))?;
    if !key_out.status.success() {
        return Err("bad key".to_string());
    }

    let cert_der = pem_cert_to_der(&cert_out.stdout)?;
    let spki_der = extract_spki_der_from_cert_der(&cert_der)?;
    let fp = format_hex_colon(&sha256(&cert_der));

    Ok(KeystoreIdentity {
        path: path.to_path_buf(),
        cert_der,
        pub_key_spki_der: spki_der,
        priv_key_pem: key_out.stdout,
        fingerprint_sha256: fp,
    })
}
