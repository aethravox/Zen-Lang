// HZ · APK — Empaquetador nativo de Android (.apk), ZipAlign (4096B) y Firma APK v2
// - Descubre automáticamente archivos .keystore / .jks en el proyecto y subcarpetas
// - Si hay varios, compara sus huellas SHA-256 (usa si son idénticos; alerta al usuario si difieren)
// - Si no existe ninguno, crea automáticamente un .keystore PKCS#12 válido y firma
// - Compila .java / .kt a classes.dex si existen y hay JDK/d8; para Zen puro genera classes.dex + AXML mínimo sin SDK externo

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::hz::manifest::{load_or_create_app_manifest, ZenAppManifest};

#[derive(Debug, Clone)]
pub struct ApkBuildReport {
    pub apk_path: PathBuf,
    pub apk_size: u64,
    pub abis: Vec<String>,
    pub keystore_path: PathBuf,
    pub keystore_fingerprint: String,
    pub keystore_auto_created: bool,
    pub keystore_matches_count: usize,
    pub dex_mode: String,
    pub zipaligned: bool,
    pub v2_signed: bool,
    pub manifest_path: Option<PathBuf>,
    pub manifest_auto_created: bool,
    pub permissions_count: usize,
}

#[derive(Debug, Clone)]
struct KeystoreIdentity {
    path: PathBuf,
    cert_der: Vec<u8>,
    pub_key_spki_der: Vec<u8>,
    priv_key_pem: Vec<u8>,
    fingerprint_sha256: String,
}

pub fn build_android_apk(
    project_dir: &Path,
    zentarget_root: &Path,
    package_name: &str,
    abi_libs: &[(&str, PathBuf)],
    explicit_keystore: Option<&Path>,
    keystore_pass: Option<&str>,
) -> Result<ApkBuildReport, String> {
    let manifest = load_or_create_app_manifest(project_dir, package_name, true)?;
    build_android_apk_with_manifest(
        project_dir,
        zentarget_root,
        &manifest,
        abi_libs,
        explicit_keystore,
        keystore_pass,
    )
}

pub fn build_android_apk_with_manifest(
    project_dir: &Path,
    zentarget_root: &Path,
    manifest: &ZenAppManifest,
    abi_libs: &[(&str, PathBuf)],
    explicit_keystore: Option<&Path>,
    keystore_pass: Option<&str>,
) -> Result<ApkBuildReport, String> {
    if abi_libs.is_empty() {
        return Err(
            "APK: No se encontraron bibliotecas .so de Android para empaquetar".to_string(),
        );
    }

    let android_out_dir = zentarget_root.join("android");
    fs::create_dir_all(&android_out_dir)
        .map_err(|e| format!("APK: Error creando {}: {}", android_out_dir.display(), e))?;

    // 1. Keystore discovery, comparison & auto-generation
    let (identity, auto_created, matches_count) =
        resolve_or_create_keystore(project_dir, explicit_keystore, keystore_pass)?;

    // 2. Check for .java / .kt files in project
    let mut jvm_sources = Vec::new();
    collect_files_with_exts(project_dir, &["java", "kt"], &mut jvm_sources);
    let (classes_dex_opt, dex_mode, has_code) = if jvm_sources.is_empty() {
        (
            None,
            "NativeActivity puro sin classes.dex (hasCode=false)".to_string(),
            false,
        )
    } else {
        let dex = compile_jvm_sources_to_dex(&jvm_sources, &android_out_dir)?;
        (
            Some(dex),
            format!(
                "Compilado {} archivo(s) Java/Kotlin a classes.dex",
                jvm_sources.len()
            ),
            true,
        )
    };

    // 3. Generate binary AndroidManifest.xml (AXML) and minimal resources.arsc from Manifest.zm
    let manifest_axml = build_binary_android_manifest(manifest, has_code);
    let resources_arsc = build_minimal_resources_arsc(&manifest.package_id, &manifest.name);

    // 4. Build 16KB/4KB zipaligned APK (ZIP Stored)
    let mut entries: Vec<ZipEntryInput> = Vec::new();
    entries.push(ZipEntryInput {
        name: "AndroidManifest.xml".to_string(),
        data: manifest_axml,
        align: 4,
    });
    if let Some(classes_dex) = classes_dex_opt {
        entries.push(ZipEntryInput {
            name: "classes.dex".to_string(),
            data: classes_dex,
            align: 4,
        });
    }
    entries.push(ZipEntryInput {
        name: "resources.arsc".to_string(),
        data: resources_arsc,
        align: 4,
    });

    let mut abis = Vec::new();
    for (abi, so_path) in abi_libs {
        let so_bytes = fs::read(so_path)
            .map_err(|e| format!("APK: No se pudo leer {}: {}", so_path.display(), e))?;
        entries.push(ZipEntryInput {
            name: format!("lib/{}/libzen_app.so", abi),
            data: so_bytes,
            align: 16384,
        });
        abis.push((*abi).to_string());
    }

    let zip_parts = build_aligned_zip(&entries);

    // 5. Sign with APK Signature Scheme v2 (0x7109871a)
    let signed_apk = sign_apk_v2(&zip_parts, &identity, &android_out_dir)?;

    let apk_path = android_out_dir.join("app_zen.apk");
    fs::write(&apk_path, &signed_apk)
        .map_err(|e| format!("APK: Error escribiendo {}: {}", apk_path.display(), e))?;

    Ok(ApkBuildReport {
        apk_size: signed_apk.len() as u64,
        apk_path,
        abis,
        keystore_path: identity.path,
        keystore_fingerprint: identity.fingerprint_sha256,
        keystore_auto_created: auto_created,
        keystore_matches_count: matches_count,
        dex_mode,
        zipaligned: true,
        v2_signed: true,
        manifest_path: manifest.source_path.clone(),
        manifest_auto_created: manifest.auto_created,
        permissions_count: manifest.permissions.len(),
    })
}

