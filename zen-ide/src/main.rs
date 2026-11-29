use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui;
use zen_lang::hz::apk::{build_android_apk_with_manifest, ApkBuildReport};
use zen_lang::hz::manifest::{emit_platform_manifest, load_or_create_app_manifest};
use zen_lang::hz::{
    add_dependency_to_manifest, find_manifest, parse_make_zen, resolve_project_dependencies,
    scaffold_new_project, DependencySource, MakeZenConfig,
};
use zen_lang::llvmz::{compile_target, detect_jobs, TargetPlatform};
use zen_lang::load_project_with_deps;
use zen_lang::vgz::Framebuffer;
use zen_lang::vmz::execute_programs;

fn main() -> eframe::Result {
    let initial_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(detect_default_project_dir);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Zen Studio — IDE Nativo (egui -> VGZ)")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Zen Studio",
        options,
        Box::new(move |cc| {
            configure_theme(&cc.egui_ctx);
            Ok(Box::new(ZenIdeApp::new(initial_dir)))
        }),
    )
}

fn detect_default_project_dir() -> PathBuf {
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

fn find_std_root(project_dir: &Path) -> Option<PathBuf> {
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

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(13, 17, 23);
    visuals.window_fill = egui::Color32::from_rgb(17, 24, 39);
    visuals.extreme_bg_color = egui::Color32::from_rgb(9, 13, 20);
    visuals.selection.bg_fill = egui::Color32::from_rgb(16, 185, 129);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(5, 46, 22));
    ctx.set_visuals(visuals);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab {
    VgzCanvas,
    LlvmIr,
    AndroidApk,
}

#[derive(Clone)]
struct TargetSelections {
    linux: bool,
    windows: bool,
    android: bool,
    macos: bool,
    wasm: bool,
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
    fn to_platforms(&self) -> Vec<TargetPlatform> {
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

struct OpenBuffer {
    path: PathBuf,
    rel_name: String,
    content: String,
    dirty: bool,
}

enum BgEvent {
    Log(String),
    Compiled {
        logs: Vec<String>,
        ir_samples: Vec<(String, String)>,
        artifacts: Vec<(String, u64)>,
        apk_report: Option<ApkBuildReport>,
        err: Option<String>,
    },
}

struct ZenIdeApp {
    project_dir: PathBuf,
    project_path_input: String,
    entry_rel: String,
    files_in_project: Vec<(String, PathBuf)>,
    keystores_in_project: Vec<String>,
    manifest: Option<MakeZenConfig>,
    buffers: BTreeMap<String, OpenBuffer>,
    active_tab: Option<String>,

    new_file_name: String,
    new_project_name: String,
    new_dep_name: String,
    new_dep_spec: String,
    new_dep_is_git: bool,
    keystore_pass_input: String,

    targets: TargetSelections,
    right_tab: RightTab,
    console_lines: Vec<String>,

    vgz_fb: Option<Framebuffer>,
    vgz_texture: Option<egui::TextureHandle>,
    ir_samples: Vec<(String, String)>,
    selected_ir_idx: usize,
    artifacts: Vec<(String, u64)>,
    last_apk_report: Option<ApkBuildReport>,

    bg_rx: Option<Receiver<BgEvent>>,
    is_building: bool,
}

impl ZenIdeApp {
    fn new(project_dir: PathBuf) -> Self {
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
        };
        app.reload_project_tree();
        app
    }

    fn log(&mut self, msg: impl Into<String>) {
        self.console_lines.push(msg.into());
        if self.console_lines.len() > 500 {
            let drain = self.console_lines.len() - 500;
            self.console_lines.drain(0..drain);
        }
    }

    fn reload_project_tree(&mut self) {
        self.files_in_project.clear();
        self.keystores_in_project.clear();
        let root = self.project_dir.clone();
        scan_project_files(&root, &root, &mut self.files_in_project, &mut self.keystores_in_project);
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

    fn open_file(&mut self, rel: &str) {
        if self.buffers.contains_key(rel) {
            self.active_tab = Some(rel.to_string());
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
                }
                Err(e) => self.log(format!("[Error] No se pudo leer {}: {}", rel, e)),
            }
        }
    }

    fn save_all_dirty(&mut self) -> Result<usize, String> {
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

    fn run_vmz(&mut self, ctx: &egui::Context) {
        if let Err(e) = self.save_all_dirty() {
            self.log(format!("[Error] {}", e));
            return;
        }
        let entry_path = self.project_dir.join(&self.entry_rel);
        let zentarget = self.project_dir.join("zentarget");
        let dep_roots: HashMap<String, PathBuf> = match resolve_project_dependencies(
            &self.project_dir,
            &zentarget,
            false,
        ) {
            Ok(pkgs) => pkgs.into_iter().map(|p| (p.name, p.root_dir)).collect(),
            Err(e) => {
                self.log(format!("[HZ Error] {}", e));
                return;
            }
        };

        let std_root = find_std_root(&self.project_dir);
        let project = match load_project_with_deps(&entry_path, std_root.as_deref(), &dep_roots) {
            Ok(p) => p,
            Err(e) => {
                self.log(format!("[Error de análisis]\n{}", e));
                return;
            }
        };

        self.log(format!(
            "[VMZ] Ejecutando '{}' ({} módulos)...",
            self.entry_rel,
            project.programs.len()
        ));
        match execute_programs(&project.programs) {
            Ok(res) => {
                for line in &res.stdout {
                    self.log(format!("  {}", line));
                }
                self.log(format!(
                    "[VMZ] Finalizado | retorno={} | pasos={} | allocs={} | frees={} | fugas={}",
                    res.exit_val.display_str(),
                    res.steps,
                    res.manual_allocs,
                    res.manual_frees,
                    res.leaks_detected
                ));
                if let Some(fb) = res.framebuffer {
                    let img = egui::ColorImage::from_rgb([fb.width, fb.height], &fb.rgb);
                    self.vgz_texture = Some(ctx.load_texture(
                        "vgz_live_canvas",
                        img,
                        egui::TextureOptions::NEAREST,
                    ));
                    self.vgz_fb = Some(fb);
                    self.right_tab = RightTab::VgzCanvas;
                }
            }
            Err(diag) => {
                self.log(format!(
                    "[VMZ Error] {}",
                    project.source_map.format_diagnostic(&diag)
                ));
            }
        }
    }

    fn start_compile(&mut self, force_apk: bool) {
        if self.is_building {
            return;
        }
        if let Err(e) = self.save_all_dirty() {
            self.log(format!("[Error] {}", e));
            return;
        }

        let mut platforms = self.targets.to_platforms();
        if force_apk
            && !platforms
                .iter()
                .any(|p| p.android_abi().is_some())
        {
            platforms.push(TargetPlatform::AndroidArm64);
            platforms.push(TargetPlatform::AndroidArm32);
            platforms.push(TargetPlatform::AndroidX64);
        }
        if platforms.is_empty() {
            platforms.push(TargetPlatform::LinuxX64);
        }

        let project_dir = self.project_dir.clone();
        let entry_path = project_dir.join(&self.entry_rel);
        let std_root = find_std_root(&project_dir);
        let manifest = self.manifest.clone();
        let ks_pass = if self.keystore_pass_input.trim().is_empty() {
            None
        } else {
            Some(self.keystore_pass_input.clone())
        };

        let (tx, rx) = mpsc::channel();
        self.bg_rx = Some(rx);
        self.is_building = true;
        self.log(format!(
            "[LLVMZ] Compilando '{}' para {} target(s)...",
            self.entry_rel,
            platforms.len()
        ));

        thread::spawn(move || {
            let mut logs = Vec::new();
            let mut ir_samples = Vec::new();
            let mut artifacts = Vec::new();
            let mut apk_report = None;
            let mut err = None;

            let zentarget = project_dir.join("zentarget");
            let dep_roots: HashMap<String, PathBuf> = match resolve_project_dependencies(
                &project_dir,
                &zentarget,
                false,
            ) {
                Ok(pkgs) => pkgs.into_iter().map(|p| (p.name, p.root_dir)).collect(),
                Err(e) => {
                    let _ = tx.send(BgEvent::Compiled {
                        logs,
                        ir_samples,
                        artifacts,
                        apk_report,
                        err: Some(e),
                    });
                    return;
                }
            };

            let project = match load_project_with_deps(&entry_path, std_root.as_deref(), &dep_roots)
            {
                Ok(p) => p,
                Err(e) => {
                    let _ = tx.send(BgEvent::Compiled {
                        logs,
                        ir_samples,
                        artifacts,
                        apk_report,
                        err: Some(e),
                    });
                    return;
                }
            };

            let fallback_name = manifest
                .as_ref()
                .map(|m| m.name.as_str())
                .or_else(|| entry_path.file_stem().and_then(|s| s.to_str()))
                .unwrap_or("zen_app");
            let app_manifest = match load_or_create_app_manifest(&project_dir, fallback_name, true) {
                Ok(m) => {
                    let origin = if m.auto_created { "creado por defecto" } else { "leído" };
                    logs.push(format!(
                        "[HZ · Manifest] {} ({}) | App: \"{}\" ({}) | Permisos: {}",
                        m.source_path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "Manifest.zm".to_string()),
                        origin,
                        m.name,
                        m.package_id,
                        m.permissions.len()
                    ));
                    m
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::Compiled {
                        logs,
                        ir_samples,
                        artifacts,
                        apk_report,
                        err: Some(e),
                    });
                    return;
                }
            };

            let mut android_abis: Vec<(&'static str, PathBuf)> = Vec::new();
            for target in platforms {
                match compile_target(
                    &project.programs,
                    &project.checked_map,
                    &entry_path,
                    &zentarget,
                    target,
                    None,
                    false,
                ) {
                    Ok(res) => {
                        logs.push(format!(
                            "[LLVMZ] {} ({}) | -j{} | {} ms => {}",
                            res.target.name(),
                            res.target.triple(),
                            res.jobs_used,
                            res.total_ms,
                            res.output_artifact
                        ));
                        for m in &res.modules {
                            if let Ok(ir_txt) = fs::read_to_string(&m.ir_path) {
                                ir_samples.push((
                                    format!("{} / {}", res.target.name(), m.ir_path),
                                    ir_txt,
                                ));
                            }
                        }
                        if target.android_abi().is_none() {
                            let target_dir = zentarget.join(target.name());
                            if let Some(mpath) =
                                emit_platform_manifest(target.name(), &target_dir, &app_manifest)
                            {
                                logs.push(format!("[HZ · Manifest] => {}", mpath.display()));
                            }
                        }
                        if let Some(abi) = target.android_abi() {
                            android_abis.push((abi, PathBuf::from(&res.output_artifact)));
                        }
                    }
                    Err(e) => {
                        err = Some(e);
                        break;
                    }
                }
            }

            if err.is_none() && !android_abis.is_empty() {
                let explicit_ks = manifest
                    .as_ref()
                    .and_then(|m| m.keystore.as_ref().map(PathBuf::from));
                let pass_final = ks_pass.or_else(|| manifest.as_ref().and_then(|m| m.keystore_pass.clone()));

                match build_android_apk_with_manifest(
                    &project_dir,
                    &zentarget,
                    &app_manifest,
                    &android_abis,
                    explicit_ks.as_deref(),
                    pass_final.as_deref(),
                ) {
                    Ok(rep) => {
                        logs.push(format!(
                            "[HZ · APK] {} ({} bytes) | ABIs: {} | ZipAlign: 16KB | Firma: APK v2",
                            rep.apk_path.display(),
                            rep.apk_size,
                            rep.abis.join(", ")
                        ));
                        logs.push(format!(
                            "[Keystore] {} | SHA-256: {}",
                            rep.keystore_path.display(),
                            rep.keystore_fingerprint
                        ));
                        apk_report = Some(rep);
                    }
                    Err(e) => {
                        err = Some(e);
                    }
                }
            }

            collect_zentarget_artifacts(&zentarget, &zentarget, &mut artifacts);
            artifacts.sort_by(|a, b| a.0.cmp(&b.0));

            let _ = tx.send(BgEvent::Compiled {
                logs,
                ir_samples,
                artifacts,
                apk_report,
                err,
            });
        });
    }

    fn poll_background(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = &self.bg_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        let mut finished = false;
        for ev in events {
            match ev {
                BgEvent::Log(msg) => self.log(msg),
                BgEvent::Compiled {
                    logs,
                    ir_samples,
                    artifacts,
                    apk_report,
                    err,
                } => {
                    for l in logs {
                        self.log(l);
                    }
                    if let Some(e) = err {
                        self.log(format!("[Error de compilación]\n{}", e));
                    }
                    if !ir_samples.is_empty() {
                        self.ir_samples = ir_samples;
                        self.selected_ir_idx = 0;
                    }
                    self.artifacts = artifacts;
                    if let Some(rep) = apk_report {
                        self.last_apk_report = Some(rep);
                        self.right_tab = RightTab::AndroidApk;
                    } else if self.right_tab == RightTab::VgzCanvas && self.vgz_fb.is_none() {
                        self.right_tab = RightTab::LlvmIr;
                    }
                    finished = true;
                }
            }
        }
        if finished {
            self.bg_rx = None;
            self.is_building = false;
            self.reload_project_tree();
        }
    }
}

impl eframe::App for ZenIdeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_background();
        let ctx = ui.ctx().clone();

        if self.is_building {
            ctx.request_repaint();
        }

        // Ctrl+S shortcut
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            match self.save_all_dirty() {
                Ok(n) if n > 0 => self.log(format!("[IDE] {} archivo(s) guardado(s).", n)),
                Ok(_) => {}
                Err(e) => self.log(format!("[Error] {}", e)),
            }
        }

        // TOP TOOLBAR
        egui::Panel::top("zen_top_bar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(16, 185, 129),
                    egui::RichText::new("ZEN STUDIO").strong().size(16.0),
                );
                ui.label(
                    egui::RichText::new("v0.1 · egui (próximo: VGZ nativo)")
                        .weak()
                        .size(11.5),
                );
                ui.separator();

                ui.label("Proyecto:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.project_path_input).desired_width(220.0),
                );
                if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    || ui.button("Abrir").clicked()
                {
                    let p = PathBuf::from(self.project_path_input.trim());
                    if p.is_dir() {
                        self.project_dir = fs::canonicalize(&p).unwrap_or(p);
                        self.buffers.clear();
                        self.active_tab = None;
                        self.reload_project_tree();
                        self.log(format!(
                            "[IDE] Proyecto cargado: {}",
                            self.project_dir.display()
                        ));
                    } else {
                        self.log(format!("[Error] Carpeta no válida: {}", p.display()));
                    }
                }

                if ui.button("Guardar (Ctrl+S)").clicked() {
                    match self.save_all_dirty() {
                        Ok(n) => self.log(format!("[IDE] {} archivo(s) guardado(s).", n)),
                        Err(e) => self.log(format!("[Error] {}", e)),
                    }
                }

                ui.separator();
                if ui
                    .add_enabled(
                        !self.is_building,
                        egui::Button::new("▶ Ejecutar VMZ")
                            .fill(egui::Color32::from_rgb(6, 95, 70)),
                    )
                    .clicked()
                {
                    self.run_vmz(&ctx);
                }

                ui.separator();
                ui.checkbox(&mut self.targets.linux, "Linux");
                ui.checkbox(&mut self.targets.windows, "Win .exe");
                ui.checkbox(&mut self.targets.android, "Android APK");
                ui.checkbox(&mut self.targets.macos, "macOS");
                ui.checkbox(&mut self.targets.wasm, "WASM");

                if ui
                    .add_enabled(!self.is_building, egui::Button::new("⚙ Compilar LLVM 23"))
                    .clicked()
                {
                    self.start_compile(false);
                }
                if ui
                    .add_enabled(!self.is_building, egui::Button::new("📦 Generar APK"))
                    .clicked()
                {
                    self.start_compile(true);
                }
                if self.is_building {
                    ui.spinner();
                }
            });
            ui.add_space(4.0);
        });

        // BOTTOM CONSOLE
        egui::Panel::bottom("zen_console")
            .resizable(true)
            .default_size(150.0)
            .min_size(90.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Consola Zen (VMZ / LLVMZ / HZ / APK)");
                    if ui.small_button("Limpiar").clicked() {
                        self.console_lines.clear();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.console_lines {
                            let color = if line.contains("Error") || line.contains("conflicto") {
                                egui::Color32::from_rgb(248, 113, 113)
                            } else if line.contains("[HZ") || line.contains("[Keystore]") {
                                egui::Color32::from_rgb(96, 165, 250)
                            } else if line.contains("[LLVMZ]") || line.contains("[VMZ]") {
                                egui::Color32::from_rgb(52, 211, 153)
                            } else {
                                egui::Color32::from_rgb(209, 213, 219)
                            };
                            ui.colored_label(color, egui::RichText::new(line).monospace().size(12.0));
                        }
                    });
            });

        // LEFT SIDEBAR: Files + HZ + Keystore
        egui::Panel::left("zen_explorer")
            .resizable(true)
            .default_size(250.0)
            .min_size(200.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.heading("Archivos");
                    let files = self.files_in_project.clone();
                    for (rel, _) in &files {
                        let is_selected = self.active_tab.as_deref() == Some(rel.as_str());
                        let is_entry = self.entry_rel == *rel;
                        let dirty_mark = self
                            .buffers
                            .get(rel)
                            .map(|b| if b.dirty { " *" } else { "" })
                            .unwrap_or("");
                        let label = if is_entry {
                            format!("● {}{}", rel, dirty_mark)
                        } else {
                            format!("  {}{}", rel, dirty_mark)
                        };
                        if ui.selectable_label(is_selected, label).clicked() {
                            self.open_file(rel);
                            if rel.ends_with(".zen") {
                                self.entry_rel = rel.clone();
                            }
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_file_name)
                                .hint_text("Modulo.zen")
                                .desired_width(130.0),
                        );
                        if ui.button("+ Crear").clicked() {
                            let mut name = self.new_file_name.trim().to_string();
                            if !name.is_empty() {
                                if !name.ends_with(".zen") && !name.ends_with(".mz") {
                                    name.push_str(".zen");
                                }
                                let target = self.project_dir.join(&name);
                                if !target.exists() {
                                    let _ = fs::write(
                                        &target,
                                        "Lenguaje \"español\"\n\nfuncion saludar() -> entero:\n    imprimir \"Hola desde módulo nuevo\"\n    retornar 0\n",
                                    );
                                    self.new_file_name.clear();
                                    self.reload_project_tree();
                                    self.open_file(&name);
                                }
                            }
                        }
                    });

                    ui.separator();
                    ui.strong("Nuevo proyecto Zen");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_project_name)
                                .hint_text("mi_app")
                                .desired_width(130.0),
                        );
                        if ui.button("Crear").clicked() {
                            let name = self.new_project_name.trim().to_string();
                            if !name.is_empty() {
                                let dest = self.project_dir.join(&name);
                                match scaffold_new_project(&dest, &name) {
                                    Ok(()) => {
                                        self.project_dir = fs::canonicalize(&dest).unwrap_or(dest);
                                        self.project_path_input =
                                            self.project_dir.display().to_string();
                                        self.buffers.clear();
                                        self.active_tab = None;
                                        self.new_project_name.clear();
                                        self.reload_project_tree();
                                        self.log(format!(
                                            "[HZ] Proyecto creado en {}",
                                            self.project_dir.display()
                                        ));
                                    }
                                    Err(e) => self.log(format!("[HZ Error] {}", e)),
                                }
                            }
                        }
                    });

                    ui.separator();
                    ui.strong("Dependencias HZ (Make.mz)");
                    if let Some(cfg) = &self.manifest {
                        if cfg.dependencies.is_empty() {
                            ui.label(egui::RichText::new("(sin dependencias)").weak());
                        } else {
                            for d in &cfg.dependencies {
                                let kind_txt = match &d.source {
                                    DependencySource::Path(p) => format!("ruta: {}", p),
                                    DependencySource::Git { url, git_ref } => match git_ref {
                                        Some(r) => format!("git: {} @ {}", url, r),
                                        None => format!("git: {}", url),
                                    },
                                    DependencySource::Registry { version } => {
                                        format!("registro: v{}", version)
                                    }
                                };
                                ui.label(format!("• {} ({})", d.name, kind_txt));
                            }
                        }
                    } else {
                        ui.label(egui::RichText::new("Sin Make.mz en este proyecto").weak());
                    }

                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_dep_name)
                            .hint_text("nombre_dep")
                            .desired_width(210.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_dep_spec)
                            .hint_text("../ruta o https://...git")
                            .desired_width(210.0),
                    );
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.new_dep_is_git, "Git");
                        if ui.button("+ Agregar dep").clicked() {
                            let n = self.new_dep_name.trim().to_string();
                            let s = self.new_dep_spec.trim().to_string();
                            if !n.is_empty() && !s.is_empty() {
                                match add_dependency_to_manifest(&self.project_dir, &n, &s, None) {
                                    Ok(p) => {
                                        self.log(format!(
                                            "[HZ] Dependencia '{}' agregada a {}",
                                            n,
                                            p.display()
                                        ));
                                        self.new_dep_name.clear();
                                        self.new_dep_spec.clear();
                                        self.reload_project_tree();
                                    }
                                    Err(e) => self.log(format!("[HZ Error] {}", e)),
                                }
                            }
                        }
                    });
                    if ui.button("Instalar dependencias (HZ)").clicked() {
                        let zentarget = self.project_dir.join("zentarget");
                        match resolve_project_dependencies(&self.project_dir, &zentarget, true) {
                            Ok(res) => self.log(format!(
                                "[HZ] {} dependencia(s) instaladas en zentarget/deps/.",
                                res.len()
                            )),
                            Err(e) => self.log(format!("[HZ Error] {}", e)),
                        }
                    }

                    ui.separator();
                    ui.strong("Keystores Android detectados");
                    if self.keystores_in_project.is_empty() {
                        ui.label(
                            egui::RichText::new("Ninguno (se creará zen_debug.keystore al compilar APK)")
                                .weak()
                                .size(11.5),
                        );
                    } else {
                        for k in &self.keystores_in_project {
                            ui.label(format!("🔑 {}", k));
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.keystore_pass_input)
                            .password(true)
                            .hint_text("Contraseña keystore (opcional)")
                            .desired_width(210.0),
                    );
                });
            });

        // RIGHT PANEL: VGZ / LLVM IR / APK Inspector
        egui::Panel::right("zen_inspector")
            .resizable(true)
            .default_size(360.0)
            .min_size(260.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.right_tab, RightTab::VgzCanvas, "Lienzo VGZ");
                    ui.selectable_value(&mut self.right_tab, RightTab::LlvmIr, "LLVM IR");
                    ui.selectable_value(&mut self.right_tab, RightTab::AndroidApk, "APK / Firma");
                });
                ui.separator();

                match self.right_tab {
                    RightTab::VgzCanvas => {
                        if let (Some(fb), Some(tex)) = (&self.vgz_fb, &self.vgz_texture) {
                            ui.label(format!(
                                "Ventana: '{}' ({}x{})",
                                fb.title, fb.width, fb.height
                            ));
                            let avail = ui.available_size();
                            let aspect = fb.width as f32 / fb.height.max(1) as f32;
                            let mut w = avail.x.min(512.0);
                            let mut h = w / aspect;
                            if h > avail.y - 20.0 {
                                h = (avail.y - 20.0).max(60.0);
                                w = h * aspect;
                            }
                            ui.image(egui::load::SizedTexture::new(tex.id(), egui::vec2(w, h)));
                        } else {
                            ui.label(
                                egui::RichText::new(
                                    "Ejecuta un programa con `abrir_ventana` / `dibujar_rect` / `renderizar_ventana` en VMZ para ver el framebuffer VGZ aquí.",
                                )
                                .weak(),
                            );
                        }
                    }
                    RightTab::LlvmIr => {
                        if self.ir_samples.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Compila un objetivo para inspeccionar el LLVM 23 IR y los artefactos en zentarget/.",
                                )
                                .weak(),
                            );
                        } else {
                            egui::ComboBox::from_id_salt("ir_select")
                                .selected_text(
                                    self.ir_samples
                                        .get(self.selected_ir_idx)
                                        .map(|(n, _)| n.as_str())
                                        .unwrap_or(""),
                                )
                                .show_ui(ui, |ui| {
                                    for (idx, (name, _)) in self.ir_samples.iter().enumerate() {
                                        ui.selectable_value(&mut self.selected_ir_idx, idx, name);
                                    }
                                });
                            ui.separator();
                            if let Some((_, ir_text)) = self.ir_samples.get(self.selected_ir_idx) {
                                egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(ir_text).monospace().size(11.5),
                                        )
                                        .selectable(true),
                                    );
                                });
                            }
                        }
                        if !self.artifacts.is_empty() {
                            ui.separator();
                            ui.strong("Artefactos en zentarget/");
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (path, size) in &self.artifacts {
                                    ui.label(
                                        egui::RichText::new(format!("{} ({} B)", path, size))
                                            .monospace()
                                            .size(11.0),
                                    );
                                }
                            });
                        }
                    }
                    RightTab::AndroidApk => {
                        if let Some(rep) = &self.last_apk_report {
                            ui.strong("APK Android generado");
                            ui.label(format!("Archivo: {}", rep.apk_path.display()));
                            ui.label(format!("Tamaño: {} bytes", rep.apk_size));
                            ui.label(format!("ABIs: {}", rep.abis.join(", ")));
                            ui.label(format!("Keystore: {}", rep.keystore_path.display()));
                            ui.label(format!(
                                "Estado llave: {}",
                                if rep.keystore_auto_created {
                                    "Creado automáticamente"
                                } else if rep.keystore_matches_count > 1 {
                                    "Múltiples keystores idénticos verificados"
                                } else {
                                    "Keystore existente verificado"
                                }
                            ));
                            ui.label(
                                egui::RichText::new(format!("SHA-256: {}", rep.keystore_fingerprint))
                                    .monospace()
                                    .size(11.0),
                            );
                            ui.label(format!("DEX: {}", rep.dex_mode));
                        } else {
                            ui.label(
                                egui::RichText::new(
                                    "Activa 'Android APK' o pulsa '📦 Generar APK' para empaquetar, alinear (4096B) y firmar con APK v2.",
                                )
                                .weak(),
                            );
                        }
                    }
                }
            });

        // CENTER: Code Tabs & Bilingual Syntax-Highlighted Editor
        egui::CentralPanel::default().show(ui, |ui| {
            let tab_names: Vec<String> = self.buffers.keys().cloned().collect();
            ui.horizontal_wrapped(|ui| {
                for name in &tab_names {
                    let dirty = self.buffers.get(name).map(|b| b.dirty).unwrap_or(false);
                    let active = self.active_tab.as_deref() == Some(name.as_str());
                    let title = if dirty {
                        format!("{}*", name)
                    } else {
                        name.clone()
                    };
                    if ui.selectable_label(active, title).clicked() {
                        self.active_tab = Some(name.clone());
                        if name.ends_with(".zen") {
                            self.entry_rel = name.clone();
                        }
                    }
                }
            });
            ui.separator();

            if let Some(active_name) = self.active_tab.clone() {
                if let Some(buf) = self.buffers.get_mut(&active_name) {
                    let line_count = buf.content.lines().count().max(1);
                    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                        let job = highlight_zen_code(text.as_str(), wrap_width, ui.style());
                        ui.fonts_mut(|f| f.layout_job(job))
                    };

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let nums: String = (1..=line_count)
                                .map(|n| format!("{:>4}\n", n))
                                .collect();
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(nums)
                                        .monospace()
                                        .size(13.5)
                                        .color(egui::Color32::from_rgb(100, 116, 139)),
                                ),
                            );

                            let edit_resp = ui.add_sized(
                                ui.available_size(),
                                egui::TextEdit::multiline(&mut buf.content)
                                    .font(egui::FontId::monospace(13.5))
                                    .code_editor()
                                    .lock_focus(true)
                                    .layouter(&mut layouter),
                            );
                            if edit_resp.changed() {
                                buf.dirty = true;
                            }
                        });
                    });
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Selecciona o crea un archivo .zen en el panel izquierdo.");
                });
            }
        });
    }
}

