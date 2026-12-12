//! `theme-contract`：`theme.toml` ⇄ `templates/` ⇄ `README.md` 一致性（P0-05）。
//!
//! 判定全在 `sepctl_core::theme_contract`；这里只打 E01–E08 的首跑结果与末行。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::theme_contract;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl theme-contract`。
///
/// `--theme` / `--templates` / `--readme` 三个参数本轮不生效（仓库根固定），
/// 保留是为了不破坏 T01 已公布的 CLI 形状；真正需要"多根校验"的是仓外主题集成，
/// 属 T17 之后的事。
pub fn run(format: OutputFormat) -> u8 {
    let report = match theme_contract::check(Path::new(".")) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let counts = report.counts();
    let ok_line = format!(
        "主题契约通过：{} 个模板，{} 个键，{} 个默认值，README {} 个键",
        report.stats.templates,
        report.stats.theme_keys,
        report.stats.defaults,
        report.stats.readme_keys
    );
    let fail_line = format!(
        "\n主题契约失败：{} 项（{}）",
        reporter.error_count(),
        counts
            .iter()
            .map(|(code, count)| format!("{code}={count}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "templates": report.stats.templates,
            "theme_keys": report.stats.theme_keys,
            "read_keys": report.stats.read_keys,
            "defaults": report.stats.defaults,
            "readme_keys": report.stats.readme_keys,
            "rule_counts": counts,
        })),
    )
}
