//! `lock`：第三方产物完整性校验 / 打印锁文件。
//!
//! 输出对齐 `scripts/verify-third-party-lock.py`：
//!   每组一行 `ok <name> (N 个文件)` 到 stdout；失败组 `error: …` 到 stderr；
//!   末行 `\n第三方完整性校验通过` 或 `\n第三方完整性校验失败：N 组`。

use sepctl_core::exit::EXIT_FAIL;
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::lock;
use serde_json::json;
use std::path::PathBuf;

/// 执行 `sepctl lock [--print] [--check-latest] [--lock FILE]`。
pub fn run(
    print_only: bool,
    check_latest: bool,
    lock_file: Option<PathBuf>,
    format: OutputFormat,
) -> u8 {
    if check_latest {
        // `--check-latest` 要触网，属 T12/T16 的范围；本轮明确不做。
        return super::not_implemented("lock --check-latest");
    }

    if print_only {
        return match lock::render(std::path::Path::new(".")) {
            Ok(text) => {
                print!("{text}");
                sepctl_core::exit::EXIT_OK
            }
            Err(error) => {
                eprintln!("error: {error}");
                EXIT_FAIL
            }
        };
    }

    let root = std::path::Path::new(".");
    let lock_path = lock_file.unwrap_or_else(|| root.join("THIRD-PARTY.lock"));
    let report = match lock::verify_with(root, &lock_path) {
        Ok(report) => report,
        Err(error) => {
            // 旧脚本：`error: 缺少 THIRD-PARTY.lock；先用 --print 生成` + 1。
            eprintln!("error: {error}");
            return EXIT_FAIL;
        }
    };

    // ok 行只在 human 模式打；json 模式的同一份信息在 `groups` 数组里。
    if format == OutputFormat::Human {
        for (name, count) in &report.passed {
            println!("ok {name} ({count} 个文件)");
        }
    }

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let groups: Vec<serde_json::Value> = report
        .passed
        .iter()
        .map(|(name, count)| json!({ "group": name, "files": count, "status": "ok" }))
        .collect();
    reporter.finish(
        "\n第三方完整性校验通过",
        &format!("\n第三方完整性校验失败：{} 组", reporter.error_count()),
        Some(json!({ "groups": groups, "group_total": lock::GROUPS.len() })),
    )
}
