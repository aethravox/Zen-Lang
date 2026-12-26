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
use zen_lang::load_project_with_deps;
use zen_lang::vmz::execute_programs;

use crate::highlight::collect_zentarget_artifacts;
use crate::state::{find_std_root, BgEvent, RightTab, ZenIdeApp};

impl ZenIdeApp {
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
        if finished {
            self.bg_rx = None;
            self.is_building = false;
            self.reload_project_tree();
        }
    }
}
