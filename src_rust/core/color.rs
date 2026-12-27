use std::env;
use std::io::IsTerminal;

fn env_disables_color() -> bool {
    if env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return true;
    }
    if matches!(env::var("CLICOLOR").ok().as_deref(), Some("0")) {
        return true;
    }
    matches!(env::var("TERM").ok().as_deref(), Some("dumb"))
}

fn env_forces_color() -> bool {
    env::var("CLICOLOR_FORCE")
        .ok()
        .is_some_and(|v| !v.is_empty() && v != "0")
        || env::var("FORCE_COLOR")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
}

pub fn stdout_color() -> bool {
    if env_disables_color() {
        return false;
    }
    if env_forces_color() {
        return true;
    }
    std::io::stdout().is_terminal()
}

pub fn stderr_color() -> bool {
    if env_disables_color() {
        return false;
    }
    if env_forces_color() {
        return true;
    }
    std::io::stderr().is_terminal()
}

pub fn red_bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1;31m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn amber_bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1;33m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn green_bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1;32m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn cyan_bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1;36m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn blue_bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1;34m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[1m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn dim(s: &str, color: bool) -> String {
    if color {
        format!("\x1b[2m{}\x1b[0m", s)
    } else {
        s.to_string()
    }
}

pub fn cargo_status(verb: &str, rest: &str, color: bool) -> String {
    let padded = format!("{:>12}", verb);
    format!("{} {}", green_bold(&padded, color), rest)
}

pub fn cargo_warn(msg: &str, color: bool) -> String {
    format!("{}: {}", amber_bold("advertencia", color), msg)
}

pub fn cargo_err(msg: &str, color: bool) -> String {
    if msg.contains('\x1b') {
        msg.to_string()
    } else {
        format!("{}: {}", red_bold("error", color), bold(msg, color))
    }
}

/// Convierte una ruta absoluta a relativa respecto al directorio actual (`cwd`).
/// Si no cuelga del `cwd`, devuelve la ruta normalizada sin `./` inicial.
pub fn relative_path(path: &str) -> String {
    let norm = path.replace('\\', "/");
    if let Ok(cwd) = env::current_dir() {
        let cwd_str = cwd.to_string_lossy().replace('\\', "/");
        let cwd_prefix = format!("{}/", cwd_str.trim_end_matches('/'));
        if let Some(rel) = norm.strip_prefix(&cwd_prefix) {
            return rel.to_string();
        }
        if norm == cwd_str.trim_end_matches('/') {
            return ".".to_string();
        }
    }
    norm.strip_prefix("./").unwrap_or(&norm).to_string()
}