// ============================================================================
// Keystore (.keystore / .jks / .p12) Discovery, Comparison & Auto-Creation
// ============================================================================

fn resolve_or_create_keystore(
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

fn collect_files_with_exts(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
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
        if p.is_dir() {
            collect_files_with_exts(&p, exts, out);
        } else if p.is_file() {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                let lower = ext.to_lowercase();
                if exts.iter().any(|&e| e == lower) {
                    out.push(p);
                }
            }
        }
    }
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

    // Check JKS magic (0xFEEDFEED) first
    if raw.len() >= 8 && raw[0..4] == [0xFE, 0xED, 0xFE, 0xED] {
        return parse_jks_identity(path, &raw, pass_opt);
    }

    // Otherwise PKCS#12 (.keystore / .p12) via openssl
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

fn parse_jks_identity(
    path: &Path,
    raw: &[u8],
    pass_opt: Option<&str>,
) -> Result<KeystoreIdentity, String> {
    let mut cur = 4usize;
    let version = read_be_u32(raw, &mut cur)?;
    if version != 2 {
        return Err(format!(
            "APK: Versión JKS {} no soportada en {}",
            version,
            path.display()
        ));
    }
    let count = read_be_u32(raw, &mut cur)?;
    let mut found_cert: Option<Vec<u8>> = None;
    let mut found_enc_key: Option<Vec<u8>> = None;

    for _ in 0..count {
        let tag = read_be_u32(raw, &mut cur)?;
        let alias_len = read_be_u16(raw, &mut cur)? as usize;
        cur = cur.saturating_add(alias_len);
        cur = cur.saturating_add(8); // timestamp
        if tag == 1 {
            let key_len = read_be_u32(raw, &mut cur)? as usize;
            if cur + key_len > raw.len() {
                return Err("APK: JKS truncado en clave privada".to_string());
            }
            if found_enc_key.is_none() {
                found_enc_key = Some(raw[cur..cur + key_len].to_vec());
            }
            cur += key_len;
            let chain_len = read_be_u32(raw, &mut cur)?;
            for cidx in 0..chain_len {
                let ctype_len = read_be_u16(raw, &mut cur)? as usize;
                cur = cur.saturating_add(ctype_len);
                let clen = read_be_u32(raw, &mut cur)? as usize;
                if cur + clen > raw.len() {
                    return Err("APK: JKS truncado en certificado".to_string());
                }
                if cidx == 0 && found_cert.is_none() {
                    found_cert = Some(raw[cur..cur + clen].to_vec());
                }
                cur += clen;
            }
        } else if tag == 2 {
            let ctype_len = read_be_u16(raw, &mut cur)? as usize;
            cur = cur.saturating_add(ctype_len);
            let clen = read_be_u32(raw, &mut cur)? as usize;
            if cur + clen > raw.len() {
                return Err("APK: JKS truncado en certificado confiable".to_string());
            }
            if found_cert.is_none() {
                found_cert = Some(raw[cur..cur + clen].to_vec());
            }
            cur += clen;
        } else {
            return Err(format!("APK: Entrada JKS desconocida ({})", tag));
        }
    }

    let cert_der = found_cert.ok_or_else(|| {
        format!(
            "APK: El archivo JKS '{}' no contiene certificados",
            path.display()
        )
    })?;
    let enc_key_info = found_enc_key.ok_or_else(|| {
        format!(
            "APK: El archivo JKS '{}' no contiene clave privada",
            path.display()
        )
    })?;

    let protected_bytes = extract_last_octet_string(&enc_key_info)?;
    let candidates: Vec<&str> = match pass_opt {
        Some(p) => vec![p],
        None => vec!["android", "", "zen", "changeit"],
    };

    let mut decrypted_pkcs8: Option<Vec<u8>> = None;
    for p in candidates {
        if let Ok(plain) = decrypt_jks_key(&protected_bytes, p) {
            decrypted_pkcs8 = Some(plain);
            break;
        }
    }
    let pkcs8_der = decrypted_pkcs8.ok_or_else(|| {
        format!(
            "APK: No se pudo descifrar la clave privada de '{}' (usa `--keystore-pass`)",
            path.display()
        )
    })?;

    let priv_pem = pkcs8_der_to_pem(&pkcs8_der);
    let spki_der = extract_spki_der_from_cert_der(&cert_der)?;
    let fp = format_hex_colon(&sha256(&cert_der));

    Ok(KeystoreIdentity {
        path: path.to_path_buf(),
        cert_der,
        pub_key_spki_der: spki_der,
        priv_key_pem: priv_pem,
        fingerprint_sha256: fp,
    })
}

fn decrypt_jks_key(protected: &[u8], password: &str) -> Result<Vec<u8>, String> {
    if protected.len() < 41 {
        return Err("Clave JKS demasiado corta".to_string());
    }
    let salt = &protected[..20];
    let enc = &protected[20..protected.len() - 20];
    let expected_check = &protected[protected.len() - 20..];

    let mut pass_utf16 = Vec::with_capacity(password.len() * 2);
    for u in password.encode_utf16() {
        pass_utf16.push((u >> 8) as u8);
        pass_utf16.push((u & 0xFF) as u8);
    }

    let mut digest = salt.to_vec();
    let mut plain = Vec::with_capacity(enc.len());
    let mut offset = 0usize;
    while offset < enc.len() {
        let mut msg = pass_utf16.clone();
        msg.extend_from_slice(&digest);
        let next_digest = sha1(&msg);
        digest = next_digest.to_vec();
        for &d in &next_digest {
            if offset >= enc.len() {
                break;
            }
            plain.push(enc[offset] ^ d);
            offset += 1;
        }
    }

    let mut check_input = pass_utf16;
    check_input.extend_from_slice(&plain);
    let got_check = sha1(&check_input);
    if got_check.as_slice() != expected_check {
        return Err("Contraseña JKS incorrecta".to_string());
    }
    Ok(plain)
}

