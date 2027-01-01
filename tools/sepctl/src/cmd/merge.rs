//! `browser-merge`：把分片报告合并成一份。
//!
//! 不放在 `browser` 下面，是为了**不依赖浏览器特性**：CI 的聚合作业只需要拼
//! JSON，为它编一份 chromiumoxide 毫无道理，也让"聚合作业挂了"与"浏览器起不来"
//! 这两件事混在同一个二进制开关上。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK};
use sepctl_core::format::OutputFormat;
use sepctl_core::report_merge;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// 执行 `sepctl browser-merge`。
pub fn run(files: &[PathBuf], out: &Path, format: OutputFormat) -> u8 {
    let merged = match report_merge::merge(files) {
        Ok(merged) => merged,
        Err(error) => {
            eprintln!("error: {error}");
            return EXIT_FAIL;
        }
    };
    let json_path = out.with_extension("json");
    let md_path = out.with_extension("summary.md");
    let junit_path = out.with_extension("junit.xml");
    for (path, body) in [
        (
            &json_path,
            serde_json::to_string_pretty(&merged.report).unwrap_or_default(),
        ),
        (&md_path, merged.summary_md()),
        (&junit_path, merged.junit_xml()),
    ] {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            eprintln!("error: 建目录 {} 失败：{error}", parent.display());
            return EXIT_FAIL;
        }
        if let Err(error) = std::fs::write(path, body) {
            eprintln!("error: 写 {} 失败：{error}", path.display());
            return EXIT_FAIL;
        }
    }
    let summary = merged.report.get("summary");
    match format {
        OutputFormat::Json => {
            println!("{}", json!({ "merged": summary, "out": out }));
        }
        OutputFormat::Human => {
            println!(
                "合并完成：{} 次加载，{} 次失败（分片 {} 份）",
                summary
                    .and_then(|value| value.get("loads"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                summary
                    .and_then(|value| value.get("failed"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                merged
                    .report
                    .get("shards")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len)
            );
            println!("  {}", json_path.display());
            println!("  {}", md_path.display());
            println!("  {}", junit_path.display());
        }
    }
    EXIT_OK
}
