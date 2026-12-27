//! `root-dir`：仓库根目录白名单（specs/086 复核追加）。
//!
//! 判定在 `sepctl_core::root_dir`；这里只做输出与退出码。
//! 规则的人读版本在 `CONTRIBUTING.md` 的「根目录纪律」一节——两处必须同步改。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::root_dir;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl root-dir [--root DIR]`。
pub fn run(root: Option<&Path>, format: OutputFormat) -> u8 {
    let root = root.unwrap_or(Path::new("."));
    let report = match root_dir::check(root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let ok_line = format!(
        "根目录整洁：{} 个文件、{} 个目录全部在白名单内",
        report.files, report.dirs
    );
    let fail_line = format!("\n根目录纪律失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "files": report.files,
            "dirs": report.dirs,
            "whitelist_files": root_dir::WHITELIST_FILES.len(),
        })),
    )
}
