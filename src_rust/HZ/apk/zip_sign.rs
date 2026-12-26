// 4096-byte / 16KB ZipAligned ZIP Builder + APK Signature Scheme v2 Signer

use std::fs;
use std::path::Path;
use std::process::Command;

use super::crypto::{crc32, push_lp_bytes, push_u16, push_u32, push_u64, sha256};
use super::KeystoreIdentity;

pub(super) struct ZipEntryInput {
    pub(super) name: String,
    pub(super) data: Vec<u8>,
    pub(super) align: usize,
}

pub(super) struct BuiltZipParts {
    pub(super) entries_bytes: Vec<u8>,
    pub(super) central_dir_bytes: Vec<u8>,
    pub(super) entry_count: u16,
}

pub(super) fn build_aligned_zip(entries: &[ZipEntryInput]) -> BuiltZipParts {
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

        push_u32(&mut entries_bytes, 0x04034b50);
        push_u16(&mut entries_bytes, 20);
        push_u16(&mut entries_bytes, 0);
        push_u16(&mut entries_bytes, 0);
        push_u16(&mut entries_bytes, 0);
        push_u16(&mut entries_bytes, 0x5421);
        push_u32(&mut entries_bytes, crc);
        push_u32(&mut entries_bytes, size);
        push_u32(&mut entries_bytes, size);
        push_u16(&mut entries_bytes, name_bytes.len() as u16);
        push_u16(&mut entries_bytes, pad as u16);
        entries_bytes.extend_from_slice(name_bytes);
        entries_bytes.resize(entries_bytes.len() + pad, 0);
        entries_bytes.extend_from_slice(&e.data);

        push_u32(&mut cd_bytes, 0x02014b50);
        push_u16(&mut cd_bytes, 20);
        push_u16(&mut cd_bytes, 20);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0x5421);
        push_u32(&mut cd_bytes, crc);
        push_u32(&mut cd_bytes, size);
        push_u32(&mut cd_bytes, size);
        push_u16(&mut cd_bytes, name_bytes.len() as u16);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0);
        push_u16(&mut cd_bytes, 0);
        push_u32(&mut cd_bytes, 0);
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

pub(super) fn sign_apk_v2(
    zip: &BuiltZipParts,
    identity: &KeystoreIdentity,
    work_dir: &Path,
) -> Result<Vec<u8>, String> {
    let eocd_for_digest = build_eocd(
        zip.entry_count,
        zip.central_dir_bytes.len() as u32,
        zip.entries_bytes.len() as u32,
    );
    let content_digest =
        compute_apk_v2_sha256(&[&zip.entries_bytes, &zip.central_dir_bytes, &eocd_for_digest]);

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
    push_u32(&mut signed_data, 0);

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

    let pair_len = 4u64 + v2_value.len() as u64;
    let mut pairs_bytes = Vec::new();
    push_u64(&mut pairs_bytes, pair_len);
    push_u32(&mut pairs_bytes, 0x7109871a);
    pairs_bytes.extend_from_slice(&v2_value);

    let block_size = (pairs_bytes.len() + 8 + 16) as u64;

    let mut sig_block = Vec::with_capacity(8 + block_size as usize);
    push_u64(&mut sig_block, block_size);
    sig_block.extend_from_slice(&pairs_bytes);
    push_u64(&mut sig_block, block_size);
    sig_block.extend_from_slice(b"APK Sig Block 42");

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
