//! `gates`：门禁清单（`tools/gates.toml`）的查询与自检。
//!
//! 四种输出互斥，优先级从高到低：`--verify` > `--diff-legs` > `--summary` > `--leg`。
//! `--leg X --format json` 的 stdout **只有**那个数组（不带任何包装对象），
//! 因为 `gates.yml` 直接把它喂给 `fromJSON` 当 matrix。

use sepctl_core::exit::EXIT_USAGE;
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::gates::{Leg, Manifest};
use serde_json::json;
use std::path::Path;

/// `gates.toml` 的位置：workspace 根下的 `tools/gates.toml`。
pub const MANIFEST: &str = "tools/gates.toml";

/// 执行 `sepctl gates`。
pub fn run(
    leg: Option<&str>,
    diff_legs: bool,
    verify: bool,
    summary: bool,
    format: OutputFormat,
) -> u8 {
    let manifest = match Manifest::load(Path::new(MANIFEST)) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    if verify {
        return verify_manifest(&manifest, format);
    }
    if diff_legs {
        return diff(&manifest, format);
    }

    let Some(leg) = leg else {
        eprintln!("error: 需要 --leg <linux|windows|canary>，或 --diff-legs、--verify、--summary");
        return EXIT_USAGE;
    };
    let Some(parsed) = Leg::parse(leg) else {
        eprintln!("error: 未知腿 {leg}；只接受 linux / windows / canary");
        return EXIT_USAGE;
    };

    if summary {
        println!("{}", manifest.summary_markdown(parsed));
        return sepctl_core::exit::EXIT_OK;
    }

    match format {
        OutputFormat::Json => {
            // 裸数组：matrix 用。
            println!("{}", manifest.matrix_json(parsed));
            sepctl_core::exit::EXIT_OK
        }
        OutputFormat::Human => {
            println!("{}", manifest.describe(parsed));
            sepctl_core::exit::EXIT_OK
        }
    }
}

/// `--verify`：条数 / timeout_min / 可执行文件白名单 / id 唯一 / 腿非空。
fn verify_manifest(manifest: &Manifest, format: OutputFormat) -> u8 {
    let mut reporter = Reporter::new(format);
    reporter.extend(manifest.verify());
    reporter.finish(
        &format!(
            "门禁清单自检通过：{} 条，{} 条腿",
            manifest.gate.len(),
            Leg::ALL.len()
        ),
        &format!("\n门禁清单自检失败：{} 项", reporter.error_count()),
        Some(json!({ "gate_total": manifest.gate.len() })),
    )
}

/// `--diff-legs`：输出各腿差集；出现非预期差异即失败。
fn diff(manifest: &Manifest, format: OutputFormat) -> u8 {
    let mut reporter = Reporter::new(format);
    reporter.extend(manifest.unexpected_diffs());
    if format == OutputFormat::Human {
        for leg_diff in manifest.diff_legs() {
            println!("{}", leg_diff.describe());
        }
    }
    let payload = json!({
        "diffs": manifest
            .diff_legs()
            .iter()
            .map(|leg_diff| json!({
                "left": leg_diff.left.as_str(),
                "right": leg_diff.right.as_str(),
                "only_in_left": leg_diff.only_in_left,
                "only_in_right": leg_diff.only_in_right,
            }))
            .collect::<Vec<_>>(),
    });
    reporter.finish(
        "\n腿差异符合预期",
        &format!("\n腿差异不符合预期：{} 项", reporter.error_count()),
        Some(payload),
    )
}
