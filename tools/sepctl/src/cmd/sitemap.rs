//! `sitemap-budget`：sitemap 条目数 → Zola 30k 拆分阈值预警。
//!
//! 判定在 `sepctl_core::sitemap`；这里只做输出与退出码。传入 `--content` 时按内容条目
//! （与 Zola 拆分判据一致）计数，否则退回 `sitemap.xml` 的 `<loc>` 计数并注明来源。

use sepctl_core::format::{Finding, OutputFormat, Reporter};
use sepctl_core::sitemap;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl sitemap-budget [DIR] [--content DIR]`。
pub fn run(dir: &Path, content: Option<&Path>, format: OutputFormat) -> u8 {
    let mut reporter = Reporter::new(format);
    let report = match sitemap::check(dir, content) {
        Ok(report) => report,
        Err(error) => {
            reporter.push(Finding::error(
                "sitemap/io",
                format!("sitemap-budget 无法读取输入：{error}"),
            ));
            let fail_line = format!("\nsitemap 预算失败：{} 项", reporter.error_count());
            return reporter.finish(
                "sitemap 预算：未执行",
                &fail_line,
                Some(json!({ "status": "error", "error": error.to_string() })),
            );
        }
    };
    reporter.extend(report.findings.clone());
    let ok_line = format!(
        "sitemap 预算：{} 个条目（来源 {}；可见 <loc> {}；预警线 {}／拆分阈值 {}）",
        report.entries,
        report.source,
        report.urls,
        sitemap::WARN_THRESHOLD,
        sitemap::ZOLA_SPLIT_THRESHOLD
    );
    let fail_line = format!("\nsitemap 预算失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "entries": report.entries,
            "urls": report.urls,
            "source": report.source,
            "warn_threshold": sitemap::WARN_THRESHOLD,
            "split_threshold": sitemap::ZOLA_SPLIT_THRESHOLD,
        })),
    )
}
