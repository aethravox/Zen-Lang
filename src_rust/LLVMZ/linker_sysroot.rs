use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::platform::TargetPlatform;

pub(super) fn sanitize_output_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "app_zen".to_string()
    } else {
        cleaned
    }
}

pub(super) fn apply_llvm_lib_env(cmd: &mut Command, tool_path: &str) {
    #[cfg(unix)]
    {
        let mut lib_dirs: Vec<PathBuf> = Vec::new();
        let tp = Path::new(tool_path);
        if let Some(bin_dir) = tp.parent() {
            if let Some(root_dir) = bin_dir.parent() {
                let cand = root_dir.join("lib");
                if cand.is_dir() {
                    lib_dirs.push(cand);
                }
            }
        }
        if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
            let cand = llvm_dir.join("lib");
            if cand.is_dir() && !lib_dirs.contains(&cand) {
                lib_dirs.push(cand);
            }
        }
        if lib_dirs.is_empty() {
            return;
        }
        let env_key = if cfg!(target_os = "macos") {
            "DYLD_LIBRARY_PATH"
        } else {
            "LD_LIBRARY_PATH"
        };
        if let Some(prev) = std::env::var_os(env_key) {
            for p in std::env::split_paths(&prev) {
                if !lib_dirs.contains(&p) {
                    lib_dirs.push(p);
                }
            }
        }
        if let Ok(joined) = std::env::join_paths(lib_dirs) {
            cmd.env(env_key, joined);
        }
    }
    #[cfg(windows)]
    {
        let tp = Path::new(tool_path);
        if let Some(bin_dir) = tp.parent() {
            let mut path_dirs = vec![bin_dir.to_path_buf()];
            if let Some(prev) = std::env::var_os("PATH") {
                for p in std::env::split_paths(&prev) {
                    if !path_dirs.contains(&p) {
                        path_dirs.push(p);
                    }
                }
            }
            if let Ok(joined) = std::env::join_paths(path_dirs) {
                cmd.env("PATH", joined);
            }
        }
    }
}

pub(super) fn find_tool(candidates: &[&str]) -> Option<String> {
    super::llvm_so::ensure_embedded_lld();
    let mut search_dirs: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            search_dirs.push(exe_dir.join("llvm").join("bin"));
            search_dirs.push(exe_dir.to_path_buf());
            if let Some(parent) = exe_dir.parent() {
                search_dirs.push(parent.join("llvm").join("bin"));
                search_dirs.push(parent.join("share").join("zen").join("llvm").join("bin"));
            }
        }
    }

    if let Ok(llvm_dir) = crate::hz::registry::global_llvm_dir() {
        search_dirs.push(llvm_dir.join("bin"));
    }

    if cfg!(windows) {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            search_dirs.push(PathBuf::from(local_app).join("Zen").join("llvm").join("bin"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            search_dirs.push(PathBuf::from(profile).join(".zen").join("llvm").join("bin"));
        }
        search_dirs.push(PathBuf::from("C:/Program Files/LLVM/bin"));
    } else if cfg!(target_os = "macos") {
        search_dirs.push(PathBuf::from("/opt/homebrew/opt/llvm/bin"));
        search_dirs.push(PathBuf::from("/opt/homebrew/opt/lld/bin"));
        search_dirs.push(PathBuf::from("/usr/local/opt/llvm/bin"));
    }

    if let Ok(targets_dir) = crate::hz::registry::global_targets_dir() {
        if let Ok(entries) = fs::read_dir(&targets_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    search_dirs.push(p.join("bin"));
                    search_dirs.push(p.join("llvm").join("bin"));
                    search_dirs.push(p.join("bundle").join("bin"));
                }
            }
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            search_dirs.push(dir);
        }
    }

    for dir in &search_dirs {
        for cand in candidates {
            let direct = dir.join(cand);
            if direct.is_file() {
                return Some(direct.to_string_lossy().into_owned());
            }
            if cfg!(windows) && !cand.ends_with(".exe") {
                let with_exe = dir.join(format!("{}.exe", cand));
                if with_exe.is_file() {
                    return Some(with_exe.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

pub(super) fn detect_macos_sdk_lib_dir(sysroot_dir: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        if let Ok(out) = Command::new("xcrun").arg("--show-sdk-path").output() {
            if out.status.success() {
                let sdk = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !sdk.is_empty() {
                    let lib_dir = PathBuf::from(sdk).join("usr").join("lib");
                    if lib_dir.is_dir() {
                        return lib_dir;
                    }
                }
            }
        }
    }
    sysroot_dir.to_path_buf()
}

pub(super) fn write_embedded_sysroot(
    sysroot_dir: &Path,
    target: TargetPlatform,
) -> Result<(), String> {
    let manifest = format!(
        "target={}\ntriple={}\nllvm=23\nruntime=no_std\n",
        target.name(),
        target.triple()
    );
    fs::write(sysroot_dir.join("sysroot.zenmeta"), manifest)
        .map_err(|e| format!("Error escribiendo sysroot stub: {}", e))?;

    if target == TargetPlatform::WindowsX64 {
        let k32_def = "LIBRARY KERNEL32.dll\nEXPORTS\nExitProcess\nGetStdHandle\nWriteFile\nReadFile\nVirtualAlloc\nVirtualFree\nCreateFileA\nCloseHandle\nGetFileAttributesA\nCreateDirectoryA\nDeleteFileA\nRemoveDirectoryA\nGetLastError\nFindFirstFileA\nFindNextFileA\nFindClose\nGetCommandLineA\nCreateProcessA\nWaitForSingleObject\nGetExitCodeProcess\nGetTickCount64\nGetEnvironmentVariableA\nSleep\nSwitchToThread\nCreateThread\nGetCurrentThreadId\n";
        let def_path = sysroot_dir.join("kernel32.def");
        let changed = fs::read_to_string(&def_path).map(|s| s != k32_def).unwrap_or(true);
        if changed {
            fs::write(&def_path, k32_def)
                .map_err(|e| format!("Error escribiendo kernel32.def: {}", e))?;
            let lib_path = sysroot_dir.join("kernel32.lib");
            if lib_path.exists() {
                let _ = fs::remove_file(&lib_path);
            }
        }
    } else if matches!(target, TargetPlatform::MacosArm64 | TargetPlatform::MacosX64) {
        let tbd = "--- !tapi-tbd\n\
tbd-version: 4\n\
targets: [ arm64-macos, x86_64-macos ]\n\
install-name: '/usr/lib/libSystem.B.dylib'\n\
exports:\n\
  - targets: [ arm64-macos, x86_64-macos ]\n\
    symbols: [ _malloc, _free, _exit, _read, _write, _fopen, _fread, _fwrite, _fclose, _access, _opendir, _readdir, _closedir, _mkdir, _unlink, _rmdir, _system, _getenv, _gettimeofday, __NSGetArgc, __NSGetArgv, _fflush ]\n\
...\n";
        let tbd_path = sysroot_dir.join("libSystem.tbd");
        fs::write(&tbd_path, tbd)
            .map_err(|e| format!("Error escribiendo libSystem.tbd: {}", e))?;
    }
    Ok(())
}
