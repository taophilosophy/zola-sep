//! `sitemap-budget`：sitemap 条目数 → Zola 30k 拆分阈值预警。
//!
//! Zola 0.23.6 在 `sitemap::find_entries()` 的条目数达到 30,000 时自动拆分：改写
//! `sitemap.xml` 为索引（`split_sitemap_index.xml` 模板），条目分到 `sitemap1.xml`…。
//! 注意该阈值数的是 **Zola 内部条目**（未隐藏、render 的页面与分区，以及分页/taxonomy 页），
//! 不是主题自定义 `templates/sitemap.xml` 过滤 `extra.stub`/`extra.noindex` 之后的 `<loc>` 数；
//! 生产 SEP-CN 约 2,400 张 stub 被主题模板过滤，若按 `<loc>` 计数会系统性低估（约一半）。
//! 因此优先传入内容目录 `content/` 数内容条目（解析 front matter 的 hidden/render/draft），
//! 仅在没有内容目录时退回 `<loc>` 计数并在报告中注明来源。
//!
//! taxonomy 与分页产生的 sitemap 条目不在内容目录扫描范围内（当前主题不带 taxonomy 模板；
//! 若站点启用了它们，请把差额计入阈值）。提前在 80%（24,000）给 warn、达到 30,000 给 error；
//! 若已出现 `sitemap1.xml` 说明已经进入拆分态，直接报错。

use crate::Error;
use crate::format::{Finding, Level};
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Zola 自动拆分的阈值（`components/site/src/queue.rs` 的 `entries.len() < 30000`）。
pub const ZOLA_SPLIT_THRESHOLD: usize = 30_000;

/// 提前预警阈值：拆分阈值的 80%。
pub const WARN_THRESHOLD: usize = 24_000;

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 用于阈值判定的条目数：有内容目录时为内容条目估算，否则为 sitemap `<loc>` 数。
    pub entries: usize,
    /// `sitemap.xml` 里的 `<loc>` 条数（缺失或已拆分时为 0）。
    pub urls: usize,
    /// 阈值计数来源：`content` 或 `sitemap`。
    pub source: &'static str,
    /// 诊断。
    pub findings: Vec<Finding>,
}

impl Report {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == Level::Error)
    }
}

/// 检查 `public_dir` 的 sitemap；`content_dir` 存在时按内容条目计数（Zola 拆分口径）。
///
/// # Errors
///
/// 读取 `content/` 下的内容条目或 `sitemap.xml` 失败时返回错误。
pub fn check(public_dir: &Path, content_dir: Option<&Path>) -> Result<Report, Error> {
    let content_entries = match content_dir {
        Some(dir) if dir.is_dir() => Some(count_content_entries(dir)?),
        _ => None,
    };
    let source = if content_entries.is_some() {
        "content"
    } else {
        "sitemap"
    };
    let sitemap = public_dir.join("sitemap.xml");
    if !sitemap.is_file() {
        return Ok(Report {
            entries: content_entries.unwrap_or(0),
            urls: 0,
            source,
            findings: vec![Finding::warn(
                "sitemap/missing",
                format!(
                    "{} 不存在：站点未生成 sitemap（generate_sitemap = false？），跳过 30k 阈值检查",
                    sitemap.display()
                ),
            )],
        });
    }

    let split = public_dir.join("sitemap1.xml");
    if split.is_file() {
        return Ok(Report {
            entries: content_entries.unwrap_or(0),
            urls: 0,
            source,
            findings: vec![Finding::error(
                "sitemap/split",
                format!(
                    "站点条目数达到 Zola 拆分阈值（≥{ZOLA_SPLIT_THRESHOLD}）：已出现 sitemap1.xml，sitemap.xml 变为索引；主题自定义 sitemap.xml 与 sitemap_stylesheet 需同步改造为 split_sitemap_index.xml 口径"
                ),
            )],
        });
    }

    let text = std::fs::read_to_string(&sitemap).map_err(|error| Error::io(&sitemap, error))?;
    let urls = text.matches("<loc>").count();
    let entries = content_entries.unwrap_or(urls);
    let mut findings = Vec::new();
    if entries >= ZOLA_SPLIT_THRESHOLD {
        findings.push(Finding::error(
            "sitemap/threshold",
            format!(
                "sitemap 条目数 {entries}（来源 {source}）达到 {ZOLA_SPLIT_THRESHOLD}（≥）：下一次构建 Zola 会启用 sitemap 拆分，请先改造主题 sitemap 模板"
            ),
        ));
    } else if entries >= WARN_THRESHOLD {
        findings.push(Finding::warn(
            "sitemap/approaching",
            format!(
                "sitemap 条目数 {entries}（来源 {source}）已超过预警线 {WARN_THRESHOLD}（拆分阈值 {ZOLA_SPLIT_THRESHOLD} 的 80%），请安排主题拆分口径改造"
            ),
        ));
    }
    Ok(Report {
        entries,
        urls,
        source,
        findings,
    })
}

