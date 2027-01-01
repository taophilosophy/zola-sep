//! `assets-sync`：静态产物与源的同步检查（specs/086 R-28 的落地）。
//!
//! 判定在 `sepctl_core::assets`；这里只做输出与退出码。

use sepctl_core::assets;
use sepctl_core::format::{OutputFormat, Reporter};
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl assets-sync [--root DIR]`。
pub fn run(root: Option<&Path>, format: OutputFormat) -> u8 {
    let root = root.unwrap_or(Path::new("."));
    let report = match assets::check(root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let ok_line = format!(
        "静态资源同步：{} 个模板 / {} 条模板引用 / {} 条 CSS 引用，全部命中 static/ 或 sass/css/",
        report.templates, report.references, report.css_references
    );
    let fail_line = format!("\n静态资源同步失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "templates": report.templates,
            "references": report.references,
            "css_references": report.css_references,
        })),
    )
}
