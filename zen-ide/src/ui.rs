use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;

use crate::highlight::highlight_zen_code;
use crate::state::ZenIdeApp;

impl eframe::App for ZenIdeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_background();
        let ctx = ui.ctx().clone();

        if self.live_check_enabled {
            if let Some(dirty_at) = self.live_dirty_at {
                let elapsed = dirty_at.elapsed();
                if elapsed >= Duration::from_millis(180) {
                    self.trigger_live_syntax_check(&ctx);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(180) - elapsed);
                }
            }
        }

        if self.is_building || self.live_rx.is_some() {
            ctx.request_repaint();
        }

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            match self.save_all_dirty() {
                Ok(n) if n > 0 => self.log(format!("[IDE] {} archivo(s) guardado(s).", n)),
                Ok(_) => {}
                Err(e) => self.log(format!("[Error] {}", e)),
            }
        }

        self.ui_top_bar(ui, &ctx);
        self.ui_bottom_console(ui);
        self.ui_left_explorer(ui);
        self.ui_right_inspector(ui);
        self.ui_center_editor(ui);
    }
}

impl ZenIdeApp {
    fn ui_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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
                        self.live_dep_cache = None;
                        self.live_check = None;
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
                    self.run_vmz(ctx);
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
                ui.separator();
                if ui
                    .checkbox(&mut self.live_check_enabled, "Sintaxis en vivo")
                    .changed()
                {
                    if self.live_check_enabled {
                        self.schedule_live_check_now();
                    } else {
                        self.live_dirty_at = None;
                    }
                }
                if self.is_building {
                    ui.spinner();
                }
            });
            ui.add_space(4.0);
        });
    }

    fn ui_bottom_console(&mut self, ui: &mut egui::Ui) {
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
                            ui.colored_label(
                                color,
                                egui::RichText::new(line).monospace().size(12.0),
                            );
                        }
                    });
            });
    }

    fn ui_center_editor(&mut self, ui: &mut egui::Ui) {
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
                        self.schedule_live_check_now();
                    }
                }
            });

            if self.live_check_enabled {
                if let Some(status) = &self.live_check {
                    let (bg, fg, icon) = if status.ok {
                        (
                            egui::Color32::from_rgb(13, 38, 30),
                            egui::Color32::from_rgb(52, 211, 153),
                            "✓",
                        )
                    } else {
                        (
                            egui::Color32::from_rgb(55, 18, 24),
                            egui::Color32::from_rgb(248, 113, 113),
                            "✗",
                        )
                    };
                    egui::Frame::NONE
                        .fill(bg)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(
                                    fg,
                                    egui::RichText::new(format!("{} {}", icon, status.summary))
                                        .monospace()
                                        .size(12.0),
                                );
                            });
                        });
                }
            }

            ui.separator();

            if let Some(active_name) = self.active_tab.clone() {
                let active_err_span = if self.live_check_enabled {
                    self.live_check.as_ref().and_then(|st| {
                        if !st.ok && st.file_rel == active_name {
                            st.error_line.map(|line| (line, st.error_col, st.error_len))
                        } else {
                            None
                        }
                    })
                } else {
                    None
                };

                let mut changed_now = false;
                if let Some(buf) = self.buffers.get_mut(&active_name) {
                    let line_count = buf.content.lines().count().max(1);
                    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                        let job = highlight_zen_code(
                            text.as_str(),
                            wrap_width,
                            ui.style(),
                            active_err_span,
                        );
                        ui.fonts_mut(|f| f.layout_job(job))
                    };

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let mut gutter_job = egui::text::LayoutJob::default();
                            let mono = egui::FontId::monospace(13.5);
                            let col_num_norm = egui::Color32::from_rgb(100, 116, 139);
                            let col_num_err = egui::Color32::from_rgb(248, 113, 113);
                            let err_line_num = active_err_span.map(|(l, _, _)| l);
                            for n in 1..=line_count {
                                let col = if err_line_num == Some(n) {
                                    col_num_err
                                } else {
                                    col_num_norm
                                };
                                gutter_job.append(
                                    &format!("{:>4}\n", n),
                                    0.0,
                                    egui::TextFormat {
                                        font_id: mono.clone(),
                                        color: col,
                                        ..Default::default()
                                    },
                                );
                            }
                            ui.add(egui::Label::new(gutter_job));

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
                                changed_now = true;
                            }
                        });
                    });
                }
                if changed_now {
                    self.schedule_live_check_debounced();
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Selecciona o crea un archivo .zen en el panel izquierdo.");
                });
            }
        });
    }
}
