// JKS keystore parser and DER/PEM key extraction helpers

use std::fs;
use std::path::Path;
use std::process::Command;

use super::crypto::{
    base64_decode, base64_encode, format_hex_colon, read_be_u16, read_be_u32, sha1, sha256,
};
use super::KeystoreIdentity;

pub(super) fn parse_jks_identity(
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
        cur = cur.saturating_add(8);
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

pub(super) fn pem_cert_to_der(pem_bytes: &[u8]) -> Result<Vec<u8>, String> {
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

pub(super) fn extract_spki_der_from_cert_der(cert_der: &[u8]) -> Result<Vec<u8>, String> {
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
