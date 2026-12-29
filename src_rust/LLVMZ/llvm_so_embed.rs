use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/embedded_llvm.rs"));

static LLD_READY: OnceLock<()> = OnceLock::new();

pub(super) fn write_embedded_file(dest: &Path, bytes: &[u8]) -> Option<()> {
    let needs_write = match fs::metadata(dest) {
        Ok(meta) => meta.len() != bytes.len() as u64,
        Err(_) => true,
    };
    if needs_write {
        let parent = dest.parent()?;
        fs::create_dir_all(parent).ok()?;
        let fname = dest.file_name().and_then(|n| n.to_str()).unwrap_or("bin");
        let tmp = parent.join(format!(".{}.tmp_{}", fname, std::process::id()));
        fs::write(&tmp, bytes).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
        }
        if fs::rename(&tmp, dest).is_err() {
            let _ = fs::remove_file(&tmp);
            if !dest.is_file() {
                return None;
            }
        }
    }
    Some(())
}

pub(super) fn extract_embedded_llvm() -> Option<(String, String)> {
    let name = EMBEDDED_LLVM_NAME?;
    if EMBEDDED_LLVM_BYTES.is_empty() {
        return None;
    }
    let llvm_dir = crate::hz::registry::global_llvm_dir().ok()?;
    let target_sub = if cfg!(windows) && name.ends_with(".dll") {
        llvm_dir.join("bin")
    } else {
        llvm_dir.join("lib")
    };
    let dest = target_sub.join(name);
    write_embedded_file(&dest, EMBEDDED_LLVM_BYTES)?;
    Some((dest.to_string_lossy().into_owned(), name.to_string()))
}

pub(super) fn ensure_embedded_lld() {
    LLD_READY.get_or_init(|| {
        let _ = extract_embedded_llvm();
        let Some(name) = EMBEDDED_LLD_NAME else {
            return;
        };
        if EMBEDDED_LLD_BYTES.is_empty() {
            return;
        }
        let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() else {
            return;
        };
        let bin_dir = llvm_dir.join("bin");
        let dest = bin_dir.join(name);
        if write_embedded_file(&dest, EMBEDDED_LLD_BYTES).is_none() {
            return;
        }

        if EMBEDDED_LLD_IS_MULTICALL {
            for alias in ["ld.lld", "lld-link", "ld64.lld", "wasm-ld"] {
                #[cfg(unix)]
                {
                    let link_path = bin_dir.join(alias);
                    let already_ok = fs::read_link(&link_path)
                        .map(|t| t == Path::new(name))
                        .unwrap_or(false);
                    if !already_ok {
                        let _ = fs::remove_file(&link_path);
                        let _ = std::os::unix::fs::symlink(name, &link_path);
                    }
                }
                #[cfg(windows)]
                {
                    let alias_exe = bin_dir.join(format!("{}.exe", alias));
                    if !alias_exe.is_file()
                        || fs::metadata(&alias_exe)
                            .map(|m| m.len() != EMBEDDED_LLD_BYTES.len() as u64)
                            .unwrap_or(true)
                    {
                        let _ = fs::hard_link(&dest, &alias_exe).or_else(|_| fs::copy(&dest, &alias_exe).map(|_| ()));
                    }
                }
            }
        }
    });
}

pub(super) fn collect_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.to_path_buf());
            dirs.push(exe_dir.join("lib"));
            dirs.push(exe_dir.join("llvm").join("bin"));
            dirs.push(exe_dir.join("llvm").join("lib"));
            if let Some(parent) = exe_dir.parent() {
                dirs.push(parent.join("lib"));
                dirs.push(parent.join("llvm").join("bin"));
                dirs.push(parent.join("llvm").join("lib"));
                dirs.push(parent.join("share").join("zen").join("llvm").join("lib"));
            }
        }
    }
    if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
        dirs.push(llvm_dir.join("bin"));
        dirs.push(llvm_dir.join("lib"));
        dirs.push(llvm_dir);
    }
    if cfg!(windows) {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local_app).join("Zen").join("llvm").join("bin"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            dirs.push(PathBuf::from(profile).join(".zen").join("llvm").join("bin"));
        }
        dirs.push(PathBuf::from("C:/Program Files/LLVM/bin"));
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/opt/llvm/lib"));
        dirs.push(PathBuf::from("/usr/local/opt/llvm/lib"));
    }
    if let Ok(targets_dir) = crate::hz::registry::global_targets_dir() {
        if let Ok(entries) = fs::read_dir(&targets_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    dirs.push(p.join("bin"));
                    dirs.push(p.join("lib"));
                    dirs.push(p.join("llvm").join("bin"));
                    dirs.push(p.join("llvm").join("lib"));
                    dirs.push(p.join("bundle").join("lib"));
                }
            }
        }
    }
    dirs
}
