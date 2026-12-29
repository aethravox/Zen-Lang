use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn is_embeddable_llvm_lib_name(name: &str) -> bool {
    if cfg!(target_os = "windows") {
        let lower = name.to_ascii_lowercase();
        return lower == "llvm-c.dll"
            || (lower.starts_with("libllvm") && lower.ends_with(".dll"));
    }
    if !name.starts_with("libLLVM") {
        return false;
    }
    let rest = &name["libLLVM".len()..];
    if !(rest.starts_with('-') || rest.starts_with('.')) {
        return false;
    }
    name.contains(".so") || name.ends_with(".dylib")
}

fn llvm_lib_candidate_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &[
            "LLVM-C.dll",
            "libLLVM-23.dll",
            "libLLVM-22.dll",
            "libLLVM-21.dll",
            "libLLVM-20.dll",
            "libLLVM-19.dll",
            "libLLVM-18.dll",
            "libLLVM.dll",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "libLLVM-23.dylib",
            "libLLVM.23.dylib",
            "libLLVM-22.dylib",
            "libLLVM-21.dylib",
            "libLLVM-20.dylib",
            "libLLVM-19.dylib",
            "libLLVM-18.dylib",
            "libLLVM.dylib",
        ]
    } else {
        &[
            "libLLVM-23.so",
            "libLLVM.so.23.1",
            "libLLVM.so.23",
            "libLLVM-22.so",
            "libLLVM.so.22.1",
            "libLLVM.so.22",
            "libLLVM-21.so",
            "libLLVM.so.21.1",
            "libLLVM.so.21",
            "libLLVM-20.so",
            "libLLVM.so.20.1",
            "libLLVM.so.20",
            "libLLVM-19.so",
            "libLLVM.so.19.1",
            "libLLVM.so.19",
            "libLLVM-18.so",
            "libLLVM.so.18.1",
            "libLLVM.so.18",
            "libLLVM.so",
        ]
    }
}

fn lld_candidate_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &[
            "lld-23.exe",
            "ld.lld-23.exe",
            "lld-link-23.exe",
            "lld.exe",
            "ld.lld.exe",
            "lld-link.exe",
            "lld-23",
            "lld",
        ]
    } else {
        &[
            "lld-23",
            "ld.lld-23",
            "lld-22",
            "ld.lld-22",
            "lld-21",
            "ld.lld-21",
            "lld-20",
            "ld.lld-20",
            "lld-19",
            "ld.lld-19",
            "lld-18",
            "ld.lld-18",
            "lld",
            "ld.lld",
        ]
    }
}

fn query_llvm_config(flag: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for tool in [
        "llvm-config-23",
        "llvm-config-22",
        "llvm-config-21",
        "llvm-config-20",
        "llvm-config-19",
        "llvm-config-18",
        "llvm-config",
    ] {
        if let Ok(out) = Command::new(tool).arg(flag).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let p = PathBuf::from(trimmed);
                    if p.is_dir() && !dirs.contains(&p) {
                        dirs.push(p);
                    }
                }
            }
        }
    }
    dirs
}

fn push_dir_if_exists(dirs: &mut Vec<PathBuf>, p: PathBuf) {
    if p.is_dir() && !dirs.contains(&p) {
        dirs.push(p);
    }
}

fn system_lib_dirs() -> Vec<PathBuf> {
    let mut dirs = query_llvm_config("--libdir");
    if cfg!(target_os = "windows") {
        if let Ok(lad) = env::var("LOCALAPPDATA") {
            push_dir_if_exists(&mut dirs, PathBuf::from(&lad).join("Zen").join("llvm").join("bin"));
            push_dir_if_exists(&mut dirs, PathBuf::from(lad).join("Zen").join("llvm").join("lib"));
        }
        if let Ok(up) = env::var("USERPROFILE") {
            push_dir_if_exists(&mut dirs, PathBuf::from(&up).join(".zen").join("llvm").join("bin"));
            push_dir_if_exists(&mut dirs, PathBuf::from(&up).join(".zen").join("llvm").join("lib"));
        }
        for wd in ["C:/Program Files/LLVM/bin", "C:/Program Files/LLVM/lib"] {
            push_dir_if_exists(&mut dirs, PathBuf::from(wd));
        }
    }
    for static_dir in [
        "/usr/lib/llvm-23/lib",
        "/usr/lib/llvm-22/lib",
        "/usr/lib/llvm-21/lib",
        "/usr/lib/llvm-20/lib",
        "/usr/lib/llvm-19/lib",
        "/usr/lib/llvm-18/lib",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib64",
        "/usr/lib",
        "/opt/homebrew/opt/llvm/lib",
        "/opt/homebrew/opt/llvm@19/lib",
        "/opt/homebrew/opt/llvm@18/lib",
        "/usr/local/opt/llvm/lib",
    ] {
        push_dir_if_exists(&mut dirs, PathBuf::from(static_dir));
    }
    if let Ok(prefix) = env::var("PREFIX") {
        push_dir_if_exists(&mut dirs, PathBuf::from(prefix).join("lib"));
    }
    dirs
}

