// HZ · APK — Empaquetador nativo de Android (.apk), ZipAlign (4096B) y Firma APK v2

mod crypto;
mod dex_axml;
mod jks;
mod keystore;
mod zip_sign;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::hz::manifest::{load_or_create_app_manifest, ZenAppManifest};

use dex_axml::{build_binary_android_manifest, build_minimal_resources_arsc};
use keystore::resolve_or_create_keystore;
use zip_sign::{build_aligned_zip, sign_apk_v2, ZipEntryInput};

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
pub(super) struct KeystoreIdentity {
    pub(super) path: PathBuf,
    pub(super) cert_der: Vec<u8>,
    pub(super) pub_key_spki_der: Vec<u8>,
    pub(super) priv_key_pem: Vec<u8>,
    pub(super) fingerprint_sha256: String,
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

    let (identity, auto_created, matches_count) =
        resolve_or_create_keystore(project_dir, explicit_keystore, keystore_pass)?;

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

    let manifest_axml = build_binary_android_manifest(manifest, has_code);
    let resources_arsc = build_minimal_resources_arsc(&manifest.package_id, &manifest.name);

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
    let signed_apk = sign_apk_v2(&zip_parts, &identity, &android_out_dir)?;

    let apk_base: String = manifest
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let apk_stem = if apk_base.is_empty() { "zen_app" } else { apk_base.as_str() };
    let apk_path = android_out_dir.join(format!("{}.apk", apk_stem));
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

pub(super) fn collect_files_with_exts(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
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
