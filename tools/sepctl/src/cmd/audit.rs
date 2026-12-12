//! `audit`：产物审计。
//!
//! 末行对齐原 `tools/audit`：`产物审计通过：31 个 HTML，0 项告警` /
//! `\n产物审计失败：N 项错误，M 项告警`。

use sepctl_core::audit::{self, AuditOptions};
use sepctl_core::exit::EXIT_USAGE;
use sepctl_core::format::{OutputFormat, Reporter};
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl audit [DIR] [--base-url URL] [--expect-integrity]`。
pub fn run(dir: &Path, base_url: Option<&str>, expect_integrity: bool, format: OutputFormat) -> u8 {
    let mut options = AuditOptions::new(dir, expect_integrity);
    if let Some(raw) = base_url {
        if let Err(reason) = options.set_base_url(raw) {
            // 旧 `tools/audit`：`error: base_url 不合法：…` + 退出码 2。
            eprintln!("error: base_url 不合法：{reason}");
            return EXIT_USAGE;
        }
    }

    let report = match audit::audit(&options) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let html_count = report.html_count;
    let fail_line = format!(
        "\n产物审计失败：{} 项错误，{} 项告警",
        reporter.error_count(),
        reporter.warn_count()
    );
    reporter.finish(
        &format!(
            "产物审计通过：{html_count} 个 HTML，{} 项告警",
            reporter.warn_count()
        ),
        &fail_line,
        Some(json!({
            "site_dir": dir.display().to_string(),
            "base_url": options.base.as_str(),
            "html_count": html_count,
            "expect_integrity": expect_integrity,
        })),
    )
}
