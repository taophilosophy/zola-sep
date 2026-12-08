//! zola-sep 产物审计（维护侧工具，使用者不需要 Rust）。
//!
//! 检查 `public/` 的下列回归点：
//! - 脚本与样式等主题资源不得指向站外（显式配置的 Google Analytics 除外）；
//! - 正文图片的站外引用只告警，不阻断；
//! - 引用的本地文件必须真实存在（Linux 区分大小写）；
//! - 图片必须有 alt 属性；
//! - 每页恰好一个 h1（404 页面豁免：它按语言列出多个区块）；
//! - id 不重复，页内锚点必须能落到目标元素；
//! - `--expect-integrity` 时本地样式表与脚本必须带 integrity。
//!
//! 用法：
//!   cargo run --manifest-path tools/audit/Cargo.toml -- public \
//!     [--base-url https://example.com/] [--expect-integrity]
//!
//! base_url 默认从 `public/../zola.toml` 的 `base_url` 读取，读不到按 `/` 处理。

use scraper::{Html, Selector};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use url::Url;

#[derive(Debug)]
struct Options {
    site_dir: PathBuf,
    base: Url,
    expect_integrity: bool,
}

#[derive(Default)]
struct Reports {
    errors: Vec<String>,
    warnings: Vec<String>,
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };

    let mut reports = Reports::default();
    let mut files = Vec::new();
    collect_html(&options.site_dir, &mut files);
    files.sort();

    if files.is_empty() {
        eprintln!("error: 没有找到 HTML 产物：{}", options.site_dir.display());
        return ExitCode::FAILURE;
    }

    for file in &files {
        audit_file(&options, file, &mut reports);
    }

    for warning in &reports.warnings {
        eprintln!("warn: {warning}");
    }
    for error in &reports.errors {
        eprintln!("error: {error}");
    }
    if !reports.errors.is_empty() {
        eprintln!("\n产物审计失败：{} 项错误，{} 项告警", reports.errors.len(), reports.warnings.len());
        return ExitCode::FAILURE;
    }

    println!(
        "产物审计通过：{} 个 HTML，{} 项告警",
        files.len(),
        reports.warnings.len()
    );
    ExitCode::SUCCESS
}

fn parse_args() -> Result<Option<Options>, String> {
    let mut site_dir = PathBuf::from("public");
    let mut base_arg: Option<String> = None;
    let mut expect_integrity = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                println!(
                    "用法: sep-theme-audit [public] [--base-url URL] [--expect-integrity]"
                );
                return Ok(None);
            }
            "--base-url" => {
                index += 1;
                let value = args.get(index).ok_or("--base-url 缺少参数")?;
                base_arg = Some(value.clone());
            }
            "--expect-integrity" => expect_integrity = true,
            other if other.starts_with('-') => return Err(format!("未知参数：{other}")),
            other => site_dir = PathBuf::from(other),
        }
        index += 1;
    }

    let base = match base_arg {
        Some(value) => Url::parse(&value).map_err(|error| format!("base_url 不合法：{error}"))?,
        None => read_base_url(&site_dir).unwrap_or_else(|| {
            Url::parse("http://localhost/").expect("内置 base_url 必须合法")
        }),
    };

    Ok(Some(Options {
        site_dir,
        base,
        expect_integrity,
    }))
}

/// 从站点根 `zola.toml` 读取 base_url；找不到时返回 None。
fn read_base_url(site_dir: &Path) -> Option<Url> {
    let config = site_dir.parent()?.join("zola.toml");
    let text = std::fs::read_to_string(config).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("base_url") {
            let rest = rest.trim_start();
            let rest = rest.strip_prefix('=')?.trim();
            let value = rest.trim_matches('"');
            if let Ok(url) = Url::parse(value) {
                return Some(url);
            }
        }
    }
    None
}

fn collect_html(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_html(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "html") {
            out.push(path);
        }
    }
}

fn audit_file(options: &Options, file: &Path, reports: &mut Reports) {
    let Ok(text) = std::fs::read_to_string(file) else {
        reports.errors.push(format!("{}: 无法读取", rel(options, file)));
        return;
    };
    let document = Html::parse_document(&text);
    let page = rel(options, file);

    let mut ids: HashSet<String> = HashSet::new();
    let mut duplicate_ids: HashSet<String> = HashSet::new();
    if let Ok(selector) = Selector::parse("[id]") {
        for element in document.select(&selector) {
            if let Some(id) = element.value().attr("id") {
                if id.is_empty() {
                    continue;
                }
                if !ids.insert(id.to_string()) {
                    duplicate_ids.insert(id.to_string());
                }
            }
        }
    }
    for id in duplicate_ids {
        reports.errors.push(format!("{page}: id 重复：{id}"));
    }

    audit_assets(options, &document, &page, reports);
    audit_images(options, &document, &page, reports);
    audit_headings(&document, &page, reports);
    audit_anchors(&document, &page, &ids, reports);
}

