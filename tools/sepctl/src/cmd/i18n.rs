//! `i18n`：主题词典与模板引用校验。
//!
//! 末行对齐 `scripts/check-i18n.sh`：`i18n 校验通过：64 个键，模板引用 56 个`。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::i18n;
use serde_json::json;
use std::path::PathBuf;

/// 解析仓库根：`--root` 优先，其次 `SEPCTL_ROOT`，最后当前目录。
///
/// 三条来源的顺序照 ARCH §2.1（`SEPCTL_ROOT` 兼容原脚本的 `$1=ROOT` 用法）。
#[must_use]
pub fn resolve_root(root: Option<PathBuf>) -> PathBuf {
    if let Some(root) = root {
        return root;
    }
    if let Some(from_env) = std::env::var_os("SEPCTL_ROOT") {
        return PathBuf::from(from_env);
    }
    PathBuf::from(".")
}

/// 执行 `sepctl i18n [--root DIR]`。
pub fn run(root: Option<PathBuf>, format: OutputFormat) -> u8 {
    let root = resolve_root(root);
    let report = match i18n::check(&root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let stats = report.stats;
    let ok_line = format!(
        "i18n 校验通过：{} 个核心键 + {} 个预设键，模板引用 {} 个",
        stats.zh_keys, stats.preset_keys, stats.used_keys
    );
    let fail_line = format!("\ni18n 校验失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "keys": stats.zh_keys,
            "preset_keys": stats.preset_keys,
            "referenced": stats.used_keys,
            "warnings": reporter.warn_count(),
        })),
    )
}
