#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetPlatform {
    LinuxX64,
    LinuxArm64,
    AndroidArm64,
    AndroidArm32,
    AndroidX64,
    WindowsX64,
    MacosArm64,
    MacosX64,
    Wasm32,
}

impl TargetPlatform {
    pub fn name(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 => "linux-x86_64",
            TargetPlatform::LinuxArm64 => "linux-arm64",
            TargetPlatform::AndroidArm64 => "android-arm64",
            TargetPlatform::AndroidArm32 => "android-arm32",
            TargetPlatform::AndroidX64 => "android-x86_64",
            TargetPlatform::WindowsX64 => "windows-x86_64",
            TargetPlatform::MacosArm64 => "macos-arm64",
            TargetPlatform::MacosX64 => "macos-x86_64",
            TargetPlatform::Wasm32 => "wasm32",
        }
    }

    pub fn triple(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 => "x86_64-unknown-linux-gnu",
            TargetPlatform::LinuxArm64 => "aarch64-unknown-linux-gnu",
            TargetPlatform::AndroidArm64 => "aarch64-linux-android",
            TargetPlatform::AndroidArm32 => "armv7a-linux-androideabi",
            TargetPlatform::AndroidX64 => "x86_64-linux-android",
            TargetPlatform::WindowsX64 => "x86_64-pc-windows-msvc",
            TargetPlatform::MacosArm64 => "aarch64-apple-darwin",
            TargetPlatform::MacosX64 => "x86_64-apple-darwin",
            TargetPlatform::Wasm32 => "wasm32-unknown-unknown",
        }
    }

    pub fn is_wasm(&self) -> bool {
        matches!(self, TargetPlatform::Wasm32)
    }

    pub fn android_abi(&self) -> Option<&'static str> {
        match self {
            TargetPlatform::AndroidArm64 => Some("arm64-v8a"),
            TargetPlatform::AndroidArm32 => Some("armeabi-v7a"),
            TargetPlatform::AndroidX64 => Some("x86_64"),
            _ => None,
        }
    }

    pub fn is_host_linux_x64(&self) -> bool {
        matches!(self, TargetPlatform::LinuxX64)
            && cfg!(all(target_os = "linux", target_arch = "x86_64"))
    }

    pub fn is_host_native(&self) -> bool {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::LinuxX64)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::LinuxArm64)
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::WindowsX64)
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::MacosArm64)
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            matches!(self, TargetPlatform::MacosX64)
        } else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
            matches!(self, TargetPlatform::AndroidArm64)
        } else {
            false
        }
    }

    pub fn host_default() -> Self {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            TargetPlatform::WindowsX64
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            TargetPlatform::MacosArm64
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            TargetPlatform::MacosX64
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            TargetPlatform::LinuxArm64
        } else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
            TargetPlatform::AndroidArm64
        } else {
            TargetPlatform::LinuxX64
        }
    }

    pub fn group_name(&self) -> &'static str {
        match self {
            TargetPlatform::LinuxX64 | TargetPlatform::LinuxArm64 => "linux",
            TargetPlatform::AndroidArm64
            | TargetPlatform::AndroidArm32
            | TargetPlatform::AndroidX64 => "android",
            TargetPlatform::WindowsX64 => "windows",
            TargetPlatform::MacosArm64 | TargetPlatform::MacosX64 => "macos",
            TargetPlatform::Wasm32 => "wasm",
        }
    }

    pub fn needs_pic(&self) -> bool {
        matches!(
            self,
            TargetPlatform::LinuxArm64
                | TargetPlatform::AndroidArm64
                | TargetPlatform::AndroidArm32
                | TargetPlatform::AndroidX64
                | TargetPlatform::MacosArm64
                | TargetPlatform::MacosX64
        )
    }

    pub fn parse_list(items: &[String]) -> Vec<Self> {
        let mut out = Vec::new();
        for raw in items {
            let norm = raw.trim().to_lowercase().replace([' ', '-', '_'], "");
            match norm.as_str() {
                "linux" | "linuxx8664" | "linuxx64" | "linux64" => {
                    out.push(TargetPlatform::LinuxX64)
                }
                "linuxarm64" => out.push(TargetPlatform::LinuxArm64),
                "android" => {
                    out.push(TargetPlatform::AndroidArm64);
                    out.push(TargetPlatform::AndroidArm32);
                    out.push(TargetPlatform::AndroidX64);
                }
                "android64" | "androidarm64" | "arm64android" => {
                    out.push(TargetPlatform::AndroidArm64)
                }
                "android32" | "androidarm32" | "armv7" => out.push(TargetPlatform::AndroidArm32),
                "android8664" | "androidx8664" | "androidx64" => {
                    out.push(TargetPlatform::AndroidX64)
                }
                "windows" | "win" | "windowsx64" | "windowsx8664" | "windows64" | "win64" => {
                    out.push(TargetPlatform::WindowsX64)
                }
                "macos" | "mac" | "darwin" => {
                    out.push(TargetPlatform::MacosArm64);
                    out.push(TargetPlatform::MacosX64);
                }
                "macosarm64" | "applearm64" => out.push(TargetPlatform::MacosArm64),
                "macosx64" | "macosx8664" | "macos64" => out.push(TargetPlatform::MacosX64),
                "wasm" | "wasm32" | "webassembly" => out.push(TargetPlatform::Wasm32),
                "all" | "todas" | "todos" => {
                    return vec![
                        TargetPlatform::LinuxX64,
                        TargetPlatform::AndroidArm64,
                        TargetPlatform::AndroidArm32,
                        TargetPlatform::AndroidX64,
                        TargetPlatform::WindowsX64,
                        TargetPlatform::MacosArm64,
                        TargetPlatform::MacosX64,
                        TargetPlatform::Wasm32,
                    ];
                }
                _ => {}
            }
        }
        if out.is_empty() {
            out.push(TargetPlatform::host_default());
        }
        let mut dedup = Vec::new();
        for t in out {
            if !dedup.contains(&t) {
                dedup.push(t);
            }
        }
        dedup
    }
}

#[derive(Debug, Clone)]
pub struct ModuleBuildStatus {
    pub module_name: String,
    pub source_path: String,
    pub ir_path: String,
    pub obj_path: String,
    pub cached: bool,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct TargetBuildResult {
    pub target: TargetPlatform,
    pub output_artifact: String,
    pub artifact_kind: String,
    pub is_executable: bool,
    pub modules: Vec<ModuleBuildStatus>,
    pub jobs_used: usize,
    pub total_ms: u128,
    pub llvm_version: String,
}
