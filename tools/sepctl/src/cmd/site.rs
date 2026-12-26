//! `check-site`：site.toml 契约校验（1.x 兼容名 sep-site.toml 作回退）。
//!
//! 退出码与文案对齐 `scripts/check-site.py`：
//!   * 路径前置错误（`..` / 后缀 / 缺文件 / 读失败）→ `error: <原因>` + `1`；
//!   * 校验错误 → 逐条 `error: <原因>`，末行 `\n{path} 校验失败：N 项` + `1`；
//!   * 通过 → `{path} 校验通过：N 个顶层导航项` + `0`。
//!
//! 2.x 规范名为 site.toml；未显式给路径且 site.toml 缺失时回退 sep-site.toml。
//! 两者同时存在时按 site.toml 校验并在 stderr 告警。

use sepctl_core::exit::EXIT_FAIL;
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::site;
use serde_json::json;
use std::path::{Path, PathBuf};

/// 执行 `sepctl check-site [FILE]`。
///
/// 新规范（2.2 起）：站点身份写在 `zola.toml` 的 `[extra.sep.site]`；
/// 显式 `zola.toml`/`config.toml` 路径直接校验该表；未显式给路径且
/// `site.toml` 缺失时回退 `zola.toml`（含 `[extra.sep.site]`）→ `sep-site.toml`。
/// 新旧声明并存时告警（显式 `[extra.sep.site]` 优先，旧文件不再生效）。
pub fn run(file: &Path, format: OutputFormat) -> u8 {
    let mut target: PathBuf = file.to_path_buf();
    let parent = file.parent().unwrap_or_else(|| Path::new("."));
    let site_file = parent.join("site.toml");
    let legacy_file = parent.join("sep-site.toml");
    let zola_file = parent.join("zola.toml");
    if site_file.is_file() && legacy_file.is_file() {
        eprintln!("warn: site.toml 与 sep-site.toml 同时存在，按 site.toml 校验");
    }
    let zola_has_site = std::fs::read_to_string(&zola_file)
        .map(|text| site::zola_has_site(&text))
        .unwrap_or(false);
    if zola_has_site && (site_file.is_file() || legacy_file.is_file()) {
        eprintln!(
            "warn: [extra.sep.site] 与旧 site.toml/sep-site.toml 并存，按 [extra.sep.site] 校验（旧文件不再生效）"
        );
    }
    if !target.is_file() && file.as_os_str() == "site.toml" {
        if zola_has_site {
            target = zola_file;
        } else if legacy_file.is_file() {
            target = legacy_file;
        }
    }
    let report = match site::check_file(&target) {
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
    let ok_line = format!("{} 校验通过：{nav_count} 个顶层导航项", target.display());
    let fail_line = format!(
        "\n{} 校验失败：{} 项",
        target.display(),
        reporter.error_count()
    );
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "file": target.display().to_string(),
            "nav_count": nav_count,
        })),
    )
}
