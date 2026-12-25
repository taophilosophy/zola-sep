//! `site-metrics`：站点内容级体积指标（HTML p95、MathJax/SRE gzip 等）。
//!
//! 报告**不写进 `public/`**（那是原样部署的产物，指标会变成公开 URL），
//! 默认落到仓库内的 `reports/metrics.json`（该目录已在 `.gitignore` 里）。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
use std::path::Path;

/// 执行 `sepctl site-metrics --public public --theme themes/zola-sep --budgets FILE [--out reports/metrics.json]`。
pub fn run(public: &Path, theme: &Path, budgets: &Path, out: &Path, _format: OutputFormat) -> u8 {
    // 输出路径落在产物目录里属用法错误（--out 用错），先于计算拦下。
    if let Err(error) = sepctl_core::sitemetrics::ensure_out_outside_public(public, out) {
        eprintln!("error: {error}");
        return EXIT_USAGE;
    }
    match sepctl_core::sitemetrics::run(public, theme, budgets, Some(out)) {
        Ok(report) => {
            for (key, value) in &report.rows {
                println!("{key}={value}");
            }
            println!("metrics: {}", out.display());
            if !report.failures.is_empty() {
                for failure in &report.failures {
                    eprintln!("预算超限: {failure}");
                }
                return EXIT_FAIL;
            }
            println!("budget=ok");
            EXIT_OK
        }
        Err(error) => {
            eprintln!("error: {error}");
            EXIT_FAIL
        }
    }
}
