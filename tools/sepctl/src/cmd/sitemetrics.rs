//! `site-metrics`：站点内容级体积指标（HTML p95、MathJax/SRE gzip 等）。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK};
use sepctl_core::format::OutputFormat;
use std::path::Path;

/// 执行 `sepctl site-metrics --public public --theme themes/zola-sep --budgets FILE`。
pub fn run(public: &Path, theme: &Path, budgets: &Path, _format: OutputFormat) -> u8 {
    match sepctl_core::sitemetrics::run(public, theme, budgets) {
        Ok(report) => {
            for (key, value) in &report.rows {
                println!("{key}={value}");
            }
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
            eprintln!("{error}");
            EXIT_FAIL
        }
    }
}