fn extract_last_octet_string(der: &[u8]) -> Result<Vec<u8>, String> {
    // EncryptedPrivateKeyInfo ::= SEQUENCE { AlgorithmIdentifier, OCTET STRING }
    let mut pos = 0usize;
    if der.get(pos).copied() != Some(0x30) {
        return Err("DER inválido en EncryptedPrivateKeyInfo".to_string());
    }
    pos += 1;
    let _ = read_der_len(der, &mut pos)?;
    if der.get(pos).copied() != Some(0x30) {
        return Err("DER inválido en AlgorithmIdentifier".to_string());
    }
    pos += 1;
    let alg_len = read_der_len(der, &mut pos)?;
    pos += alg_len;
    if der.get(pos).copied() != Some(0x04) {
        return Err("Falta OCTET STRING en clave JKS".to_string());
    }
    pos += 1;
    let oct_len = read_der_len(der, &mut pos)?;
    if pos + oct_len > der.len() {
        return Err("OCTET STRING truncado".to_string());
    }
    Ok(der[pos..pos + oct_len].to_vec())
}

fn read_der_len(buf: &[u8], pos: &mut usize) -> Result<usize, String> {
    let first = *buf.get(*pos).ok_or("DER EOF")?;
    *pos += 1;
    if first < 0x80 {
        return Ok(first as usize);
    }
    let n = (first & 0x7F) as usize;
    if n == 0 || n > 4 || *pos + n > buf.len() {
        return Err("Longitud DER inválida".to_string());
    }
    let mut val = 0usize;
    for _ in 0..n {
        val = (val << 8) | (buf[*pos] as usize);
        *pos += 1;
    }
    Ok(val)
}

fn pem_cert_to_der(pem_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let text = String::from_utf8_lossy(pem_bytes);
    let mut b64 = String::new();
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim();
        if t.contains("BEGIN CERTIFICATE") {
            inside = true;
            continue;
        }
        if t.contains("END CERTIFICATE") {
            break;
        }
        if inside {
            b64.push_str(t);
        }
    }
    if b64.is_empty() {
        return Err("APK: No se encontró certificado X.509 en el keystore".to_string());
    }
    base64_decode(&b64)
}

fn pkcs8_der_to_pem(der: &[u8]) -> Vec<u8> {
    let b64 = base64_encode(der);
    let mut out = String::from("-----BEGIN PRIVATE KEY-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        out.push_str(&String::from_utf8_lossy(chunk));
        out.push('\n');
    }
    out.push_str("-----END PRIVATE KEY-----\n");
    out.into_bytes()
}

fn extract_spki_der_from_cert_der(cert_der: &[u8]) -> Result<Vec<u8>, String> {
    let tmp_dir = std::env::temp_dir().join(format!("zen_spki_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp_dir);
    let cert_file = tmp_dir.join("cert.der");
    fs::write(&cert_file, cert_der).map_err(|e| e.to_string())?;

    let pub_out = Command::new("openssl")
        .arg("x509")
        .arg("-inform")
        .arg("DER")
        .arg("-in")
        .arg(&cert_file)
        .arg("-pubkey")
        .arg("-noout")
        .output()
        .map_err(|e| format!("openssl x509 pubkey error: {}", e))?;
    if !pub_out.status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!(
            "openssl pubkey error: {}",
            String::from_utf8_lossy(&pub_out.stderr)
        ));
    }

    let pub_pem = tmp_dir.join("pub.pem");
    fs::write(&pub_pem, &pub_out.stdout).map_err(|e| e.to_string())?;
    let der_out = Command::new("openssl")
        .arg("pkey")
        .arg("-pubin")
        .arg("-in")
        .arg(&pub_pem)
        .arg("-outform")
        .arg("DER")
        .output()
        .map_err(|e| format!("openssl pkey DER error: {}", e))?;
    let _ = fs::remove_dir_all(&tmp_dir);
    if !der_out.status.success() {
        return Err(format!(
            "openssl pkey DER error: {}",
            String::from_utf8_lossy(&der_out.stderr)
        ));
    }
    Ok(der_out.stdout)
}

// ============================================================================
// Optional Java/Kotlin -> DEX via host JDK/d8 (if .java / .kt exist)
// ============================================================================