/// 按 Zola `find_entries` 的页面/分区口径统计 `content/` 下的条目数：
/// 递归扫描 `.md`，跳过 front matter 声明 `hidden = true`、`render = false`、`draft = true`
/// 的文件；其余页面与分区（`_index*.md`）各计一条。只读取文件头部 8 KiB 解析 front matter。
fn count_content_entries(content_dir: &Path) -> Result<usize, Error> {
    let mut files = Vec::new();
    collect_md_files(content_dir, &mut files)?;
    let mut count = 0usize;
    for file in files {
        if is_indexed_entry(&file)? {
            count = count.saturating_add(1);
        }
    }
    Ok(count)
}

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Error> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|error| Error::io(dir, error))?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let file_type = entry.file_type().map_err(|error| Error::io(&path, error))?;
        if file_type.is_dir() {
            collect_md_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
    Ok(())
}

fn is_indexed_entry(path: &Path) -> Result<bool, Error> {
    let mut file = std::fs::File::open(path).map_err(|error| Error::io(path, error))?;
    let mut buffer = vec![0u8; 8192];
    let read = file
        .read(&mut buffer)
        .map_err(|error| Error::io(path, error))?;
    buffer.truncate(read);
    let text = String::from_utf8_lossy(&buffer);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let (delimiter, rest) = if let Some(rest) = text.strip_prefix("+++\n") {
        ("+++", rest)
    } else if let Some(rest) = text.strip_prefix("+++\r\n") {
        ("+++", rest)
    } else if let Some(rest) = text.strip_prefix("---\n") {
        ("---", rest)
    } else if let Some(rest) = text.strip_prefix("---\r\n") {
        ("---", rest)
    } else {
        return Ok(true);
    };
    let mut hidden = false;
    let mut render = true;
    let mut draft = false;
    for line in rest.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim() == delimiter {
            break;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let value = value.split('#').next().unwrap_or("").trim();
        match key.trim() {
            "hidden" if value == "true" => hidden = true,
            "render" if value == "false" => render = false,
            "draft" if value == "true" => draft = true,
            _ => {}
        }
    }
    Ok(!hidden && render && !draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-sitemap-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    fn write_sitemap(dir: &Path, urls: usize) {
        let mut text = String::from("<?xml version=\"1.0\"?><urlset>");
        for index in 0..urls {
            let _ = write!(text, "<url><loc>https://example.com/{index}/</loc></url>");
        }
        text.push_str("</urlset>");
        std::fs::write(dir.join("sitemap.xml"), text).expect("写 sitemap");
    }

    fn write_content(dir: &Path, entries: usize, hidden: usize, rendered_off: usize) {
        std::fs::create_dir_all(dir).expect("建 content");
        for index in 0..entries {
            std::fs::write(
                dir.join(format!("p{index}.md")),
                format!("+++\ntitle = \"P{index}\"\n+++\nbody\n"),
            )
            .expect("写页面");
        }
        for index in 0..hidden {
            std::fs::write(
                dir.join(format!("h{index}.md")),
                format!("+++\ntitle = \"H{index}\"\nhidden = true\n+++\nbody\n"),
            )
            .expect("写隐藏页");
        }
        for index in 0..rendered_off {
            std::fs::write(
                dir.join(format!("r{index}.md")),
                format!("+++\ntitle = \"R{index}\"\nrender = false\n+++\nbody\n"),
            )
            .expect("写不渲染页");
        }
    }

    #[test]
    fn below_warn_threshold_passes() {
        let dir = temp_dir("ok");
        write_sitemap(&dir, 10);
        let report = check(&dir, None).expect("检查");
        assert!(!report.has_errors());
        assert!(report.findings.is_empty());
        assert_eq!(report.urls, 10);
        assert_eq!(report.entries, 10);
        assert_eq!(report.source, "sitemap");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_entries_drive_threshold_not_filtered_loc() {
        let public = temp_dir("content-public");
        let content = temp_dir("content-src");
        write_sitemap(&public, 5);
        write_content(&content, 10, 3, 2);
        let report = check(&public, Some(&content)).expect("检查");
        assert_eq!(report.urls, 5);
        assert_eq!(report.entries, 10);
        assert_eq!(report.source, "content");
        assert!(!report.has_errors());
        let _ = std::fs::remove_dir_all(&public);
        let _ = std::fs::remove_dir_all(&content);
    }

    #[test]
    fn approaching_threshold_warns_only() {
        let dir = temp_dir("warn");
        write_sitemap(&dir, 1);
        let content = temp_dir("warn-content");
        write_content(&content, WARN_THRESHOLD, 0, 0);
        let report = check(&dir, Some(&content)).expect("检查");
        assert!(!report.has_errors());
        assert_eq!(report.entries, WARN_THRESHOLD);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "sitemap/approaching"),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&content);
    }

    #[test]
    fn threshold_errors() {
        let dir = temp_dir("err");
        write_sitemap(&dir, 1);
        let content = temp_dir("err-content");
        write_content(&content, ZOLA_SPLIT_THRESHOLD, 0, 0);
        let report = check(&dir, Some(&content)).expect("检查");
        assert!(report.has_errors());
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "sitemap/threshold"),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&content);
    }

    #[test]
    fn split_sitemap_is_an_error() {
        let dir = temp_dir("split");
        write_sitemap(&dir, 1);
        std::fs::write(dir.join("sitemap1.xml"), "<urlset/>").expect("写拆分页");
        let report = check(&dir, None).expect("检查");
        assert!(report.has_errors());
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "sitemap/split"),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_sitemap_only_warns() {
        let dir = temp_dir("missing");
        let report = check(&dir, None).expect("检查");
        assert!(!report.has_errors());
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "sitemap/missing"),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
