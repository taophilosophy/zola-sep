//! `snapshot`：结构快照比对 / 重写。
//!
//! 三种退出路径对齐 `scripts/snapshot.py`：
//!   * 缺产物 / 缺片段 → 裸消息（**无 `error:` 前缀**）+ `1`（原脚本是 `SystemExit`）；
//!   * 用例不一致 → unified diff 到 stderr，末行 `\n结构快照失败：N 个用例` + `1`；
//!   * 通过 → `结构快照通过：4 个用例` + `0`；`--update` 时逐行 `updated <相对路径>` + `0`。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK};
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::snapshot::{self, CASES};
use serde_json::json;
use std::path::{Path, PathBuf};

/// 产物目录：`--public` 优先，其次 `SEPSNAP_PUBLIC`，最后 `public`。
#[must_use]
pub fn resolve_public(public: Option<PathBuf>) -> PathBuf {
    if let Some(public) = public {
        return public;
    }
    if let Some(from_env) = std::env::var_os("SEPSNAP_PUBLIC") {
        return PathBuf::from(from_env);
    }
    PathBuf::from("public")
}

/// 执行 `sepctl snapshot [--update] [--public DIR]`。
pub fn run(update: bool, public: Option<PathBuf>, format: OutputFormat) -> u8 {
    let root = Path::new(".");
    let public = resolve_public(public);
    let snapshots = Path::new("tests").join("snapshots");

    let outcome = match snapshot::run(root, &public, &snapshots, update) {
        Ok(outcome) => outcome,
        Err(abort) => {
            // 原脚本 `raise SystemExit(msg)`：裸消息 + 退出码 1。
            eprintln!("{abort}");
            return EXIT_FAIL;
        }
    };

    if update {
        for name in &outcome.updated {
            println!("updated {name}");
        }
        if format == OutputFormat::Json {
            println!(
                "{}",
                json!({ "status": "ok", "updated": outcome.updated, "cases": CASES.len() })
            );
        }
        return EXIT_OK;
    }

    let mut reporter = Reporter::new(format);
    reporter.extend(outcome.findings.clone());
    let fail_line = format!("\n结构快照失败：{} 个用例", reporter.error_count());
    reporter.finish(
        &format!("结构快照通过：{} 个用例", CASES.len()),
        &fail_line,
        Some(json!({
            "cases": CASES
                .iter()
                .map(|case| json!({
                    "name": case.name,
                    "status": if outcome.passed.contains(&case.name) { "pass" } else { "fail" },
                }))
                .collect::<Vec<_>>(),
        })),
    )
}
