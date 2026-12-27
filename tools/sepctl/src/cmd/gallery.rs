//! `gallery-check`：官方主题画廊的收录条件自检（specs/086 T-32）。
//!
//! 判定在 `sepctl_core::gallery`；这里只做输出与退出码。
//! 发布流程（`.github/workflows/release.yml`）在创建 Release 之前跑它，
//! 因此"画廊静默除名"这类问题会在发版时被发现，而不是等到有人翻画廊页面。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::gallery;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl gallery-check [--root DIR]`。
pub fn run(root: Option<&Path>, format: OutputFormat) -> u8 {
    let root = root.unwrap_or(Path::new("."));
    let report = match gallery::check(root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let size = report.screenshot.map_or_else(
        || "未读到".to_string(),
        |(width, height)| format!("{width}×{height}"),
    );
    let ok_line = format!("画廊合规：README、截图 {size}、theme.toml 必需字段齐备");
    let fail_line = format!("\n画廊合规检查失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "screenshot": report.screenshot.map(|(width, height)| json!({
                "width": width,
                "height": height,
            })),
            "expected": {
                "width": gallery::SCREENSHOT_WIDTH,
                "height": gallery::SCREENSHOT_HEIGHT,
            },
        })),
    )
}
