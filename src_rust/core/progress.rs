use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::color::{bold, cyan_bold, dim, green_bold, stdout_color};

struct ProgressInner {
    label: String,
    version: String,
    status: String,
    total: usize,
    done: usize,
    cached: usize,
    workers: Vec<Option<String>>,
    rendered_lines: usize,
    is_tty: bool,
    color: bool,
    started_at: Instant,
    finished: bool,
}

#[derive(Clone)]
pub struct BuildProgress {
    inner: Arc<Mutex<ProgressInner>>,
}

fn shorten_path(path: &str, max_len: usize) -> String {
    let normalized = path.replace('\\', "/");
    let clean = normalized
        .rsplit_once("/src/")
        .map(|(_, rest)| rest.to_string())
        .or_else(|| {
            normalized
                .rsplit_once("/libs/")
                .map(|(_, rest)| format!("libs/{}", rest))
        })
        .unwrap_or_else(|| {
            normalized
                .strip_prefix("./")
                .unwrap_or(&normalized)
                .to_string()
        });
    let char_count = clean.chars().count();
    if char_count <= max_len {
        return clean;
    }
    let tail: String = clean
        .chars()
        .skip(char_count.saturating_sub(max_len.saturating_sub(3)))
        .collect();
    format!("...{}", tail)
}

fn render_bar(done: usize, total: usize, width: usize) -> (String, usize) {
    let safe_total = total.max(1);
    let clamped = done.min(safe_total);
    let pct = (clamped * 100) / safe_total;
    let filled = (clamped * width) / safe_total;
    let empty = width.saturating_sub(filled);
    let bar = format!("{}{}", "█".repeat(filled), "░".repeat(empty));
    (bar, pct)
}

impl BuildProgress {
    pub fn new(label: &str, version: &str, total: usize, worker_slots: usize) -> Self {
        let color = stdout_color();
        let is_tty = color;
        let slots = worker_slots.max(1);
        let prog = Self {
            inner: Arc::new(Mutex::new(ProgressInner {
                label: label.to_string(),
                version: version.to_string(),
                status: "Preparando compilación...".to_string(),
                total: total.max(1),
                done: 0,
                cached: 0,
                workers: vec![None; slots],
                rendered_lines: 0,
                is_tty,
                color,
                started_at: Instant::now(),
                finished: false,
            })),
        };
        {
            let mut st = prog.inner.lock().unwrap();
            let header = if st.version.is_empty() {
                bold(&st.label, st.color)
            } else {
                format!("{} v{}", bold(&st.label, st.color), st.version)
            };
            let mut out = io::stdout();
            let _ = writeln!(out, "{} {}", green_bold("  Compilando", st.color), header);
            let _ = out.flush();
            if st.is_tty {
                Self::draw_locked(&mut st);
            }
        }
        prog
    }

    pub fn set_worker(&self, slot: usize, file_path: &str) {
        let mut st = self.inner.lock().unwrap();
        if st.finished {
            return;
        }
        if slot >= st.workers.len() {
            st.workers.resize(slot + 1, None);
        }
        let short = shorten_path(file_path, 68);
        st.workers[slot] = Some(short.clone());
        st.status = format!("Compilando {}", short);
        if st.is_tty {
            Self::draw_locked(&mut st);
        }
    }

    pub fn finish_worker(&self, slot: usize, cached: bool) {
        let mut st = self.inner.lock().unwrap();
        if st.finished {
            return;
        }
        if slot < st.workers.len() {
            st.workers[slot] = None;
        }
        st.done = (st.done + 1).min(st.total);
        if cached {
            st.cached += 1;
        }
        let active = st.workers.iter().filter(|w| w.is_some()).count();
        if active > 0 {
            st.status = format!("Compilando en paralelo ({} hilo(s) activos)", active);
        } else if st.done >= st.total {
            st.status = "Enlazando binario...".to_string();
        }
        if st.is_tty {
            Self::draw_locked(&mut st);
        }
    }

    pub fn set_status(&self, msg: &str) {
        let mut st = self.inner.lock().unwrap();
        if st.finished {
            return;
        }
        st.status = msg.to_string();
        if st.is_tty {
            Self::draw_locked(&mut st);
        }
    }

    pub fn finish(&self, detail: &str) {
        let mut st = self.inner.lock().unwrap();
        if st.finished {
            return;
        }
        st.finished = true;
        let secs = st.started_at.elapsed().as_secs_f64();
        let mut out = io::stdout();
        if st.is_tty && st.rendered_lines > 0 {
            let _ = write!(out, "\x1b[{}A", st.rendered_lines);
            for _ in 0..st.rendered_lines {
                let _ = writeln!(out, "\r\x1b[2K");
            }
            let _ = write!(out, "\x1b[{}A", st.rendered_lines);
            st.rendered_lines = 0;
        }
        let compiled = st.done.saturating_sub(st.cached);
        let stats = if st.cached == st.total {
            format!("sin cambios · {:.2}s", secs)
        } else {
            format!(
                "{} compilado(s), {} en caché · {:.2}s",
                compiled, st.cached, secs
            )
        };
        let target_note = if detail.is_empty() {
            String::new()
        } else {
            format!(" -> {}", detail)
        };
        let _ = writeln!(
            out,
            "{} {}{}{} {}",
            green_bold("       Listo", st.color),
            bold(&st.label, st.color),
            if st.version.is_empty() {
                String::new()
            } else {
                format!(" v{}", st.version)
            },
            target_note,
            dim(&format!("({})", stats), st.color)
        );
        let _ = out.flush();
    }

    fn draw_locked(st: &mut ProgressInner) {
        let mut out = io::stdout();
        if st.rendered_lines > 0 {
            let _ = write!(out, "\x1b[{}A", st.rendered_lines);
        }

        let mut lines_written = 0usize;
        let active_slots: Vec<(usize, &String)> = st
            .workers
            .iter()
            .enumerate()
            .filter_map(|(idx, val)| val.as_ref().map(|name| (idx, name)))
            .collect();

        // Worker lines above the progress bar: H1, H2, ...
        if !active_slots.is_empty() {
            for (slot_idx, file_name) in &active_slots {
                let tag = format!("H{}", slot_idx + 1);
                let _ = writeln!(
                    out,
                    "\r\x1b[2K    {} {}",
                    cyan_bold(&format!("{}:", tag), st.color),
                    file_name
                );
                lines_written += 1;
            }
        }

        // Status line + progress bar below the worker lines
        let (bar, pct) = render_bar(st.done, st.total, 28);
        let _ = writeln!(
            out,
            "\r\x1b[2K  {} {}",
            dim("Estado:", st.color),
            st.status
        );
        lines_written += 1;
        let _ = writeln!(
            out,
            "\r\x1b[2K  [{}] {:>3}% ({}/{})",
            green_bold(&bar, st.color),
            pct,
            st.done,
            st.total
        );
        lines_written += 1;

        // Clear leftover lines if active worker count shrank
        if st.rendered_lines > lines_written {
            let extra = st.rendered_lines - lines_written;
            for _ in 0..extra {
                let _ = writeln!(out, "\r\x1b[2K");
            }
            let _ = write!(out, "\x1b[{}A", extra);
        }

        st.rendered_lines = lines_written;
        let _ = out.flush();
    }
}