fn compile_jvm_sources_to_dex(sources: &[PathBuf], work_dir: &Path) -> Result<Vec<u8>, String> {
    let has_kt = sources
        .iter()
        .any(|p| p.extension().and_then(|e| e.to_str()) == Some("kt"));
    let has_java = sources
        .iter()
        .any(|p| p.extension().and_then(|e| e.to_str()) == Some("java"));

    let classes_dir = work_dir.join("jvm_classes");
    let _ = fs::remove_dir_all(&classes_dir);
    fs::create_dir_all(&classes_dir).map_err(|e| e.to_string())?;

    if has_kt && which_exists("kotlinc").is_none() {
        return Err(
            "APK: El proyecto contiene archivos .kt, pero no está instalado `kotlinc` ni Android SDK en el sistema."
                .to_string(),
        );
    }
    if has_java && which_exists("javac").is_none() {
        return Err(
            "APK: El proyecto contiene archivos .java, pero no está instalado `javac` (JDK) en el sistema."
                .to_string(),
        );
    }
    let d8_bin = which_exists("d8").ok_or_else(|| {
        "APK: Falta la herramienta `d8` de Android Build Tools para generar classes.dex".to_string()
    })?;

    if has_kt {
        let mut cmd = Command::new("kotlinc");
        for s in sources {
            cmd.arg(s);
        }
        cmd.arg("-d").arg(&classes_dir);
        let out = cmd.output().map_err(|e| format!("kotlinc error: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "kotlinc error:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    if has_java {
        let mut cmd = Command::new("javac");
        cmd.arg("-d").arg(&classes_dir);
        for s in sources {
            if s.extension().and_then(|e| e.to_str()) == Some("java") {
                cmd.arg(s);
            }
        }
        let out = cmd.output().map_err(|e| format!("javac error: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "javac error:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }

    let mut class_files = Vec::new();
    collect_files_with_exts(&classes_dir, &["class"], &mut class_files);
    if class_files.is_empty() {
        return Err("APK: No se generaron archivos .class".to_string());
    }

    let dex_out_dir = work_dir.join("dex_out");
    fs::create_dir_all(&dex_out_dir).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&d8_bin);
    cmd.arg("--output").arg(&dex_out_dir);
    for c in &class_files {
        cmd.arg(c);
    }
    let out = cmd.output().map_err(|e| format!("d8 error: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "d8 error:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    fs::read(dex_out_dir.join("classes.dex"))
        .map_err(|e| format!("APK: No se encontró classes.dex generado: {}", e))
}

fn which_exists(name: &str) -> Option<String> {
    if let Ok(out) = Command::new("which").arg(name).output() {
        if out.status.success() {
            return Some(name.to_string());
        }
    }
    None
}

// ============================================================================
// Valid Minimal Dalvik Executable (`classes.dex` format 035)
// ============================================================================

#[allow(dead_code)]
fn build_minimal_zen_dex() -> Vec<u8> {
    // Valid empty/minimal DEX 035 header (112 bytes) + 1 map_list section (16 bytes) = 128 bytes
    let mut dex = vec![0u8; 128];
    dex[0..8].copy_from_slice(b"dex\n035\0");
    write_le_u32(&mut dex, 32, 128); // file_size
    write_le_u32(&mut dex, 36, 112); // header_size
    write_le_u32(&mut dex, 40, 0x12345678); // endian_tag
    write_le_u32(&mut dex, 52, 112); // map_off
    write_le_u32(&mut dex, 104, 16); // data_size
    write_le_u32(&mut dex, 108, 112); // data_off

    // map_list at offset 112: size = 2 entries (header + map_list itself) -> 4 + 2*12 = 28 bytes
    dex.resize(112 + 28, 0);
    let total_sz = dex.len() as u32;
    write_le_u32(&mut dex, 32, total_sz);
    write_le_u32(&mut dex, 104, 28);

    write_le_u32(&mut dex, 112, 2); // map size = 2
                                    // item 0: TYPE_HEADER_ITEM (0x0000), count 1, offset 0
    write_le_u16(&mut dex, 116, 0x0000);
    write_le_u32(&mut dex, 120, 1);
    write_le_u32(&mut dex, 124, 0);
    // item 1: TYPE_MAP_LIST (0x1000), count 1, offset 112
    write_le_u16(&mut dex, 128, 0x1000);
    write_le_u32(&mut dex, 132, 1);
    write_le_u32(&mut dex, 136, 112);

    // Compute DEX SHA-1 signature over bytes [32..] -> store at [12..32]
    let sig = sha1(&dex[32..]);
    dex[12..32].copy_from_slice(&sig);

    // Compute DEX Adler-32 checksum over bytes [12..] -> store at [8..12]
    let csum = adler32(&dex[12..]);
    write_le_u32(&mut dex, 8, csum);
    dex
}

// ============================================================================
// Binary AndroidManifest.xml (AXML) + Minimal resources.arsc
// ============================================================================

fn build_binary_android_manifest(manifest: &ZenAppManifest, has_code: bool) -> Vec<u8> {
    // Resource-mapped attribute names sorted ascending by Android attr resource ID (exact aapt2 convention)
    let mut strings: Vec<&str> = vec![
        "label",                                      // 0  -> 0x01010001
        "name",                                       // 1  -> 0x01010003
        "hasCode",                                    // 2  -> 0x0101000c
        "exported",                                   // 3  -> 0x01010010
        "screenOrientation",                          // 4  -> 0x0101001e
        "configChanges",                              // 5  -> 0x0101001f
        "value",                                      // 6  -> 0x01010024
        "minSdkVersion",                              // 7  -> 0x0101020c
        "versionCode",                                // 8  -> 0x0101021b
        "versionName",                                // 9  -> 0x0101021c
        "targetSdkVersion",                           // 10 -> 0x01010270
        "extractNativeLibs",                          // 11 -> 0x010104ea
        "android",                                    // 12
        "http://schemas.android.com/apk/res/android", // 13
        "manifest",                                   // 14
        "package",                                    // 15
        &manifest.package_id,                         // 16
        &manifest.version,                            // 17
        "uses-sdk",                                   // 18
        "uses-permission",                            // 19
        "application",                                // 20
        &manifest.name,                               // 21
        "activity",                                   // 22
        "android.app.NativeActivity",                 // 23
        "meta-data",                                  // 24
        "android.app.lib_name",                       // 25
        "zen_app",                                    // 26
        "intent-filter",                              // 27
        "action",                                     // 28
        "android.intent.action.MAIN",                 // 29
        "category",                                   // 30
        "android.intent.category.LAUNCHER",           // 31
    ];
    let perm_start_idx = strings.len();
    for p in &manifest.permissions {
        strings.push(p.as_str());
    }

    let res_ids: [u32; 12] = [
        0x01010001, // 0: label
        0x01010003, // 1: name
        0x0101000c, // 2: hasCode
        0x01010010, // 3: exported
        0x0101001e, // 4: screenOrientation
        0x0101001f, // 5: configChanges
        0x01010024, // 6: value
        0x0101020c, // 7: minSdkVersion
        0x0101021b, // 8: versionCode
        0x0101021c, // 9: versionName
        0x01010270, // 10: targetSdkVersion
        0x010104ea, // 11: extractNativeLibs
    ];

    let mut body = Vec::new();
    // Standard aapt2 AndroidManifest.xml uses UTF-16 string pool (flags = 0)
    body.extend_from_slice(&encode_res_string_pool(&strings, false));
    body.extend_from_slice(&encode_xml_resource_map(&res_ids));

    const NS_PREFIX: u32 = 12;
    const NS_URI: u32 = 13;
    let bool_true: u32 = 0xFFFF_FFFF;
    let has_code_val: u32 = if has_code { bool_true } else { 0 };

    // StartNamespace
    body.extend_from_slice(&encode_xml_ns(0x0100, NS_PREFIX, NS_URI));

    // <manifest android:versionCode="..." android:versionName="..." package="...">
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        14,
        &[
            (NS_URI, 8, u32::MAX, 0x10, manifest.version_code), // versionCode
            (NS_URI, 9, 17, 0x03, 17),                          // versionName
            (u32::MAX, 15, 16, 0x03, 16),                       // package
        ],
    ));

    // <uses-sdk android:minSdkVersion="..." android:targetSdkVersion="..." />
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        18,
        &[
            (NS_URI, 7, u32::MAX, 0x10, manifest.min_sdk),
            (NS_URI, 10, u32::MAX, 0x10, manifest.target_sdk),
        ],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 18));

    // <uses-permission android:name="..." />
    for i in 0..manifest.permissions.len() {
        let s_idx = (perm_start_idx + i) as u32;
        body.extend_from_slice(&encode_xml_start_elem(
            u32::MAX,
            19,
            &[(NS_URI, 1, s_idx, 0x03, s_idx)],
        ));
        body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 19));
    }

    // <application android:label="..." android:hasCode="..." android:extractNativeLibs="true">
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        20,
        &[
            (NS_URI, 0, 21, 0x03, 21),                 // label
            (NS_URI, 2, u32::MAX, 0x12, has_code_val), // hasCode (0x0101000c)
            (NS_URI, 11, u32::MAX, 0x12, bool_true),   // extractNativeLibs = true
        ],
    ));

    // <activity ...>
    let mut act_attrs = vec![
        (NS_URI, 0, 21, 0x03, 21),              // label
        (NS_URI, 1, 23, 0x03, 23),              // name = android.app.NativeActivity
        (NS_URI, 3, u32::MAX, 0x12, bool_true), // exported = true
    ];
    if let Some(orient_val) = manifest.android_screen_orientation() {
        act_attrs.push((NS_URI, 4, u32::MAX, 0x10, orient_val)); // screenOrientation
    }
    act_attrs.push((NS_URI, 5, u32::MAX, 0x11, 0x04a0)); // configChanges
    body.extend_from_slice(&encode_xml_start_elem(u32::MAX, 22, &act_attrs));

    // <meta-data android:name="android.app.lib_name" android:value="zen_app" />
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        24,
        &[(NS_URI, 1, 25, 0x03, 25), (NS_URI, 6, 26, 0x03, 26)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 24));

    // <intent-filter>
    body.extend_from_slice(&encode_xml_start_elem(u32::MAX, 27, &[]));
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        28,
        &[(NS_URI, 1, 29, 0x03, 29)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 28));
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        30,
        &[(NS_URI, 1, 31, 0x03, 31)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 30));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 27));

    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 22)); // </activity>
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 20)); // </application>
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 14)); // </manifest>
    body.extend_from_slice(&encode_xml_ns(0x0101, NS_PREFIX, NS_URI)); // EndNamespace

    let mut out = Vec::with_capacity(8 + body.len());
    push_u16(&mut out, 0x0003); // RES_XML_TYPE
    push_u16(&mut out, 8);
    push_u32(&mut out, (8 + body.len()) as u32);
    out.extend_from_slice(&body);
    out
}

