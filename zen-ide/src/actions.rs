use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use eframe::egui;
use zen_lang::hz::apk::build_android_apk_with_manifest;
use zen_lang::hz::manifest::{emit_platform_manifest, load_or_create_app_manifest};
use zen_lang::hz::resolve_project_dependencies;
use zen_lang::llvmz::{compile_target, TargetPlatform};
use zen_lang::vmz::execute_programs;
use zen_lang::{check_zen_live_source, load_project_with_deps};

use crate::highlight::collect_zentarget_artifacts;
use crate::state::{find_std_root, BgEvent, LiveCheckStatus, RightTab, ZenIdeApp};

impl ZenIdeApp {
    pub(crate) fn trigger_live_syntax_check(&mut self, ctx: &egui::Context) {
        self.live_dirty_at = None;
        if !self.live_check_enabled {
            return;
        }
        let Some(active_rel) = self.active_tab.clone() else {
            self.live_check = None;
            return;
        };
        if !active_rel.ends_with(".zen") {
            self.live_check = Some(LiveCheckStatus {
                file_rel: active_rel,
                ok: true,
                summary: "Archivo de configuración (sin verificación .zen)".to_string(),
                error_line: None,
                error_col: 1,
                error_len: 1,
                error_message: None,
            });
            return;
        }

        let target_path = self.project_dir.join(&active_rel);
        let std_root = find_std_root(&self.project_dir);
        let dep_roots = match &self.live_dep_cache {
            Some((cached_dir, cached_deps)) if *cached_dir == self.project_dir => {
                cached_deps.clone()
            }
            _ => {
                let zentarget = self.project_dir.join("zentarget");
                let resolved = resolve_project_dependencies(&self.project_dir, &zentarget, false)
                    .map(|pkgs| pkgs.into_iter().map(|p| (p.name, p.root_dir)).collect())
                    .unwrap_or_default();
                self.live_dep_cache = Some((self.project_dir.clone(), resolved.clone()));
                resolved
            }
        };

        let mut overrides: HashMap<PathBuf, String> = HashMap::new();
        for buf in self.buffers.values() {
            if let Ok(canon) = fs::canonicalize(&buf.path) {
                overrides.insert(canon, buf.content.clone());
            } else {
                overrides.insert(buf.path.clone(), buf.content.clone());
            }
        }

        self.live_check_gen = self.live_check_gen.wrapping_add(1);
        let gen = self.live_check_gen;
        let (tx, rx) = mpsc::channel();
        self.live_rx = Some(rx);
        let target_canon = fs::canonicalize(&target_path).unwrap_or_else(|_| target_path.clone());
        let ctx_bg = ctx.clone();

        thread::spawn(move || {
            let report =
                check_zen_live_source(&target_path, std_root.as_deref(), &dep_roots, &overrides);
            let status = if report.ok {
                LiveCheckStatus {
                    file_rel: active_rel,
                    ok: true,
                    summary: format!(
                        "Sintaxis OK · {} archivo(s) · {} fn · {} struct · {} ms",
                        report.files_checked,
                        report.functions,
                        report.structs,
                        report.elapsed_ms
                    ),
                    error_line: None,
                    error_col: 1,
                    error_len: 1,
                    error_message: None,
                }
            } else if let Some(err) = report.error {
                let err_canon =
                    fs::canonicalize(&err.file_path).unwrap_or_else(|_| PathBuf::from(&err.file_path));
                let same_file = err_canon == target_canon || err.file_path.ends_with(&active_rel);
                let prefix = if same_file {
                    format!("Línea {}:{}", err.line, err.col)
                } else {
                    format!("{}:{}:{}", err.file_path, err.line, err.col)
                };
                LiveCheckStatus {
                    file_rel: active_rel,
                    ok: false,
                    summary: format!("{} — {}", prefix, err.message),
                    error_line: if same_file { Some(err.line) } else { None },
                    error_col: err.col,
                    error_len: err.len,
                    error_message: Some(err.message),
                }
            } else {
                LiveCheckStatus {
                    file_rel: active_rel,
                    ok: false,
                    summary: "Error de sintaxis desconocido".to_string(),
                    error_line: None,
                    error_col: 1,
                    error_len: 1,
                    error_message: None,
                }
            };
            let _ = tx.send((gen, status));
            ctx_bg.request_repaint();
        });
    }

    pub(crate) fn run_vmz(&mut self, ctx: &egui::Context) {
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

    pub(crate) fn start_compile(&mut self, force_apk: bool) {
        if self.is_building {
            return;
        }
        if let Err(e) = self.save_all_dirty() {
            self.log(format!("[Error] {}", e));
            return;
        }

        let mut platforms = self.targets.to_platforms();
        if force_apk && !platforms.iter().any(|p| p.android_abi().is_some()) {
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
                    let origin = if m.auto_created {
                        "creado por defecto"
                    } else {
                        "leído"
                    };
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
                let pass_final =
                    ks_pass.or_else(|| manifest.as_ref().and_then(|m| m.keystore_pass.clone()));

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

    pub(crate) fn poll_background(&mut self) {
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
        if let Some(rx) = &self.live_rx {
            let mut latest_live = None;
            while let Ok((gen, status)) = rx.try_recv() {
                if gen == self.live_check_gen {
                    latest_live = Some(status);
                }
            }
            if let Some(status) = latest_live {
                self.live_check = Some(status);
                self.live_rx = None;
            }
        }
        if finished {
            self.bg_rx = None;
            self.is_building = false;
            self.live_dep_cache = None;
            self.reload_project_tree();
        }
    }
}