fn system_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = query_llvm_config("--bindir");
    if cfg!(target_os = "windows") {
        if let Ok(lad) = env::var("LOCALAPPDATA") {
            push_dir_if_exists(&mut dirs, PathBuf::from(lad).join("Zen").join("llvm").join("bin"));
        }
        if let Ok(up) = env::var("USERPROFILE") {
            push_dir_if_exists(&mut dirs, PathBuf::from(up).join(".zen").join("llvm").join("bin"));
        }
        push_dir_if_exists(&mut dirs, PathBuf::from("C:/Program Files/LLVM/bin"));
    }
    for static_dir in [
        "/usr/lib/llvm-23/bin",
        "/usr/lib/llvm-22/bin",
        "/usr/lib/llvm-21/bin",
        "/usr/lib/llvm-20/bin",
        "/usr/lib/llvm-19/bin",
        "/usr/lib/llvm-18/bin",
        "/opt/homebrew/opt/llvm/bin",
        "/opt/homebrew/opt/lld/bin",
        "/usr/local/opt/llvm/bin",
    ] {
        push_dir_if_exists(&mut dirs, PathBuf::from(static_dir));
    }
    if let Ok(prefix) = env::var("PREFIX") {
        push_dir_if_exists(&mut dirs, PathBuf::from(prefix).join("bin"));
    }
    if let Some(path_var) = env::var_os("PATH") {
        for p in env::split_paths(&path_var) {
            push_dir_if_exists(&mut dirs, p);
        }
    }
    dirs
}

fn find_llvm_so(manifest_dir: &Path) -> Option<(String, PathBuf)> {
    // 1. Variable explícita ZEN_EMBED_LLVM_SO
    if let Ok(explicit) = env::var("ZEN_EMBED_LLVM_SO") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                let display_name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("libLLVM.so")
                    .to_string();
                let canon = fs::canonicalize(&p).unwrap_or(p);
                return Some((display_name, canon));
            }
            println!(
                "cargo:warning=ZEN_EMBED_LLVM_SO apunta a un archivo inexistente: {}",
                p.display()
            );
        }
    }

    // 2. Carpeta local vendor/llvm/
    let vendor_dir = manifest_dir.join("vendor").join("llvm");
    if let Ok(entries) = fs::read_dir(&vendor_dir) {
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(is_embeddable_llvm_lib_name)
                        .unwrap_or(false)
            })
            .collect();
        found.sort();
        if let Some(p) = found.into_iter().next() {
            let display_name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("libLLVM.so")
                .to_string();
            let canon = fs::canonicalize(&p).unwrap_or(p);
            return Some((display_name, canon));
        }
    }

    // 3. Búsqueda automática en el sistema (llvm-config + /usr/lib/llvm-*/lib + /usr/lib*)
    let names = llvm_lib_candidate_names();
    for dir in system_lib_dirs() {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                return Some(((*name).to_string(), canon));
            }
        }
        // Fallback para sonames específicos como libLLVM.so.23.1.0 o libLLVM-23.1.so
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut matches: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(is_embeddable_llvm_lib_name)
                            .unwrap_or(false)
                })
                .collect();
            matches.sort();
            matches.reverse();
            if let Some(p) = matches.into_iter().next() {
                let display_name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("libLLVM.so")
                    .to_string();
                let canon = fs::canonicalize(&p).unwrap_or(p);
                return Some((display_name, canon));
            }
        }
    }

    None
}