fn encode_res_string_pool(strings: &[&str], utf8: bool) -> Vec<u8> {
    let count = strings.len() as u32;
    let mut offsets = Vec::with_capacity(strings.len());
    let mut str_data = Vec::new();

    for s in strings {
        offsets.push(str_data.len() as u32);
        if utf8 {
            let char_len = s.chars().count();
            let byte_len = s.len();
            push_len8(&mut str_data, char_len);
            push_len8(&mut str_data, byte_len);
            str_data.extend_from_slice(s.as_bytes());
            str_data.push(0);
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            push_u16(&mut str_data, units.len() as u16);
            for u in units {
                push_u16(&mut str_data, u);
            }
            push_u16(&mut str_data, 0);
        }
    }
    while str_data.len() % 4 != 0 {
        str_data.push(0);
    }

    let header_size = 28u32;
    let strings_start = header_size + count * 4;
    let total_size = strings_start + str_data.len() as u32;
    let flags = if utf8 { 1u32 << 8 } else { 0u32 };

    let mut out = Vec::with_capacity(total_size as usize);
    push_u16(&mut out, 0x0001); // RES_STRING_POOL_TYPE
    push_u16(&mut out, header_size as u16);
    push_u32(&mut out, total_size);
    push_u32(&mut out, count);
    push_u32(&mut out, 0); // styleCount
    push_u32(&mut out, flags);
    push_u32(&mut out, strings_start);
    push_u32(&mut out, 0); // stylesStart
    for off in offsets {
        push_u32(&mut out, off);
    }
    out.extend_from_slice(&str_data);
    out
}

fn push_len8(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
    } else {
        out.push(((len >> 8) as u8) | 0x80);
        out.push((len & 0xFF) as u8);
    }
}

