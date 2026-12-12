//! `vendor-pins`：workflow / composite action 里的第三方钉值守卫。
//!
//! 只有一种模式（检查），`--check` 是显式写法，便于门禁清单里自解释。
//! 之所以不做 `--fix`：钉值一旦要改，一定是**升级版本**这件事本身，
//! 该由人去看 release notes 并复算 sha256，自动改会把"忘了换钉值"变成"悄悄洗掉证据"。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::vendor_pins;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl vendor-pins [--check]`。
pub fn run(format: OutputFormat) -> u8 {
    let root = Path::new(".");
    let report = match vendor_pins::check(root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let version = report.version.clone().unwrap_or_else(|| "?".to_string());
    let ok_line = format!(
        "钉值守卫通过：{} 个文件，PAGEFIND_VERSION={version}，PAGEFIND_SHA256 一致",
        report.files.len()
    );
    let fail_line = format!("\n钉值守卫失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "files": report.files,
            "pagefind_version": report.version,
            "pagefind_sha256": report.sha256,
        })),
    )
}