fn audit_assets(options: &Options, document: &Html, page: &str, reports: &mut Reports) {
    let check = |selector_str: &str,
                     attr: &str,
                     report_external: bool,
                     reports: &mut Reports| {
        let Ok(selector) = Selector::parse(selector_str) else {
            return;
        };
        for element in document.select(&selector) {
            let Some(raw) = element.value().attr(attr) else {
                continue;
            };
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') || raw.starts_with("data:") {
                continue;
            }
            match classify(options, raw) {
                Target::External(host) => {
                    if report_external && !allowed_external(&host) {
                        reports.errors.push(format!(
                            "{page}: 主题资源指向站外：{raw}"
                        ));
                    }
                }
                Target::Local(path) => {
                    if !local_exists(options, &path) {
                        reports.errors.push(format!("{page}: 本地资源不存在：{raw}"));
                    }
                }
            }
        }
    };

    check("script[src]", "src", true, reports);
    check("link[rel=stylesheet][href]", "href", true, reports);

    if options.expect_integrity {
        if let Ok(selector) = Selector::parse("script[src], link[rel=stylesheet][href]") {
            for element in document.select(&selector) {
                let raw = element
                    .value()
                    .attr("src")
                    .or_else(|| element.value().attr("href"))
                    .unwrap_or_default()
                    .trim();
                if raw.is_empty() || raw.starts_with("data:") {
                    continue;
                }
                if matches!(classify(options, raw), Target::Local(_))
                    && element.value().attr("integrity").is_none()
                {
                    reports
                        .errors
                        .push(format!("{page}: 本地资源缺少 integrity：{raw}"));
                }
            }
        }
    }
}

fn audit_images(options: &Options, document: &Html, page: &str, reports: &mut Reports) {
    let Ok(selector) = Selector::parse("img") else {
        return;
    };
    for element in document.select(&selector) {
        if element.value().attr("alt").is_none() {
            reports
                .errors
                .push(format!("{page}: img 缺少 alt 属性"));
        }
        let Some(src) = element.value().attr("src") else {
            reports.errors.push(format!("{page}: img 缺少 src 属性"));
            continue;
        };
        let src = src.trim();
        if src.is_empty() || src.starts_with("data:") {
            continue;
        }
        match classify(options, src) {
            Target::External(host) => {
                reports
                    .warnings
                    .push(format!("{page}: 图片来自站外：{src}（{host}）"));
            }
            Target::Local(path) => {
                if !local_exists(options, &path) {
                    reports.errors.push(format!("{page}: 图片不存在：{src}"));
                }
            }
        }
    }
}

fn audit_headings(document: &Html, page: &str, reports: &mut Reports) {
    // 404 页面按语言列出多个区块，故意没有 h1。
    if page.ends_with("404.html") {
        return;
    }
    let Ok(selector) = Selector::parse("h1") else {
        return;
    };
    let count = document.select(&selector).count();
    if count != 1 {
        reports
            .errors
            .push(format!("{page}: h1 数量为 {count}，应为 1"));
    }
}

fn audit_anchors(document: &Html, page: &str, ids: &HashSet<String>, reports: &mut Reports) {
    let Ok(selector) = Selector::parse("a[href^='#']") else {
        return;
    };
    for element in document.select(&selector) {
        let Some(href) = element.value().attr("href") else {
            continue;
        };
        let target = href.trim_start_matches('#');
        if target.is_empty() || target == "top" {
            continue;
        }
        if !ids.contains(target) {
            reports
                .errors
                .push(format!("{page}: 页内锚点找不到目标：#{target}"));
        }
    }
}

enum Target {
    Local(String),
    External(String),
}

fn classify(options: &Options, raw: &str) -> Target {
    if let Ok(url) = Url::parse(raw) {
        if url.scheme() == "http" || url.scheme() == "https" {
            let same_host = url.host_str() == options.base.host_str();
            if same_host {
                return Target::Local(url.path().to_string());
            }
            return Target::External(url.host_str().unwrap_or_default().to_string());
        }
        return Target::External(format!("{}:", url.scheme()));
    }
    // 相对路径：/foo、foo、../foo
    let path = raw.split(['?', '#']).next().unwrap_or_default();
    Target::Local(path.to_string())
}

fn local_exists(options: &Options, path: &str) -> bool {
    let base_path = options.base.path().trim_end_matches('/');
    let path = if let Some(stripped) = path.strip_prefix(base_path) {
        stripped
    } else {
        path
    };
    let path = path.trim_start_matches('/');
    let mut target = options.site_dir.join(path);
    if path.is_empty() || path.ends_with('/') {
        target.push("index.html");
    } else if target.is_dir() {
        target.push("index.html");
    }
    target.is_file()
}

fn allowed_external(host: &str) -> bool {
    matches!(
        host,
        "www.googletagmanager.com" | "google-analytics.com" | "www.google-analytics.com"
    ) || host.ends_with(".google-analytics.com")
}

fn rel(options: &Options, file: &Path) -> String {
    file.strip_prefix(&options.site_dir)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}
