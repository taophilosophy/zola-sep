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

/// 依次执行某条腿上的门禁；`only` 给定时只执行指定的那一条。
///
/// 为什么由 Rust 执行而不是在 YAML 里逐条写：清单是 `gates.toml` 这个单一真源，
/// 一旦 CI 里另抄一份，两条腿的覆盖面就会悄悄分叉——历史上 windows 腿只跑了
/// 一半门禁，正是这么来的。命令由 `proc` 以 `Command` 参数数组直跑，不经过 shell；
/// 清单先过 `verify()`，id/元字符不合法的清单直接拒绝执行（SEC-084-02）。
pub fn execute(leg: Leg, except: &[String], only: Option<&str>, format: OutputFormat) -> u8 {
    let manifest = match Manifest::load(Path::new(MANIFEST)) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let findings = manifest.verify();
    if !findings.is_empty() {
        for finding in &findings {
            eprintln!("error: {}", finding.message);
        }
        eprintln!(
            "error: 门禁清单自检未通过（{} 项），拒绝执行",
            findings.len()
        );
        return EXIT_USAGE;
    }
    let gates = match manifest.select_for_run(leg, except, only) {
        Ok(gates) => gates,
        Err(error) => {
            eprintln!("error: {error}");
            return EXIT_USAGE;
        }
    };
    if only.is_none() {
        for gate in manifest.for_leg(leg) {
            if except.iter().any(|skip| skip == &gate.id) {
                println!("- 跳过 {}（--except）", gate.id);
            }
        }
    }
    let mut ran = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for gate in gates {
        let Some((program, args)) = gate.run.split_first() else {
            eprintln!("error: {} 的 run 为空", gate.id);
            return EXIT_USAGE;
        };
        let minutes = gate.timeout_min.unwrap_or(10);
        let timeout = std::time::Duration::from_secs(u64::from(minutes).saturating_mul(60));
        println!("▶ {}（上限 {minutes} 分钟）", gate.id);
        let outcome = crate::proc::run_with_timeout(Path::new("."), program, args, timeout);
        ran = ran.saturating_add(1);
        match outcome {
            Ok(output) if output.success() => println!("✓ {}", gate.id),
            Ok(output) => {
                eprintln!("✗ {}（退出码 {:?}）", gate.id, output.code);
                let tail = output.stderr_tail();
                if !tail.is_empty() {
                    eprintln!("{tail}");
                }
                failed.push(gate.id.clone());
            }
            Err(error) => {
                eprintln!("✗ {}：{error}", gate.id);
                failed.push(gate.id.clone());
            }
        }
    }
    let summary = format!(
        "门禁执行完成：{} 条腿，跑 {} 条，失败 {} 条",
        leg.as_str(),
        ran,
        failed.len()
    );
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                json!({ "leg": leg.as_str(), "ran": ran, "failed": failed })
            );
        }
        OutputFormat::Human => {
            println!("{summary}");
            for id in &failed {
                println!("  失败：{id}");
            }
        }
    }
    if failed.is_empty() {
        sepctl_core::exit::EXIT_OK
    } else {
        sepctl_core::exit::EXIT_FAIL
    }
}

/// `gates.toml` 的位置：workspace 根下的 `tools/gates.toml`。
pub const MANIFEST: &str = "tools/gates.toml";

/// 执行 `sepctl gates`。
pub fn run(
    leg: Option<&str>,
    except: &[String],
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
            // 裸数组：matrix 用。`--except` 在这里过滤，而不是让 workflow 去调 jq——
            // Windows runner 不保证有 jq，一个缺失的外部命令会让整条腿的门禁全灭。
            // matrix_json 已经是 Value，不必再解析一次（多一层解析只会多一个失败点）。
            let mut value = manifest.matrix_json(parsed);
            if let Some(items) = value.as_array_mut() {
                items.retain(|item| {
                    let id = item["id"].as_str().unwrap_or_default();
                    !except.iter().any(|skip| skip == id)
                });
            }
            println!("{value}");
            sepctl_core::exit::EXIT_OK
        }
        OutputFormat::Human => {
            println!("{}", manifest.describe(parsed));
            sepctl_core::exit::EXIT_OK
        }
    }
}

/// `--verify`：条数 / `timeout_min` / 可执行文件白名单 / id 合法且唯一 / run 无 shell 元字符 / 腿非空。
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
