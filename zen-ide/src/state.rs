use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui;
use zen_lang::hz::apk::ApkBuildReport;
use zen_lang::hz::{find_manifest, parse_make_zen, MakeZenConfig};
use zen_lang::llvmz::{detect_jobs, TargetPlatform};
use zen_lang::vgz::Framebuffer;

use crate::highlight::scan_project_files;

pub(crate) fn detect_default_project_dir() -> PathBuf {
    let candidates = [
        PathBuf::from("Zen-Lang/examples"),
        PathBuf::from("examples"),
        PathBuf::from("."),
    ];
    for c in candidates {
        if c.is_dir() && (c.join("Main.zen").is_file() || c.join("Make.mz").is_file()) {
            return fs::canonicalize(&c).unwrap_or(c);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub(crate) fn find_std_root(project_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Zen-Lang/src"),
        PathBuf::from("src"),
        project_dir.join("../src"),
        project_dir.join("src"),
    ];
    for c in candidates {
        if c.is_dir() && c.join("3DZ").is_dir() {
            return Some(c);
        }
    }
    None
}

pub(crate) fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(13, 17, 23);
    visuals.window_fill = egui::Color32::from_rgb(17, 24, 39);
    visuals.extreme_bg_color = egui::Color32::from_rgb(9, 13, 20);
    visuals.selection.bg_fill = egui::Color32::from_rgb(16, 185, 129);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(5, 46, 22));
    ctx.set_visuals(visuals);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RightTab {
    VgzCanvas,
    LlvmIr,
    AndroidApk,
}

#[derive(Clone)]
pub(crate) struct TargetSelections {
    pub(crate) linux: bool,
    pub(crate) windows: bool,
    pub(crate) android: bool,
    pub(crate) macos: bool,
    pub(crate) wasm: bool,
}

impl Default for TargetSelections {
    fn default() -> Self {
        Self {
            linux: true,
            windows: false,
            android: false,
            macos: false,
            wasm: false,
        }
    }
}

impl TargetSelections {
    pub(crate) fn to_platforms(&self) -> Vec<TargetPlatform> {
        let mut out = Vec::new();
        if self.linux {
            out.push(TargetPlatform::LinuxX64);
        }
        if self.windows {
            out.push(TargetPlatform::WindowsX64);
        }
        if self.android {
            out.push(TargetPlatform::AndroidArm64);
            out.push(TargetPlatform::AndroidArm32);
            out.push(TargetPlatform::AndroidX64);
        }
        if self.macos {
            out.push(TargetPlatform::MacosArm64);
            out.push(TargetPlatform::MacosX64);
        }
        if self.wasm {
            out.push(TargetPlatform::Wasm32);
        }
        out
    }
}

pub(crate) struct OpenBuffer {
    pub(crate) path: PathBuf,
    pub(crate) rel_name: String,
    pub(crate) content: String,
    pub(crate) dirty: bool,
}

#[derive(Clone)]
pub(crate) struct LiveCheckStatus {
    pub(crate) file_rel: String,
    pub(crate) ok: bool,
    pub(crate) summary: String,
    pub(crate) error_line: Option<usize>,
    pub(crate) error_col: usize,
    pub(crate) error_len: usize,
    #[allow(dead_code)]
    pub(crate) error_message: Option<String>,
}

pub(crate) enum BgEvent {
    #[allow(dead_code)]
    Log(String),
    Compiled {
        logs: Vec<String>,
        ir_samples: Vec<(String, String)>,
        artifacts: Vec<(String, u64)>,
        apk_report: Option<ApkBuildReport>,
        err: Option<String>,
    },
}

pub(crate) struct ZenIdeApp {
    pub(crate) project_dir: PathBuf,
    pub(crate) project_path_input: String,
    pub(crate) entry_rel: String,
    pub(crate) files_in_project: Vec<(String, PathBuf)>,
    pub(crate) keystores_in_project: Vec<String>,
    pub(crate) manifest: Option<MakeZenConfig>,
    pub(crate) buffers: BTreeMap<String, OpenBuffer>,
    pub(crate) active_tab: Option<String>,

    pub(crate) new_file_name: String,
    pub(crate) new_project_name: String,
    pub(crate) new_dep_name: String,
    pub(crate) new_dep_spec: String,
    pub(crate) new_dep_is_git: bool,
    pub(crate) keystore_pass_input: String,

    pub(crate) targets: TargetSelections,
    pub(crate) right_tab: RightTab,
    pub(crate) console_lines: Vec<String>,

    pub(crate) vgz_fb: Option<Framebuffer>,
    pub(crate) vgz_texture: Option<egui::TextureHandle>,
    pub(crate) ir_samples: Vec<(String, String)>,
    pub(crate) selected_ir_idx: usize,
    pub(crate) artifacts: Vec<(String, u64)>,
    pub(crate) last_apk_report: Option<ApkBuildReport>,

    pub(crate) bg_rx: Option<Receiver<BgEvent>>,
    pub(crate) is_building: bool,

    pub(crate) live_check_enabled: bool,
    pub(crate) live_check: Option<LiveCheckStatus>,
    pub(crate) live_dirty_at: Option<Instant>,
    pub(crate) live_check_gen: u64,
    pub(crate) live_rx: Option<Receiver<(u64, LiveCheckStatus)>>,
    pub(crate) live_dep_cache: Option<(PathBuf, HashMap<String, PathBuf>)>,
}

impl ZenIdeApp {
    pub(crate) fn new(project_dir: PathBuf) -> Self {
        let mut app = Self {
            project_path_input: project_dir.display().to_string(),
            project_dir,
            entry_rel: "Main.zen".to_string(),
            files_in_project: Vec::new(),
            keystores_in_project: Vec::new(),
            manifest: None,
            buffers: BTreeMap::new(),
            active_tab: None,
            new_file_name: String::new(),
            new_project_name: String::new(),
            new_dep_name: String::new(),
            new_dep_spec: String::new(),
            new_dep_is_git: false,
            keystore_pass_input: String::new(),
            targets: TargetSelections::default(),
            right_tab: RightTab::VgzCanvas,
            console_lines: vec![
                "[Zen Studio] IDE nativo inicializado en egui (futura versión nativa en VGZ)."
                    .to_string(),
                format!(
                    "[LLVMZ] Backend LLVM 23 listo | Núcleos detectados: {}",
                    detect_jobs(None)
                ),
            ],
            vgz_fb: None,
            vgz_texture: None,
            ir_samples: Vec::new(),
            selected_ir_idx: 0,
            artifacts: Vec::new(),
            last_apk_report: None,
            bg_rx: None,
            is_building: false,
            live_check_enabled: true,
            live_check: None,
            live_dirty_at: None,
            live_check_gen: 0,
            live_rx: None,
            live_dep_cache: None,
        };
        app.reload_project_tree();
        app
    }

    pub(crate) fn schedule_live_check_now(&mut self) {
        if self.live_check_enabled {
            self.live_dirty_at = Some(Instant::now() - Duration::from_secs(1));
        }
    }

    pub(crate) fn schedule_live_check_debounced(&mut self) {
        if self.live_check_enabled {
            self.live_dirty_at = Some(Instant::now());
        }
    }

    pub(crate) fn log(&mut self, msg: impl Into<String>) {
        self.console_lines.push(msg.into());
        if self.console_lines.len() > 500 {
            let drain = self.console_lines.len() - 500;
            self.console_lines.drain(0..drain);
        }
    }

    pub(crate) fn reload_project_tree(&mut self) {
        self.files_in_project.clear();
        self.keystores_in_project.clear();
        let root = self.project_dir.clone();
        scan_project_files(
            &root,
            &root,
            &mut self.files_in_project,
            &mut self.keystores_in_project,
        );
        self.files_in_project.sort_by(|a, b| a.0.cmp(&b.0));
        self.keystores_in_project.sort();

        self.manifest = find_manifest(&self.project_dir).and_then(|p| parse_make_zen(&p).ok());

        if let Some((first_zen, _)) = self
            .files_in_project
            .iter()
            .find(|(rel, _)| rel == "Main.zen")
            .or_else(|| {
                self.files_in_project
                    .iter()
                    .find(|(rel, _)| rel.ends_with(".zen"))
            })
            .cloned()
        {
            self.entry_rel = first_zen.clone();
            if self.active_tab.is_none() {
                self.open_file(&first_zen);
            }
        }
    }

    pub(crate) fn open_file(&mut self, rel: &str) {
        if self.buffers.contains_key(rel) {
            self.active_tab = Some(rel.to_string());
            self.schedule_live_check_now();
            return;
        }
        if let Some((_, full)) = self.files_in_project.iter().find(|(r, _)| r == rel) {
            match fs::read_to_string(full) {
                Ok(content) => {
                    self.buffers.insert(
                        rel.to_string(),
                        OpenBuffer {
                            path: full.clone(),
                            rel_name: rel.to_string(),
                            content,
                            dirty: false,
                        },
                    );
                    self.active_tab = Some(rel.to_string());
                    self.schedule_live_check_now();
                }
                Err(e) => self.log(format!("[Error] No se pudo leer {}: {}", rel, e)),
            }
        }
    }

    pub(crate) fn save_all_dirty(&mut self) -> Result<usize, String> {
        let mut saved = 0usize;
        for buf in self.buffers.values_mut() {
            if buf.dirty {
                fs::write(&buf.path, &buf.content)
                    .map_err(|e| format!("Error guardando {}: {}", buf.rel_name, e))?;
                buf.dirty = false;
                saved += 1;
            }
        }
        Ok(saved)
    }
}
