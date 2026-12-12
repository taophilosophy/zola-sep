//! `check-site`：sep-site.toml 契约校验。
//!
//! 退出码与文案对齐 `scripts/check-site.py`：
//!   * 路径前置错误（`..` / 后缀 / 缺文件 / 读失败）→ `error: <原因>` + `1`；
//!   * 校验错误 → 逐条 `error: <原因>`，末行 `\n{path} 校验失败：N 项` + `1`；
//!   * 通过 → `{path} 校验通过：N 个顶层导航项` + `0`。

use sepctl_core::exit::EXIT_FAIL;
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::site;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl check-site [FILE]`。
pub fn run(file: &Path, format: OutputFormat) -> u8 {
    let report = match site::check_file(file) {
        Ok(report) => report,
        Err(error) => {
            // 旧脚本这几条都是 `print(..., file=sys.stderr)` + `return 1`。
            eprintln!("error: {error}");
            return EXIT_FAIL;
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let nav_count = report.nav_count;
    let ok_line = format!("{} 校验通过：{nav_count} 个顶层导航项", file.display());
    let fail_line = format!(
        "\n{} 校验失败：{} 项",
        file.display(),
        reporter.error_count()
    );
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "file": file.display().to_string(),
            "nav_count": nav_count,
        })),
    )
}
