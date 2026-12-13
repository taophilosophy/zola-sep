//! `metrics`：产物体积度量与清单；`budgets`：预算判定。
//!
//! 两者都不需要浏览器，也不该需要——它们是"发版前的体检数字"，
//! 应当在最快的门禁里跑，而不是排在全量浏览器测试后面。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::metrics::{self, Metrics};
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl metrics`。
pub fn run(
    root: &Path,
    manifest: Option<&Path>,
    exclude_pagefind: bool,
    format: OutputFormat,
) -> u8 {
    let mut measured = match metrics::collect(root) {
        Ok(measured) => measured,
        Err(error) => {
            eprintln!("error: {error}");
            return EXIT_FAIL;
        }
    };
    if exclude_pagefind {
        // 搜索索引是按内容规模算的，跟主题体积无关；做"主题瘦身"对比时要能排掉。
        measured.total = measured.total.saturating_sub(measured.pagefind);
        measured.pagefind = 0;
    }

    if let Some(path) = manifest {
        let entries = match metrics::manifest(root) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("error: {error}");
                return EXIT_FAIL;
            }
        };
        let payload = json!({
            "files": entries.iter().map(|(path, size)| json!({ "path": path, "bytes": size })).collect::<Vec<_>>(),
        });
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = std::fs::create_dir_all(parent) {
                    eprintln!("error: 建目录 {} 失败：{error}", parent.display());
                    return EXIT_FAIL;
                }
            }
        }
        let body = match serde_json::to_string_pretty(&payload) {
            Ok(body) => body,
            Err(error) => {
                eprintln!("error: 序列化清单失败：{error}");
                return EXIT_FAIL;
            }
        };
        if let Err(error) = std::fs::write(path, body) {
            eprintln!("error: 写 {} 失败：{error}", path.display());
            return EXIT_FAIL;
        }
    }

    match format {
        OutputFormat::Json => println!("{}", measured.to_json()),
        OutputFormat::Human => {
            println!(
                "产物 {} 个文件 / {:.2} MB",
                measured.files,
                measured.total_mb()
            );
            println!(
                "  主题 CSS {:.0} KB（gzip {:.0} KB）  JS {:.0} KB（gzip {:.0} KB）",
                measured.css as f64 / 1024.0,
                measured.css_gzip_kb(),
                measured.js as f64 / 1024.0,
                measured.js_gzip_kb()
            );
            println!(
                "  字体 {:.2} MB  MathJax {:.2} MB  Pagefind {:.2} MB  HTML {:.0} KB",
                measured.fonts_mb(),
                measured.mathjax_mb(),
                measured.pagefind as f64 / 1_048_576.0,
                measured.html as f64 / 1024.0
            );
        }
    }
    EXIT_OK
}

/// 执行 `sepctl budgets`。
pub fn run_budgets(
    root: &Path,
    budgets_path: Option<&Path>,
    metrics_path: Option<&Path>,
    format: OutputFormat,
) -> u8 {
    let path = budgets_path.unwrap_or(Path::new("budgets.toml"));
    let budgets = match metrics::load(path) {
        Ok(budgets) => budgets,
        Err(error) => {
            eprintln!("error: {error}");
            return EXIT_USAGE;
        }
    };
    let measured: Metrics = if let Some(metrics_path) = metrics_path {
        match read_metrics(metrics_path) {
            Ok(measured) => measured,
            Err(error) => {
                eprintln!("error: {error}");
                return EXIT_FAIL;
            }
        }
    } else {
        match metrics::collect(root) {
            Ok(measured) => measured,
            Err(error) => {
                eprintln!("error: {error}");
                return EXIT_FAIL;
            }
        }
    };

    let violations = metrics::check(&measured, &budgets.budgets);
    let mut reporter = Reporter::new(format);
    for violation in &violations {
        reporter.push(sepctl_core::format::Finding::error(
            format!("budget/{}", violation.key),
            violation.message(),
        ));
    }
    let ok_line = format!(
        "预算通过：{} 项（总量 {:.2} MB，主题 JS gzip {:.0} KB，CSS gzip {:.0} KB）",
        count_limits(&budgets.budgets),
        measured.total_mb(),
        measured.js_gzip_kb(),
        measured.css_gzip_kb()
    );
    let fail_line = format!("\n预算失败：{} 项超限", violations.len());
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "violations": violations.iter().map(|violation| json!({
                "key": violation.key,
                "actual": violation.actual,
                "limit": violation.limit,
                "unit": violation.unit,
            })).collect::<Vec<_>>(),
            "metrics": measured.to_json(),
        })),
    )
}

fn count_limits(items: &metrics::BudgetItems) -> usize {
    [
        items.js_gzip_kb,
        items.css_gzip_kb,
        items.critical_css_gzip_kb,
        items.fonts_mb,
        items.mathjax_mb,
        items.total_mb,
    ]
    .iter()
    .filter(|item| item.is_some())
    .count()
}

/// 从 `metrics --format json` 的输出里还原度量。
fn read_metrics(path: &Path) -> Result<Metrics, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("{} 不是合法 JSON：{error}", path.display()))?;
    let number = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0)
    };
    Ok(Metrics {
        files: value
            .get("files")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as usize,
        total: (number("total_mb") * 1_048_576.0) as u64,
        html: (number("html_kb") * 1024.0) as u64,
        css: (number("css_kb") * 1024.0) as u64,
        css_gzip: (number("css_gzip_kb") * 1024.0) as u64,
        js: (number("js_kb") * 1024.0) as u64,
        js_gzip: (number("js_gzip_kb") * 1024.0) as u64,
        fonts: (number("fonts_mb") * 1_048_576.0) as u64,
        images: (number("images_kb") * 1024.0) as u64,
        mathjax: (number("mathjax_mb") * 1_048_576.0) as u64,
        pagefind: (number("pagefind_mb") * 1_048_576.0) as u64,
    })
}