fn encode_xml_resource_map(ids: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + ids.len() * 4);
    push_u16(&mut out, 0x0180); // RES_XML_RESOURCE_MAP_TYPE
    push_u16(&mut out, 8);
    push_u32(&mut out, (8 + ids.len() * 4) as u32);
    for &id in ids {
        push_u32(&mut out, id);
    }
    out
}

fn encode_xml_ns(chunk_type: u16, prefix: u32, uri: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    push_u16(&mut out, chunk_type);
    push_u16(&mut out, 16);
    push_u32(&mut out, 24);
    push_u32(&mut out, 1); // lineNumber
    push_u32(&mut out, u32::MAX); // comment
    push_u32(&mut out, prefix);
    push_u32(&mut out, uri);
    out
}

fn encode_xml_start_elem(ns: u32, name: u32, attrs: &[(u32, u32, u32, u8, u32)]) -> Vec<u8> {
    let total_size = 36 + attrs.len() * 20;
    let mut out = Vec::with_capacity(total_size);
    push_u16(&mut out, 0x0102); // RES_XML_START_ELEMENT_TYPE
    push_u16(&mut out, 16);
    push_u32(&mut out, total_size as u32);
    push_u32(&mut out, 1);
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, ns);
    push_u32(&mut out, name);
    push_u16(&mut out, 20); // attributeStart
    push_u16(&mut out, 20); // attributeSize
    push_u16(&mut out, attrs.len() as u16);
    push_u16(&mut out, 0); // idIndex
    push_u16(&mut out, 0); // classIndex
    push_u16(&mut out, 0); // styleIndex
    for &(a_ns, a_name, raw_val, vtype, vdata) in attrs {
        push_u32(&mut out, a_ns);
        push_u32(&mut out, a_name);
        push_u32(&mut out, raw_val);
        push_u16(&mut out, 8); // Res_value.size
        out.push(0); // res0
        out.push(vtype);
        push_u32(&mut out, vdata);
    }
    out
}

fn encode_xml_end_elem(ns: u32, name: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    push_u16(&mut out, 0x0103); // RES_XML_END_ELEMENT_TYPE
    push_u16(&mut out, 16);
    push_u32(&mut out, 24);
    push_u32(&mut out, 1);
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, ns);
    push_u32(&mut out, name);
    out
}

fn build_minimal_resources_arsc(pkg_name: &str, app_label: &str) -> Vec<u8> {
    let global_pool = encode_res_string_pool(&[app_label], true);
    let type_strings = encode_res_string_pool(&["string"], true);
    let key_strings = encode_res_string_pool(&["app_name"], true);

    // RES_TABLE_TYPE_SPEC_TYPE (0x0202): header 16 + 1 entry flags (u32) = 20 bytes
    let mut type_spec = Vec::with_capacity(20);
    push_u16(&mut type_spec, 0x0202);
    push_u16(&mut type_spec, 16);
    push_u32(&mut type_spec, 20);
    type_spec.push(1); // id = 1
    type_spec.push(0);
    push_u16(&mut type_spec, 0);
    push_u32(&mut type_spec, 1); // entryCount
    push_u32(&mut type_spec, 0); // configMask

    // RES_TABLE_TYPE_TYPE (0x0201)
    let mut type_chunk = Vec::new();
    let type_hdr_size = 84u16; // standard ResTable_type header with 64-byte ResTable_config
    let entries_start = type_hdr_size as u32 + 4; // 1 offset u32
    let entry_bytes_len = 8 + 8; // ResTable_entry (8) + Res_value (8)
    let total_type_sz = entries_start + entry_bytes_len as u32;
    push_u16(&mut type_chunk, 0x0201);
    push_u16(&mut type_chunk, type_hdr_size);
    push_u32(&mut type_chunk, total_type_sz);
    type_chunk.push(1); // id = 1
    type_chunk.push(0);
    push_u16(&mut type_chunk, 0);
    push_u32(&mut type_chunk, 1); // entryCount
    push_u32(&mut type_chunk, entries_start);
    // ResTable_config (64 bytes, starting with size = 64)
    push_u32(&mut type_chunk, 64);
    type_chunk.extend_from_slice(&[0u8; 60]);
    // Entry 0 offset = 0
    push_u32(&mut type_chunk, 0);
    // ResTable_entry: size=8, flags=0, key=0
    push_u16(&mut type_chunk, 8);
    push_u16(&mut type_chunk, 0);
    push_u32(&mut type_chunk, 0);
    // Res_value: size=8, res0=0, type=TYPE_STRING(0x03), data=0
    push_u16(&mut type_chunk, 8);
    type_chunk.push(0);
    type_chunk.push(0x03);
    push_u32(&mut type_chunk, 0);

    // RES_TABLE_PACKAGE_TYPE (0x0200): header 288 bytes
    let pkg_hdr_size = 288u32;
    let type_strings_off = pkg_hdr_size;
    let key_strings_off = type_strings_off + type_strings.len() as u32;
    let pkg_body_len = type_strings.len() + key_strings.len() + type_spec.len() + type_chunk.len();
    let pkg_total = pkg_hdr_size + pkg_body_len as u32;

    let mut pkg_chunk = Vec::with_capacity(pkg_total as usize);
    push_u16(&mut pkg_chunk, 0x0200);
    push_u16(&mut pkg_chunk, pkg_hdr_size as u16);
    push_u32(&mut pkg_chunk, pkg_total);
    push_u32(&mut pkg_chunk, 0x7f); // package id
                                    // 128 UTF-16 code units = 256 bytes for package name
    let mut name_units: Vec<u16> = pkg_name.encode_utf16().take(127).collect();
    name_units.resize(128, 0);
    for u in name_units {
        push_u16(&mut pkg_chunk, u);
    }
    push_u32(&mut pkg_chunk, type_strings_off);
    push_u32(&mut pkg_chunk, 1); // lastPublicType
    push_u32(&mut pkg_chunk, key_strings_off);
    push_u32(&mut pkg_chunk, 1); // lastPublicKey
    push_u32(&mut pkg_chunk, 0); // typeIdOffset
    pkg_chunk.extend_from_slice(&type_strings);
    pkg_chunk.extend_from_slice(&key_strings);
    pkg_chunk.extend_from_slice(&type_spec);
    pkg_chunk.extend_from_slice(&type_chunk);

    // RES_TABLE_TYPE (0x0002)
    let table_total = 12 + global_pool.len() + pkg_chunk.len();
    let mut out = Vec::with_capacity(table_total);
    push_u16(&mut out, 0x0002);
    push_u16(&mut out, 12);
    push_u32(&mut out, table_total as u32);
    push_u32(&mut out, 1); // packageCount
    out.extend_from_slice(&global_pool);
    out.extend_from_slice(&pkg_chunk);
    out
}

