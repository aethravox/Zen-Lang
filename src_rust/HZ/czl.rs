// HZ · CZL — Contador de Líneas de Zen (ES/EN)

use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{lex, parse, SourceMap};

#[derive(Debug, Clone)]
pub struct CzlFileReport {
    pub path: String,
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub spanish_tokens: usize,
    pub english_tokens: usize,
    pub language_switches: usize,
    pub functions: usize,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CzlSummary {
    pub files: Vec<CzlFileReport>,
    pub total_lines: usize,
    pub total_code: usize,
    pub total_comments: usize,
    pub total_blank: usize,
    pub total_functions: usize,
    pub total_spanish_tokens: usize,
    pub total_english_tokens: usize,
}

pub fn run_czl(paths: &[PathBuf]) -> Result<CzlSummary, String> {
    let mut zen_files = Vec::new();
    for p in paths {
        collect_zen_files(p, &mut zen_files)?;
    }
    zen_files.sort();
    zen_files.dedup();

    let mut sm = SourceMap::new();
    let mut reports = Vec::new();
    let mut summary = CzlSummary {
        files: Vec::new(),
        total_lines: 0,
        total_code: 0,
        total_comments: 0,
        total_blank: 0,
        total_functions: 0,
        total_spanish_tokens: 0,
        total_english_tokens: 0,
    };

    for path in zen_files {
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("CZL: No se pudo leer {}: {}", path.display(), e))?;
        let display_path = path.display().to_string();
        let fid = sm.add_file(display_path.clone(), content.clone());
        let total_lines = content.lines().count();

        let (tokens, stats) = lex(fid, &content).map_err(|d| sm.format_diagnostic(&d))?;
        let prog =
            parse(fid, display_path.clone(), tokens).map_err(|d| sm.format_diagnostic(&d))?;

        let report = CzlFileReport {
            path: display_path,
            total_lines,
            code_lines: stats.code_lines,
            comment_lines: stats.comment_lines,
            blank_lines: stats.blank_lines,
            spanish_tokens: stats.spanish_tokens,
            english_tokens: stats.english_tokens,
            language_switches: stats.language_switches,
            functions: prog.functions.len(),
            platforms: prog.platforms,
        };

        summary.total_lines += report.total_lines;
        summary.total_code += report.code_lines;
        summary.total_comments += report.comment_lines;
        summary.total_blank += report.blank_lines;
        summary.total_functions += report.functions;
        summary.total_spanish_tokens += report.spanish_tokens;
        summary.total_english_tokens += report.english_tokens;
        reports.push(report);
    }

    summary.files = reports;
    Ok(summary)
}

pub(crate) fn collect_zen_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("zen") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    if path.is_dir() {
        let entries = fs::read_dir(path)
            .map_err(|e| format!("No se pudo leer directorio {}: {}", path.display(), e))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "zentarget"
                || name == "target"
                || name == "node_modules"
                || name.starts_with('.')
            {
                continue;
            }
            collect_zen_files(&p, out)?;
        }
    }
    Ok(())
}