fn highlight_zen_code(code: &str, wrap_width: f32, _style: &egui::Style) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let font = egui::FontId::monospace(13.5);
    let col_default = egui::Color32::from_rgb(226, 232, 240);
    let col_kw = egui::Color32::from_rgb(52, 211, 153);
    let col_dir = egui::Color32::from_rgb(251, 191, 36);
    let col_type = egui::Color32::from_rgb(56, 189, 248);
    let col_str = egui::Color32::from_rgb(244, 114, 182);
    let col_comment = egui::Color32::from_rgb(100, 116, 139);
    let col_num = egui::Color32::from_rgb(167, 139, 250);

    let push = |job: &mut egui::text::LayoutJob, s: &str, color: egui::Color32| {
        if !s.is_empty() {
            job.append(
                s,
                0.0,
                egui::TextFormat {
                    font_id: font.clone(),
                    color,
                    ..Default::default()
                },
            );
        }
    };

    for (line_idx, line) in code.split('\n').enumerate() {
        if line_idx > 0 {
            push(&mut job, "\n", col_default);
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let ch = line[i..].chars().next().unwrap();
            if ch == '#' {
                push(&mut job, &line[i..], col_comment);
                break;
            }
            if ch == '"' {
                let start = i;
                i += 1;
                let mut esc = false;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    i += c.len_utf8();
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        break;
                    }
                }
                push(&mut job, &line[start..i], col_str);
                continue;
            }
            if ch.is_ascii_digit() {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_digit() || bytes[i] == b'.')
                {
                    i += 1;
                }
                push(&mut job, &line[start..i], col_num);
                continue;
            }
            if ch.is_alphabetic() || ch == '_' {
                let start = i;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let word = &line[start..i];
                let color = match word {
                    "Lenguaje" | "Language" | "Plataforma" | "Platform" | "Memoria" | "Memory" => {
                        col_dir
                    }
                    "funcion" | "fn" | "estructura" | "struct" | "si" | "if" | "sino" | "else"
                    | "mientras" | "while" | "para" | "for" | "en" | "in" | "retornar"
                    | "return" | "imprimir" | "mostrar" | "print" | "importar" | "import"
                    | "asignar" | "alloc" | "liberar" | "free" | "manual" | "y" | "o" | "no"
                    | "and" | "or" | "not" | "verdadero" | "falso" | "true" | "false"
                    | "dep" | "paquete" | "package" | "nombre" | "name" | "version"
                    | "entrada" | "entry" | "ruta" | "path" | "git" | "keystore" => col_kw,
                    "entero" | "int" | "i64" | "decimal" | "float" | "f64" | "texto" | "str"
                    | "string" | "booleano" | "bool" | "lista" | "list" | "puntero" | "ptr"
                    | "vacio" | "void" => col_type,
                    _ => col_default,
                };
                push(&mut job, word, color);
                continue;
            }
            let next_i = i + ch.len_utf8();
            push(&mut job, &line[i..next_i], col_default);
            i = next_i;
        }
    }

    job
}

fn scan_project_files(
    root: &Path,
    cur: &Path,
    out_files: &mut Vec<(String, PathBuf)>,
    out_keystores: &mut Vec<String>,
) {
    let entries = match fs::read_dir(cur) {
        Ok(e) => e,
        Err(_) => return,
    };
    for ent in entries.flatten() {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || name == "zentarget"
            || name == "target"
            || name == "node_modules"
        {
            continue;
        }
        if path.is_dir() {
            scan_project_files(root, &path, out_files, out_keystores);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if name.ends_with(".zen") || name.ends_with(".mz") || name == "Zen.lock" {
                out_files.push((rel, path));
            } else if name.ends_with(".keystore") || name.ends_with(".jks") || name.ends_with(".p12") {
                out_keystores.push(rel);
            }
        }
    }
}

fn collect_zentarget_artifacts(
    root: &Path,
    cur: &Path,
    out: &mut Vec<(String, u64)>,
) {
    let entries = match fs::read_dir(cur) {
        Ok(e) => e,
        Err(_) => return,
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_zentarget_artifacts(root, &p, out);
        } else if let Ok(meta) = p.metadata() {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((format!("zentarget/{}", rel), meta.len()));
        }
    }
}
