// HZ — Herramientas internas de Zen:
// 1. CZL (Counter Zen Lines / Contador de Líneas de Zen)
// 2. MZ (Make Zen — manifiesto Make.mz / Zen.mz, Plataforma "..." y gestor de dependencias estilo Cargo con Zen.lock)
// 3. APK (Empaquetador nativo Android .apk + ZipAlign 4096B + Keystore + Firma v2)

pub mod apk;
mod czl;
mod deps;
pub mod manifest;
mod mz_parse;
pub mod registry;
mod workspace;

pub use czl::*;
pub(crate) use czl::collect_zen_files;
pub use deps::*;
pub(crate) use deps::sanitize_pkg_name;
pub use mz_parse::*;
pub use workspace::*;