fn find_lld(manifest_dir: &Path) -> Option<(String, PathBuf, bool)> {
    // 1. Variable explícita ZEN_EMBED_LLD
    if let Ok(explicit) = env::var("ZEN_EMBED_LLD") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                let name = canon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("lld")
                    .to_string();
                let is_multicall = name == "lld" || name.starts_with("lld-");
                return Some((name, canon, is_multicall));
            }
            println!(
                "cargo:warning=ZEN_EMBED_LLD apunta a un archivo inexistente: {}",
                p.display()
            );
        }
    }

    // 2. Carpeta local vendor/llvm/
    let vendor_dir = manifest_dir.join("vendor").join("llvm");
    let names = lld_candidate_names();
    if vendor_dir.is_dir() {
        for name in names {
            let p = vendor_dir.join(name);
            if p.is_file() {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                let real_name = canon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(name)
                    .to_string();
                let is_multicall = real_name == "lld" || real_name.starts_with("lld-");
                return Some((real_name, canon, is_multicall));
            }
        }
    }

    // 3. Búsqueda automática en el sistema (llvm-config --bindir + /usr/lib/llvm-*/bin + PATH)
    for dir in system_bin_dirs() {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                let real_name = canon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(name)
                    .to_string();
                let is_multicall = real_name == "lld" || real_name.starts_with("lld-");
                return Some((real_name, canon, is_multicall));
            }
        }
    }

    None
}

fn escape_rust_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn main() {
    println!("cargo:rerun-if-env-changed=ZEN_EMBED_LLVM_SO");
    println!("cargo:rerun-if-env-changed=ZEN_EMBED_LLD");
    println!("cargo:rerun-if-env-changed=ZEN_NO_EMBED_LLVM");
    println!("cargo:rerun-if-changed=vendor/llvm");

    let skip_embed = env::var("ZEN_NO_EMBED_LLVM")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR no definido"));
    let out_file = out_dir.join("embedded_llvm.rs");

    let mut code = String::new();

    if !skip_embed {
        if let Some((name, so_path)) = find_llvm_so(&manifest_dir) {
            let path_str = so_path.to_string_lossy().into_owned();
            println!("cargo:rerun-if-changed={}", path_str);
            println!(
                "cargo:warning=Zen: embebiendo LLVM ({}) como '{}'",
                path_str, name
            );
            code.push_str(&format!(
                "pub const EMBEDDED_LLVM_NAME: Option<&str> = Some(\"{}\");\n\
                 pub const EMBEDDED_LLVM_BYTES: &[u8] = include_bytes!(\"{}\");\n",
                escape_rust_str(&name),
                escape_rust_str(&path_str),
            ));
        } else {
            code.push_str(
                "pub const EMBEDDED_LLVM_NAME: Option<&str> = None;\n\
                 pub const EMBEDDED_LLVM_BYTES: &[u8] = &[];\n",
            );
        }

        if let Some((name, lld_path, is_multicall)) = find_lld(&manifest_dir) {
            let path_str = lld_path.to_string_lossy().into_owned();
            println!("cargo:rerun-if-changed={}", path_str);
            println!(
                "cargo:warning=Zen: embebiendo enlazador LLD ({}) como '{}' (multicall={})",
                path_str, name, is_multicall
            );
            code.push_str(&format!(
                "pub const EMBEDDED_LLD_NAME: Option<&str> = Some(\"{}\");\n\
                 pub const EMBEDDED_LLD_IS_MULTICALL: bool = {};\n\
                 pub const EMBEDDED_LLD_BYTES: &[u8] = include_bytes!(\"{}\");\n",
                escape_rust_str(&name),
                is_multicall,
                escape_rust_str(&path_str),
            ));
        } else {
            code.push_str(
                "pub const EMBEDDED_LLD_NAME: Option<&str> = None;\n\
                 pub const EMBEDDED_LLD_IS_MULTICALL: bool = false;\n\
                 pub const EMBEDDED_LLD_BYTES: &[u8] = &[];\n",
            );
        }
    } else {
        code.push_str(
            "pub const EMBEDDED_LLVM_NAME: Option<&str> = None;\n\
             pub const EMBEDDED_LLVM_BYTES: &[u8] = &[];\n\
             pub const EMBEDDED_LLD_NAME: Option<&str> = None;\n\
             pub const EMBEDDED_LLD_IS_MULTICALL: bool = false;\n\
             pub const EMBEDDED_LLD_BYTES: &[u8] = &[];\n",
        );
    }

    fs::write(&out_file, code).expect("No se pudo escribir embedded_llvm.rs");
}
