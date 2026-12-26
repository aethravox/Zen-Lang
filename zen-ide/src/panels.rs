use std::fs;

use eframe::egui;
use zen_lang::hz::{
    add_dependency_to_manifest, resolve_project_dependencies, scaffold_new_project,
    DependencySource,
};

use crate::state::{RightTab, ZenIdeApp};

impl ZenIdeApp {
    pub(crate) fn ui_left_explorer(&mut self, ui: &mut egui::Ui) {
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
    }

    pub(crate) fn ui_right_inspector(&mut self, ui: &mut egui::Ui) {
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
                                egui::RichText::new(format!(
                                    "SHA-256: {}",
                                    rep.keystore_fingerprint
                                ))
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
    }
}