// ============================================================================
// 4096-byte ZipAligned ZIP Builder + APK Signature Scheme v2 Signer
// ============================================================================

struct ZipEntryInput {
    name: String,
    data: Vec<u8>,
    align: usize,
}

struct BuiltZipParts {
    entries_bytes: Vec<u8>,
    central_dir_bytes: Vec<u8>,
    entry_count: u16,
}

fn build_aligned_zip(entries: &[ZipEntryInput]) -> BuiltZipParts {
    let mut entries_bytes = Vec::new();
    let mut cd_bytes = Vec::new();

    for e in entries {
        let name_bytes = e.name.as_bytes();
        let align = e.align.max(1);
        let base_data_off = entries_bytes.len() + 30 + name_bytes.len();
        let rem = base_data_off % align;
        let pad = if rem == 0 { 0 } else { align - rem };

        let crc = crc32(&e.data);
        let size = e.data.len() as u32;
        let local_header_off = entries_bytes.len() as u32;

        // Local File Header (30 bytes)
        push_u32(&mut entries_bytes, 0x04034b50);
        push_u16(&mut entries_bytes, 20); // version needed
        push_u16(&mut entries_bytes, 0); // flags
        push_u16(&mut entries_bytes, 0); // compression: 0 = STORED
        push_u16(&mut entries_bytes, 0); // mod time
        push_u16(&mut entries_bytes, 0x5421); // mod date
        push_u32(&mut entries_bytes, crc);
        push_u32(&mut entries_bytes, size);
        push_u32(&mut entries_bytes, size);
        push_u16(&mut entries_bytes, name_bytes.len() as u16);
        push_u16(&mut entries_bytes, pad as u16);
        entries_bytes.extend_from_slice(name_bytes);
        entries_bytes.resize(entries_bytes.len() + pad, 0);
        entries_bytes.extend_from_slice(&e.data);

        // Central Directory Header (46 bytes)
        push_u32(&mut cd_bytes, 0x02014b50);
        push_u16(&mut cd_bytes, 20); // version made by
        push_u16(&mut cd_bytes, 20); // version needed
        push_u16(&mut cd_bytes, 0); // flags
        push_u16(&mut cd_bytes, 0); // STORED
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0x5421);
        push_u32(&mut cd_bytes, crc);
        push_u32(&mut cd_bytes, size);
        push_u32(&mut cd_bytes, size);
        push_u16(&mut cd_bytes, name_bytes.len() as u16);
        push_u16(&mut cd_bytes, 0); // extra len
        push_u16(&mut cd_bytes, 0); // comment len
        push_u16(&mut cd_bytes, 0); // disk start
        push_u16(&mut cd_bytes, 0); // internal attrs
        push_u32(&mut cd_bytes, 0); // external attrs
        push_u32(&mut cd_bytes, local_header_off);
        cd_bytes.extend_from_slice(name_bytes);
    }

    BuiltZipParts {
        entries_bytes,
        central_dir_bytes: cd_bytes,
        entry_count: entries.len() as u16,
    }
}

fn build_eocd(entry_count: u16, cd_size: u32, cd_offset: u32) -> Vec<u8> {
    let mut eocd = Vec::with_capacity(22);
    push_u32(&mut eocd, 0x06054b50);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, entry_count);
    push_u16(&mut eocd, entry_count);
    push_u32(&mut eocd, cd_size);
    push_u32(&mut eocd, cd_offset);
    push_u16(&mut eocd, 0);
    eocd
}

