//! `weights`：开关 → 页面下载量表（specs/086 T-28）。
//!
//! 两种模式：
//!   * 默认：打印表格（给人看）或 JSON（`--format json`）；
//!   * `--update-docs`：把表写回 `content/docs/reference.md` 的 `switch-weights` 标记段。
//!
//! 手写这张表会立刻漂移，所以 `theme-contract` 的 E17 拿生成结果与文档比对：
//! 段内与当前模板不符即红，提示用 `--update-docs` 重生成。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::weights;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl weights [--update-docs] [--root DIR]`。
pub fn run(update_docs: bool, root: Option<&Path>, format: OutputFormat) -> u8 {
    let root = root.unwrap_or(Path::new("."));
    let report = match weights::measure(root) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let table = weights::render_table(&report);
    if update_docs {
        match update_doc(root, &table) {
            Ok(message) => println!("{message}"),
            Err(message) => {
                eprintln!("error: {message}");
                return sepctl_core::exit::EXIT_FAIL;
            }
        }
    }

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    // 表格本身走 stdout（json 模式除外——那里 stdout 只能有一个 JSON 对象）。
    if format == OutputFormat::Human && !update_docs {
        print!("{table}");
    }
    let ok_line = format!(
        "开关体积表：{} 行（基础 + {} 个开关）",
        report.rows.len(),
        report.rows.len().saturating_sub(1)
    );
    let fail_line = format!("\n开关体积表失败：{} 项", reporter.error_count());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "rows": report.rows.iter().map(|row| json!({
                "switch": row.name,
                "js_bytes": row.js.bytes,
                "js_gzip": row.js.gzip,
                "css_bytes": row.css.bytes,
                "css_gzip": row.css.gzip,
                "files": row.js.files.iter().chain(row.css.files.iter()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })),
    )
}

/// 把表写进 `content/docs/reference.md` 的标记段；只替换标记之间，标记外一字不动。
fn update_doc(root: &Path, table: &str) -> Result<String, String> {
    let path = root.join("content").join("docs").join("reference.md");
    let doc = std::fs::read_to_string(&path)
        .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
    if weights::weights_section(&doc).is_none() {
        return Err(missing_markers(&path));
    }
    let start_index = doc
        .find(weights::WEIGHTS_START)
        .ok_or_else(|| missing_markers(&path))?;
    let start = start_index
        .checked_add(weights::WEIGHTS_START.len())
        .ok_or_else(|| missing_markers(&path))?;
    let rest = doc.get(start..).ok_or_else(|| missing_markers(&path))?;
    let end = rest
        .find(weights::WEIGHTS_END)
        .ok_or_else(|| missing_markers(&path))?;
    let prefix = doc.get(..start).ok_or_else(|| missing_markers(&path))?;
    let suffix = rest.get(end..).ok_or_else(|| missing_markers(&path))?;
    let replacement = format!("\n{table}\n");
    let updated = format!("{prefix}{replacement}{suffix}");
    std::fs::write(&path, updated)
        .map_err(|error| format!("写 {} 失败：{error}", path.display()))?;
    Ok(format!("已更新 {} 的开关体积表", path.display()))
}

/// 缺少或被破坏的 switch-weights 标记错误文本。
fn missing_markers(path: &Path) -> String {
    format!(
        "{} 缺少 switch-weights 标记（{} … {}）",
        path.display(),
        weights::WEIGHTS_START,
        weights::WEIGHTS_END
    )
}
