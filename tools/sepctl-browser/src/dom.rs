//! DOM 结构断言（ARCH §4.10 / `DoD` #9）。
//!
//! 四条：每页恰好 1 个 `h1`、1 个 `main`、`nav` 的可访问名互不相同、标题层级不跳级。
//!
//! **重复 id 不在这里重写**：`sepctl-core::audit::audit_file` 已经在守它（还有缺 alt、
//! 锚点可达等）。这里调它并把它的 error 折成 DOM 失败项——同一份判定只写一次，
//! 两处各写一份才是真正的漂移源。

use scraper::{Html, Selector};
use sepctl_core::audit::{AuditOptions, audit_file};
use sepctl_core::format::Level;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use url::Url;

/// 一条 DOM 失败。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DomFailure {
    /// 规则名（`h1_count` / `main_count` / `nav_names` / `heading_order` / audit 的 code）。
    pub rule: String,
    /// 人读说明。
    pub detail: String,
}

impl DomFailure {
    /// 序列化进报告。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "rule": self.rule, "detail": self.detail })
    }
}

/// 检查一段 HTML 文本。
#[must_use]
pub fn check_html(page_label: &str, html: &str, base: &Url) -> Vec<DomFailure> {
    let document = Html::parse_document(html);
    let mut failures: Vec<DomFailure> = Vec::new();

    // h1 恰好一个（404 由 audit 的豁免规则处理，这里沿用同一豁免口径）。
    if !page_label.ends_with("404.html") {
        let count = count(&document, "h1");
        if count != 1 {
            failures.push(DomFailure {
                rule: "h1_count".to_string(),
                detail: format!("h1 数量为 {count}，应为 1"),
            });
        }
    }

    // main 恰好一个。
    let mains = count(&document, "main");
    if mains != 1 {
        failures.push(DomFailure {
            rule: "main_count".to_string(),
            detail: format!("main 数量为 {mains}，应为 1"),
        });
    }

    // nav 的可访问名互不相同（同名 nav 会让屏幕阅读器的 landmark 列表失去区分度）。
    let mut names: Vec<String> = Vec::new();
    if let Ok(selector) = Selector::parse("nav") {
        for element in document.select(&selector) {
            let name = element
                .value()
                .attr("aria-label")
                .or_else(|| element.value().attr("aria-labelledby"))
                .unwrap_or_default()
                .trim()
                .to_string();
            names.push(name);
        }
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (index, name) in names.iter().enumerate() {
        if name.is_empty() {
            continue; // 无名 nav 由 axe 的 landmark 规则负责，这里不重复判。
        }
        if !seen.insert(name.clone()) {
            failures.push(DomFailure {
                rule: "nav_names".to_string(),
                detail: format!("nav #{index} 的可访问名与前面的重复：{name:?}"),
            });
        }
    }

    // 标题层级不跳级：任何级别 N>1 的标题之前必须出现过 N-1 级的标题。
    let mut levels: Vec<u32> = Vec::new();
    if let Ok(selector) = Selector::parse("h1, h2, h3, h4, h5, h6") {
        for element in document.select(&selector) {
            let name = element.value().name();
            if let Some(digit) = name.trim_start_matches('h').chars().next()
                && let Some(level) = digit.to_digit(10)
            {
                levels.push(level);
            }
        }
    }
    let mut seen_levels: BTreeSet<u32> = BTreeSet::new();
    for level in &levels {
        let previous = level.saturating_sub(1);
        if *level > 1 && !seen_levels.contains(&previous) {
            failures.push(DomFailure {
                rule: "heading_order".to_string(),
                detail: format!("出现 h{level} 但此前没有 h{previous}"),
            });
            break; // 一条足够，避免同一页刷几十条。
        }
        seen_levels.insert(*level);
    }

    // 复用 audit 的产物检查（重复 id / 缺 alt / 锚点等），只取 error。
    failures.extend(audit_failures(html, base));
    failures
}

/// 复用 `sepctl_core::audit`：把 HTML 写到临时文件后跑 `audit_file`。
///
/// 为什么走临时文件而不是给 audit 加"从字符串审计"的入口：audit 的 `local_exists`
/// 需要真实产物目录来判断"引用的本地文件是否存在"，脱离产物目录那一条就没意义了。
/// 这里只借它的**单页结构类**判定，所以用一个空的临时根即可（引用了不存在的资源
/// 会产生额外 error，故只保留与单页结构相关的码）。
fn audit_failures(html: &str, base: &Url) -> Vec<DomFailure> {
    let dir = std::env::temp_dir().join(format!(
        "sepctl-dom-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or_default(|delta| delta.as_nanos())
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        return Vec::new();
    }
    let file = dir.join("page.html");
    if std::fs::write(&file, html).is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return Vec::new();
    }
    let options = AuditOptions {
        site_dir: dir.clone(),
        base: base.clone(),
        expect_integrity: false,
    };
    let mut findings = Vec::new();
    audit_file(&options, &file, &mut findings);
    let _ = std::fs::remove_dir_all(&dir);

    // 只保留"单页结构"类的码：重复 id、缺 alt、缺 src、锚点。
    // 资源存在性依赖真实产物目录，这里没有，故丢弃对应码以免假红。
    findings
        .into_iter()
        .filter(|finding| finding.level == Level::Error)
        .filter(|finding| {
            matches!(
                finding.code.as_str(),
                "audit/duplicate-id" | "audit/img-alt" | "audit/img-src" | "audit/anchor"
            )
        })
        .map(|finding| DomFailure {
            rule: finding.code,
            detail: finding.message,
        })
        .collect()
}

/// 数标签个数。
fn count(document: &Html, selector: &str) -> usize {
    Selector::parse(selector)
        .ok()
        .map_or(0, |selector| document.select(&selector).count())
}

/// 检查一个产物文件。
#[must_use]
pub fn check_file(path: &Path, label: &str, base: &Url) -> Vec<DomFailure> {
    match std::fs::read(path) {
        Ok(bytes) => check_html(label, &String::from_utf8_lossy(&bytes), base),
        Err(error) => vec![DomFailure {
            rule: "read".to_string(),
            detail: format!("无法读取 {}：{error}", path.display()),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("http://127.0.0.1:8899/").expect("合法 base")
    }

    const GOOD: &str = r#"<html><body>
<nav aria-label="顶部导航">a</nav><nav aria-label="本页目录">b</nav>
<main><h1>标题</h1><h2>小节</h2><h3>更小</h3></main>
</body></html>"#;

    #[test]
    fn good_page_passes() {
        let failures = check_html("/demo/entry/", GOOD, &base());
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn detects_two_h1_and_zero_main() {
        let html = "<html><body><h1>a</h1><h1>b</h1></body></html>";
        let failures = check_html("/x/", html, &base());
        let rules: Vec<&str> = failures
            .iter()
            .map(|failure| failure.rule.as_str())
            .collect();
        assert!(rules.contains(&"h1_count"), "{rules:?}");
        assert!(rules.contains(&"main_count"), "{rules:?}");
    }

    #[test]
    fn detects_duplicate_nav_names() {
        let html = r#"<html><body>
<nav aria-label="目录">a</nav><nav aria-label="目录">b</nav>
<main><h1>t</h1></main></body></html>"#;
        let failures = check_html("/x/", html, &base());
        assert!(failures.iter().any(|failure| failure.rule == "nav_names"));
    }

    #[test]
    fn detects_heading_level_skips() {
        let html = "<html><body><main><h1>t</h1><h4>跳级</h4></main></body></html>";
        let failures = check_html("/x/", html, &base());
        assert!(
            failures
                .iter()
                .any(|failure| failure.rule == "heading_order")
        );
    }

    #[test]
    fn reuses_audit_for_missing_alt_and_duplicate_ids() {
        let html = r#"<html><body><main><h1>t</h1>
<img src="a.png"><div id="d"></div><div id="d"></div></main></body></html>"#;
        let failures = check_html("/x/", html, &base());
        let rules: Vec<&str> = failures
            .iter()
            .map(|failure| failure.rule.as_str())
            .collect();
        assert!(rules.contains(&"audit/img-alt"), "{rules:?}");
        assert!(rules.contains(&"audit/duplicate-id"), "{rules:?}");
    }

    #[test]
    fn four_zero_four_is_exempt_from_the_h1_rule() {
        let html = "<html><body><main><p>404</p></main></body></html>";
        let failures = check_html("/404.html", html, &base());
        assert!(!failures.iter().any(|failure| failure.rule == "h1_count"));
    }
}
