//! `version-check`：CHANGELOG / CITATION 的版本一致性。
//!
//! 版本号散落在三个文件里，靠人同步迟早分叉。这里只读文本、不依赖 git tag
//! （tag 是发布动作，本地未必存在），把"发布前发现不一致"提前到门禁里。

use sepctl_core::format::{Finding, OutputFormat, Reporter};
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl version-check`。
pub fn run(changelog: Option<&Path>, citation: Option<&Path>, format: OutputFormat) -> u8 {
    let changelog_path = changelog.unwrap_or(Path::new("CHANGELOG.md"));
    let citation_path = citation.unwrap_or(Path::new("CITATION.cff"));
    let mut reporter = Reporter::new(format);
    let changelog_version = match read_changelog(changelog_path) {
        Ok(version) => Some(version),
        Err(error) => {
            reporter.push(Finding::error("version/changelog", error));
            None
        }
    };
    let citation_version = match read_citation(citation_path) {
        Ok(version) => Some(version),
        Err(error) => {
            reporter.push(Finding::error("version/citation", error));
            None
        }
    };
    if let (Some(left), Some(right)) = (&changelog_version, &citation_version) {
        if left != right {
            reporter.push(Finding::error(
                "version/mismatch",
                format!("版本不一致：CHANGELOG 是 {left}，CITATION.cff 是 {right}"),
            ));
        }
    }
    // finish() 会消费 reporter 并写 JSON，所以最终版本串必须在那之前取好；
    // 这里 clone 而不是 move，避免把 Option<String> 借走后又拿去序列化。
    let version = changelog_version
        .clone()
        .or_else(|| citation_version.clone())
        .unwrap_or_default();
    reporter.finish(
        &format!("版本一致：{version}"),
        &format!("\n版本校验失败：{} 项", reporter.error_count()),
        Some(json!({
            "changelog": changelog_version,
            "citation": citation_version,
        })),
    )
}

fn read_changelog(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## [") {
            if let Some(end) = rest.find(']') {
                let version = &rest[..end];
                if version
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
                {
                    return Ok(version.to_string());
                }
            }
        }
    }
    Err(format!("{} 里找不到 `## [x.y.z]` 段", path.display()))
}

fn read_citation(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("version:") {
            let version = value.trim().trim_matches('"').to_string();
            if !version.is_empty() {
                return Ok(version);
            }
        }
    }
    Err(format!("{} 里找不到 `version:` 字段", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_first_released_section() {
        let dir = std::env::temp_dir().join(format!("sepctl-ver-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建目录");
        let path = dir.join("CHANGELOG.md");
        std::fs::write(&path, "# Changelog\n\n## [2.0.0] - 2026-12-13\n\n- x\n").expect("写");
        assert_eq!(read_changelog(&path).expect("读"), "2.0.0");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reads_citation_version() {
        let dir = std::env::temp_dir().join(format!("sepctl-cff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建目录");
        let path = dir.join("CITATION.cff");
        std::fs::write(&path, "cff-version: 1.2.0\nversion: 2.0.0\n").expect("写");
        assert_eq!(read_citation(&path).expect("读"), "2.0.0");
        std::fs::remove_dir_all(&dir).ok();
    }
}