fn sign_apk_v2(
    zip: &BuiltZipParts,
    identity: &KeystoreIdentity,
    work_dir: &Path,
) -> Result<Vec<u8>, String> {
    // 1. Compute APK Signature Scheme v2 SHA-256 content digest over:
    //    (1) entries_bytes, (2) central_dir_bytes, (3) EOCD with cd_offset = entries_bytes.len()
    let eocd_for_digest = build_eocd(
        zip.entry_count,
        zip.central_dir_bytes.len() as u32,
        zip.entries_bytes.len() as u32,
    );
    let content_digest =
        compute_apk_v2_sha256(&[&zip.entries_bytes, &zip.central_dir_bytes, &eocd_for_digest]);

    // 2. Build signed-data
    const SIG_ALGO_RSA_PKCS1_SHA256: u32 = 0x0103;
    let mut digests_seq = Vec::new();
    let mut digest_entry = Vec::new();
    push_u32(&mut digest_entry, SIG_ALGO_RSA_PKCS1_SHA256);
    push_lp_bytes(&mut digest_entry, &content_digest);
    push_lp_bytes(&mut digests_seq, &digest_entry);

    let mut certs_seq = Vec::new();
    push_lp_bytes(&mut certs_seq, &identity.cert_der);

    let mut signed_data = Vec::new();
    push_lp_bytes(&mut signed_data, &digests_seq);
    push_lp_bytes(&mut signed_data, &certs_seq);
    push_u32(&mut signed_data, 0); // additional-attributes (empty)

    // 3. Sign signed_data with private key via openssl
    let sig_bytes = sign_sha256_rsa_pkcs1(&signed_data, &identity.priv_key_pem, work_dir)?;

    let mut sigs_seq = Vec::new();
    let mut sig_entry = Vec::new();
    push_u32(&mut sig_entry, SIG_ALGO_RSA_PKCS1_SHA256);
    push_lp_bytes(&mut sig_entry, &sig_bytes);
    push_lp_bytes(&mut sigs_seq, &sig_entry);

    let mut signer = Vec::new();
    push_lp_bytes(&mut signer, &signed_data);
    push_lp_bytes(&mut signer, &sigs_seq);
    push_lp_bytes(&mut signer, &identity.pub_key_spki_der);

    let mut signers_seq = Vec::new();
    push_lp_bytes(&mut signers_seq, &signer);

    let mut v2_value = Vec::new();
    push_lp_bytes(&mut v2_value, &signers_seq);

    // 4. Construct APK Signing Block (ID 0x7109871a)
    let pair_len = 4u64 + v2_value.len() as u64;
    let mut pairs_bytes = Vec::new();
    push_u64(&mut pairs_bytes, pair_len);
    push_u32(&mut pairs_bytes, 0x7109871a);
    pairs_bytes.extend_from_slice(&v2_value);

    // Optional alignment padding so total block aligns nicely
    let block_size = (pairs_bytes.len() + 8 + 16) as u64;

    let mut sig_block = Vec::with_capacity(8 + block_size as usize);
    push_u64(&mut sig_block, block_size);
    sig_block.extend_from_slice(&pairs_bytes);
    push_u64(&mut sig_block, block_size);
    sig_block.extend_from_slice(b"APK Sig Block 42");

    // 5. Assemble final signed APK with updated EOCD cd_offset
    let final_cd_offset = (zip.entries_bytes.len() + sig_block.len()) as u32;
    let final_eocd = build_eocd(
        zip.entry_count,
        zip.central_dir_bytes.len() as u32,
        final_cd_offset,
    );

    let mut out = Vec::with_capacity(
        zip.entries_bytes.len() + sig_block.len() + zip.central_dir_bytes.len() + final_eocd.len(),
    );
    out.extend_from_slice(&zip.entries_bytes);
    out.extend_from_slice(&sig_block);
    out.extend_from_slice(&zip.central_dir_bytes);
    out.extend_from_slice(&final_eocd);
    Ok(out)
}

fn compute_apk_v2_sha256(sections: &[&[u8]]) -> [u8; 32] {
    const CHUNK_SIZE: usize = 1_048_576;
    let mut chunk_digests = Vec::new();
    let mut chunk_count = 0u32;

    for sec in sections {
        for chunk in sec.chunks(CHUNK_SIZE) {
            let mut input = Vec::with_capacity(5 + chunk.len());
            input.push(0xa5);
            push_u32(&mut input, chunk.len() as u32);
            input.extend_from_slice(chunk);
            let d = sha256(&input);
            chunk_digests.extend_from_slice(&d);
            chunk_count += 1;
        }
    }

    let mut top = Vec::with_capacity(5 + chunk_digests.len());
    top.push(0x5a);
    push_u32(&mut top, chunk_count);
    top.extend_from_slice(&chunk_digests);
    sha256(&top)
}

fn sign_sha256_rsa_pkcs1(data: &[u8], priv_pem: &[u8], work_dir: &Path) -> Result<Vec<u8>, String> {
    let tmp = work_dir.join(".tmp_sign");
    let _ = fs::create_dir_all(&tmp);
    let key_file = tmp.join("k.pem");
    let in_file = tmp.join("in.bin");
    let sig_file = tmp.join("sig.bin");
    fs::write(&key_file, priv_pem).map_err(|e| e.to_string())?;
    fs::write(&in_file, data).map_err(|e| e.to_string())?;

    let out = Command::new("openssl")
        .arg("dgst")
        .arg("-sha256")
        .arg("-sign")
        .arg(&key_file)
        .arg("-out")
        .arg(&sig_file)
        .arg(&in_file)
        .output()
        .map_err(|e| format!("APK: openssl sign error: {}", e))?;
    if !out.status.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!(
            "APK: Error firmando con clave privada:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let sig = fs::read(&sig_file).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(sig)
}

// ============================================================================
// Pure-Rust Hash Primitives (SHA-256, SHA-1, CRC-32, Adler-32, Base64)
// ============================================================================

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..(i + 1) * 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for i in 0..5 {
        out[i * 4..(i + 1) * 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFFFFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB88320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn format_hex_colon(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

fn base64_encode(input: &[u8]) -> String {
    const TBL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 0x3F) as usize] as char);
        out.push(TBL[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TBL[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TBL[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("Base64 inválido".to_string()),
        } as u32;
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_lp_bytes(out: &mut Vec<u8>, data: &[u8]) {
    push_u32(out, data.len() as u32);
    out.extend_from_slice(data);
}

fn read_be_u16(buf: &[u8], cur: &mut usize) -> Result<u16, String> {
    if *cur + 2 > buf.len() {
        return Err("JKS EOF u16".to_string());
    }
    let v = u16::from_be_bytes([buf[*cur], buf[*cur + 1]]);
    *cur += 2;
    Ok(v)
}

fn read_be_u32(buf: &[u8], cur: &mut usize) -> Result<u32, String> {
    if *cur + 4 > buf.len() {
        return Err("JKS EOF u32".to_string());
    }
    let v = u32::from_be_bytes([buf[*cur], buf[*cur + 1], buf[*cur + 2], buf[*cur + 3]]);
    *cur += 4;
    Ok(v)
}

fn write_le_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn write_le_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
