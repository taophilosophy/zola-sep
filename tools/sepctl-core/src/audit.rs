//! 产物审计：检查 `public/` 的结构与资源回归（迁移自 `tools/audit/src/main.rs`，整 crate 并入）。
//!
//! 7 类检查原样搬（语义**不得弱化**）：
//!   1. 脚本与样式等主题资源不得指向站外（显式配置的 Google Analytics 除外）；
//!   2. 引用的本地文件必须真实存在（Linux 区分大小写）；
//!   3. 正文图片的站外引用只告警，不阻断；
//!   4. 图片必须有 alt 属性；
//!   5. 每页恰好一个 h1（404 页面豁免：它按语言列出多个区块）；
//!   6. id 不重复；
//!   7. 页内锚点必须能落到目标元素。
//!
//! 外加 `--expect-integrity` 时本地样式表与脚本必须带 integrity。
//!
//! 迁移时只做了三件事：把 `Options`/`Reports`/`classify`/`local_exists`/`allowed_external`
//! 下沉为纯函数并显式传参（`base: &Url`、`site_dir: &Path`）；去掉 `parse_args` 与
//! `read_base_url` 里与 clap 重叠的部分；给每类检查补 `#[test]`。
//! 判定口径、错误消息、告警/错误的输出顺序全部保持原样。

use crate::Error;
use crate::format::Finding;
use crate::sitecheck::{contained_existing_file, percent_decode, safe_relative_path};
use scraper::{Html, Selector};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use url::Url;

/// Zola 自己生成到**输出根**、模板拿不到 `get_hash` 的资源文件名（ARCH §9-3）。
///
/// 为什么需要白名单：开启 `[markdown.highlighting] style = "class"` 后，Zola 会把
/// `giallo-light.css` / `giallo-dark.css` 写到输出目录根，它们不在 `static/` 里，
/// Tera 的 `get_hash` 摸不到，模板无法为它们生成 `integrity`。若不给例外，
/// `--expect-integrity` 会与 P1-11 的语法高亮要求直接冲突。
///
/// 为什么写死在代码里而不是外部配置：白名单一旦变成可编辑的数据文件，
/// 就会有人顺手把别的资源也加进去，"本地样式表必须带 SRI"这条门禁就名存实亡了。
/// 这里是本文件唯一允许的例外清单，新增条目必须同时更新 ARCH §9-3 与 README。
const ZOLA_GENERATED_ASSETS: &[&str] = &["giallo.css", "giallo-light.css", "giallo-dark.css"];

/// Zola/Pagefind 生成到输出根、同样无法带 SRI 的子目录前缀。
const ZOLA_GENERATED_DIRS: &[&str] = &["pagefind"];

/// 审计参数。
#[derive(Debug, Clone)]
pub struct AuditOptions {
    /// 产物目录（`public/`）。
    pub site_dir: PathBuf,
    /// 站点 `base_url，用于把绝对` URL 归一成本地路径。
    pub base: Url,
    /// 是否要求本地资源带 integrity。
    pub expect_integrity: bool,
}

impl AuditOptions {
    /// 以产物目录构造，`base` 取 `zola.toml` 或 `http://localhost/`。
    #[must_use]
    pub fn new(site_dir: impl Into<PathBuf>, expect_integrity: bool) -> Self {
        let site_dir = site_dir.into();
        let base = read_base_url(&site_dir).unwrap_or_else(localhost_base);
        Self {
            site_dir,
            base,
            expect_integrity,
        }
    }

    /// 覆盖 `base_url；非法时返回给人看的原因（子命令据此以` `2` 退出）。
    ///
    /// 之所以把 `Url` 留在这里而不是让 `sepctl` 直接用 `url` crate：
    /// bin 层不该为了一个解析动作多背一个直接依赖，URL 语义也只在这一层定义一次。
    ///
    /// # Errors
    ///
    /// `raw` 不是合法 URL 时返回解析错误文本。
    pub fn set_base_url(&mut self, raw: &str) -> Result<(), String> {
        match Url::parse(raw) {
            Ok(url) => {
                self.base = url;
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

/// 审计结果。
#[derive(Debug, Clone)]
pub struct AuditReport {
    /// 被审计的 HTML 数量。
    pub html_count: usize,
    /// 全部诊断。
    pub findings: Vec<Finding>,
}

impl AuditReport {
    /// error 条数。
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == crate::format::Level::Error)
            .count()
    }

    /// warn 条数。
    #[must_use]
    pub fn warn_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == crate::format::Level::Warn)
            .count()
    }
}

/// 从站点根 `zola.toml` 读取 `base_url；找不到时返回` `None`。
#[must_use]
pub fn read_base_url(site_dir: &Path) -> Option<Url> {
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

/// 审计一个产物目录。
///
/// # Errors
///
/// 当前实现不会返回错误；保留 `Result` 以便将来传播 IO 失败。
pub fn audit(options: &AuditOptions) -> Result<AuditReport, Error> {
    let mut findings: Vec<Finding> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    collect_html(&options.site_dir, &mut files);
    files.sort();

    if files.is_empty() {
        findings.push(Finding::error(
            "audit/no-html",
            format!("没有找到 HTML 产物：{}", options.site_dir.display()),
        ));
        return Ok(AuditReport {
            html_count: 0,
            findings,
        });
    }

    for file in &files {
        audit_file(options, file, &mut findings);
    }

    Ok(AuditReport {
        html_count: files.len(),
        findings,
    })
}

/// 审计单个 HTML 文件。
pub fn audit_file(options: &AuditOptions, file: &Path, findings: &mut Vec<Finding>) {
    let Ok(text) = std::fs::read_to_string(file) else {
        findings.push(Finding::error(
            "audit/unreadable",
            format!("{}: 无法读取", rel(options, file)),
        ));
        return;
    };
    let document = Html::parse_document(&text);
    let page = rel(options, file);

    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut duplicate_ids: BTreeSet<String> = BTreeSet::new();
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
        findings.push(Finding::error(
            "audit/duplicate-id",
            format!("{page}: id 重复：{id}"),
        ));
    }

    audit_assets(options, &document, &page, findings);
    audit_images(options, &document, &page, findings);
    audit_headings(&document, &page, findings);
    audit_anchors(&document, &page, &ids, findings);
}

/// 检查脚本与样式表。
fn audit_assets(options: &AuditOptions, document: &Html, page: &str, findings: &mut Vec<Finding>) {
    check_asset_selector(
        options,
        document,
        page,
        findings,
        "script[src]",
        "src",
        true,
    );
    check_asset_selector(
        options,
        document,
        page,
        findings,
        "link[rel=stylesheet][href]",
        "href",
        true,
    );

    if options.expect_integrity
        && let Ok(selector) = Selector::parse("script[src], link[rel=stylesheet][href]")
    {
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
            if let Target::Local(path) = classify(options, raw) {
                if is_zola_generated(&path) {
                    continue;
                }
                if element.value().attr("integrity").is_none() {
                    findings.push(Finding::error(
                        "audit/missing-integrity",
                        format!("{page}: 本地资源缺少 integrity：{raw}"),
                    ));
                }
            }
        }
    }
}

/// 按 CSS 选择器逐个检查某个属性指向的资源。
fn check_asset_selector(
    options: &AuditOptions,
    document: &Html,
    page: &str,
    findings: &mut Vec<Finding>,
    selector_str: &str,
    attr: &str,
    report_external: bool,
) {
    let Ok(selector) = Selector::parse(selector_str) else {
        return;
    };
    let root_canon = std::fs::canonicalize(&options.site_dir).ok();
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
                    findings.push(Finding::error(
                        "audit/external-asset",
                        format!("{page}: 主题资源指向站外：{raw}"),
                    ));
                }
            }
            Target::Local(path) => {
                if !local_exists(options, root_canon.as_deref(), &path) {
                    findings.push(Finding::error(
                        "audit/missing-asset",
                        format!("{page}: 本地资源不存在：{raw}"),
                    ));
                }
            }
        }
    }
}

/// 检查图片。
fn audit_images(options: &AuditOptions, document: &Html, page: &str, findings: &mut Vec<Finding>) {
    let Ok(selector) = Selector::parse("img") else {
        return;
    };
    let root_canon = std::fs::canonicalize(&options.site_dir).ok();
    for element in document.select(&selector) {
        if element.value().attr("alt").is_none() {
            findings.push(Finding::error(
                "audit/img-alt",
                format!("{page}: img 缺少 alt 属性"),
            ));
        }
        let Some(src) = element.value().attr("src") else {
            findings.push(Finding::error(
                "audit/img-src",
                format!("{page}: img 缺少 src 属性"),
            ));
            continue;
        };
        let src = src.trim();
        if src.is_empty() || src.starts_with("data:") {
            continue;
        }
        match classify(options, src) {
            Target::External(host) => {
                findings.push(Finding::warn(
                    "audit/external-image",
                    format!("{page}: 图片来自站外：{src}（{host}）"),
                ));
            }
            Target::Local(path) => {
                if !local_exists(options, root_canon.as_deref(), &path) {
                    findings.push(Finding::error(
                        "audit/missing-image",
                        format!("{page}: 图片不存在：{src}"),
                    ));
                }
            }
        }
    }
}

/// 检查 h1 数量。
fn audit_headings(document: &Html, page: &str, findings: &mut Vec<Finding>) {
    // 404 页面按语言列出多个区块，故意没有 h1。
    if page.ends_with("404.html") {
        return;
    }
    let Ok(selector) = Selector::parse("h1") else {
        return;
    };
    let count = document.select(&selector).count();
    if count != 1 {
        findings.push(Finding::error(
            "audit/h1-count",
            format!("{page}: h1 数量为 {count}，应为 1"),
        ));
    }
}

/// 检查页内锚点。
fn audit_anchors(document: &Html, page: &str, ids: &BTreeSet<String>, findings: &mut Vec<Finding>) {
    let Ok(selector) = Selector::parse("a[href^='#']") else {
        return;
    };
    for element in document.select(&selector) {
        let Some(href) = element.value().attr("href") else {
            continue;
        };
        // 2026-12-30 审计 S-04：MathJax 的 `\eqref` 生成 `#mjx-eqn%3A...`（冒号被百分号编码），
        // 直接按原始串查 id 会 86/86 全误报；与 local_exists 同口径先百分号解码。
        let target = percent_decode(href.trim_start_matches('#'));
        if target.is_empty() || target == "top" {
            continue;
        }
        if !ids.contains(&target) {
            findings.push(Finding::error(
                "audit/anchor",
                format!("{page}: 页内锚点找不到目标：#{target}"),
            ));
        }
    }
}

/// 资源的分类结果。
enum Target {
    /// 本地路径（已剥掉 `base_url` 前缀之外的原始 path）。
    Local(String),
    /// 站外资源，附带 host（或 `scheme:` 形式）。
    External(String),
}

/// 把一个 href/src 分类成本地或站外。
fn classify(options: &AuditOptions, raw: &str) -> Target {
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

/// 内置的 `base_url` 回退值（`http://localhost/`）。
///
/// `Url::parse` 一律返回 `Result`，而该字面量必然合法；这里用循环代替
/// `expect`（`clippy::expect_used`），不引入 panic 分支。
fn localhost_base() -> Url {
    loop {
        if let Ok(url) = Url::parse("http://localhost/") {
            return url;
        }
    }
}

/// 本地资源是否真实存在，且解析后的真实路径仍在 `site_dir` 内。
///
/// 先 percent-decode 再按与 linkcheck 相同的口径校验相对路径（拒反斜杠、控制
/// 字符、盘符/冒号与非法组件，`..` 不得越出站点根），最后用 canonicalize 后的
/// 真实路径做包含检查（防符号链接逃逸）；不存在或越界均按不存在处理。
fn local_exists(options: &AuditOptions, root_canon: Option<&Path>, path: &str) -> bool {
    let base_path = options.base.path().trim_end_matches('/');
    let path = path.strip_prefix(base_path).unwrap_or(path);
    let decoded = percent_decode(path);
    let Ok(relative) = safe_relative_path(&decoded, true) else {
        return false;
    };
    let Some(root_canon) = root_canon else {
        return false;
    };
    let mut target = options.site_dir.join(&relative);
    // 目录路径（含空路径，即站点根）都解析到它的 index.html。
    if decoded.is_empty()
        || decoded.ends_with('/')
        || relative.as_os_str().is_empty()
        || target.is_dir()
    {
        target.push("index.html");
    }
    contained_existing_file(root_canon, &target).is_some()
}

/// 是否属 Zola/Pagefind 生成物（无法带 SRI 的白名单）。
fn is_zola_generated(path: &str) -> bool {
    let trimmed = path.trim_start_matches('/');
    if let Some(name) = trimmed.rsplit('/').next()
        && ZOLA_GENERATED_ASSETS.contains(&name)
    {
        return true;
    }
    ZOLA_GENERATED_DIRS
        .iter()
        .any(|dir| trimmed == *dir || trimmed.starts_with(&format!("{dir}/")))
}

/// 允许的站外主机（显式配置的 Google Analytics）。
fn allowed_external(host: &str) -> bool {
    matches!(
        host,
        "www.googletagmanager.com" | "google-analytics.com" | "www.google-analytics.com"
    ) || host.ends_with(".google-analytics.com")
}

/// 递归收集 HTML 产物。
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

/// 相对产物目录的 posix 路径。
fn rel(options: &AuditOptions, file: &Path) -> String {
    file.strip_prefix(&options.site_dir)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 搭一个最小的选项：`base_url` 为 `https://example.com/`，产物目录随意。
    fn options(expect_integrity: bool) -> AuditOptions {
        AuditOptions {
            site_dir: PathBuf::from("public"),
            base: Url::parse("https://example.com/").expect("base_url 合法"),
            expect_integrity,
        }
    }

    fn audit_html(html: &str, expect_integrity: bool) -> Vec<String> {
        let document = Html::parse_document(html);
        let mut findings = Vec::new();
        let options = options(expect_integrity);
        audit_assets(&options, &document, "page/index.html", &mut findings);
        audit_images(&options, &document, "page/index.html", &mut findings);
        audit_headings(&document, "page/index.html", &mut findings);
        let mut ids = BTreeSet::new();
        if let Ok(selector) = Selector::parse("[id]") {
            for element in document.select(&selector) {
                if let Some(id) = element.value().attr("id")
                    && !ids.insert(id.to_string())
                {
                    findings.push(Finding::error(
                        "audit/duplicate-id",
                        format!("page/index.html: id 重复：{id}"),
                    ));
                }
            }
        }
        audit_anchors(&document, "page/index.html", &ids, &mut findings);
        findings.into_iter().map(|f| f.human_line()).collect()
    }

    #[test]
    fn detects_missing_alt() {
        let lines = audit_html("<h1>t</h1><img src=\"https://example.com/a.png\">", false);
        assert!(
            lines.iter().any(|line| line.contains("img 缺少 alt 属性")),
            "{lines:?}"
        );
    }

    #[test]
    fn detects_duplicate_ids() {
        let lines = audit_html("<h1>t</h1><div id=\"a\"></div><div id=\"a\"></div>", false);
        assert!(
            lines.iter().any(|line| line.contains("id 重复：a")),
            "{lines:?}"
        );
    }

    #[test]
    fn detects_missing_anchor_target() {
        let lines = audit_html("<h1>t</h1><a href=\"#nope\">x</a>", false);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("页内锚点找不到目标：#nope")),
            "{lines:?}"
        );
    }

    #[test]
    fn detects_zero_and_two_h1() {
        let lines = audit_html("<p>无标题</p>", false);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("h1 数量为 0，应为 1")),
            "{lines:?}"
        );
        let lines = audit_html("<h1>a</h1><h1>b</h1>", false);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("h1 数量为 2，应为 1")),
            "{lines:?}"
        );
    }

    #[test]
    fn detects_external_stylesheet() {
        let lines = audit_html(
            "<h1>t</h1><link rel=\"stylesheet\" href=\"https://cdn.example.net/a.css\">",
            false,
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("主题资源指向站外：https://cdn.example.net/a.css")),
            "{lines:?}"
        );
    }

    #[test]
    fn allows_googletagmanager_but_not_other_hosts() {
        assert!(allowed_external("www.googletagmanager.com"));
        assert!(allowed_external("region1.google-analytics.com"));
        assert!(!allowed_external("cdn.example.net"));
    }

    #[test]
    fn detects_missing_integrity_and_exempts_zola_generated() {
        let html = concat!(
            "<h1>t</h1>",
            "<link rel=\"stylesheet\" href=\"/css/tokens.css\">",
            "<link rel=\"stylesheet\" href=\"/giallo-dark.css\">",
        );
        let lines = audit_html(html, true);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("本地资源缺少 integrity：/css/tokens.css")),
            "{lines:?}"
        );
        // giallo 由 Zola 生成到输出根，模板拿不到 get_hash，必须豁免 SRI 要求。
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("缺少 integrity") && line.contains("giallo")),
            "giallo 生成物必须豁免：{lines:?}"
        );
    }

    #[test]
    fn zola_generated_matching_covers_pagefind_and_giallo() {
        assert!(is_zola_generated("/giallo.css"));
        assert!(is_zola_generated("/giallo-light.css"));
        assert!(is_zola_generated("/giallo-dark.css"));
        assert!(is_zola_generated("/pagefind/pagefind.js"));
        assert!(!is_zola_generated("/css/tokens.css"));
        assert!(!is_zola_generated("/pagefindx/a.js"));
    }

    #[test]
    fn external_image_is_only_a_warning() {
        let document =
            Html::parse_document("<h1>t</h1><img src=\"https://cdn.example.net/a.png\" alt=\"x\">");
        let mut findings = Vec::new();
        audit_images(&options(false), &document, "p.html", &mut findings);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].level, crate::format::Level::Warn);
        assert!(findings[0].message.contains("图片来自站外"));
    }

    #[test]
    fn classify_handles_absolute_relative_and_scheme() {
        let options = options(false);
        assert!(matches!(
            classify(&options, "https://example.com/a.css"),
            Target::Local(path) if path == "/a.css"
        ));
        assert!(matches!(
            classify(&options, "https://cdn.example.net/a.css"),
            Target::External(host) if host == "cdn.example.net"
        ));
        assert!(matches!(
            classify(&options, "javascript:alert(1)"),
            Target::External(host) if host == "javascript:"
        ));
        assert!(matches!(
            classify(&options, "css/tokens.css?h=abc#x"),
            Target::Local(path) if path == "css/tokens.css"
        ));
    }

    #[test]
    fn four_zero_four_page_is_exempt_from_h1_rule() {
        let document = Html::parse_document("<div>404</div>");
        let mut findings = Vec::new();
        audit_headings(&document, "404.html", &mut findings);
        assert!(findings.is_empty());
    }

    #[test]
    fn local_exists_blocks_paths_escaping_site_dir() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |delta| delta.as_nanos());
        let base =
            std::env::temp_dir().join(format!("sepctl-audit-{}-{stamp}", std::process::id()));
        let site = base.join("public");
        std::fs::create_dir_all(site.join("css")).expect("建目录");
        std::fs::create_dir_all(site.join("sub")).expect("建子目录");
        std::fs::write(site.join("index.html"), "<h1>t</h1>").expect("写首页");
        std::fs::write(site.join("sub/index.html"), "<h1>t</h1>").expect("写子页");
        std::fs::write(site.join("css/tokens.css"), "body{}").expect("写样式");
        std::fs::write(base.join("outside.png"), "x").expect("写站外文件");

        let mut options = options(false);
        options.site_dir = site.clone();
        let root_canon = std::fs::canonicalize(&options.site_dir).expect("规范化站点根");
        let local = |path: &str| local_exists(&options, Some(&root_canon), path);

        assert!(local("/css/tokens.css"));
        assert!(local("css/tokens.css"));
        assert!(local("/"));
        assert!(local("/sub"));
        assert!(local("/sub/"));
        // 任何形态的父目录/绝对路径/反斜杠/盘符/编码穿越都不得越出 site_dir；
        // 前三条在修复前会经 `site_dir.join("..")` 命中 base/outside.png。
        for bad in [
            "/../outside.png",
            "../outside.png",
            "/css/../../outside.png",
            "/..%5coutside.png",
            "/a%5c..%5c..%5coutside.png",
            r"/..\outside.png",
            r"C:\Windows\win.ini",
            "C:outside.png",
            "/C:/Windows/win.ini",
            "/%2e%2e/outside.png",
            "/%00.png",
        ] {
            assert!(!local(bad), "{bad:?} 不得越出 site_dir");
        }
        let outside_abs = base.join("outside.png").to_string_lossy().into_owned();
        assert!(
            !local(&outside_abs),
            "绝对路径 {outside_abs:?} 不得越出 site_dir"
        );
        // 经共享 helper 直接覆盖 Windows 盘符/反斜杠形态（不依赖宿主 Path 语义）。
        assert!(safe_relative_path("C:foo", true).is_err());
        assert!(safe_relative_path(r"a\..\..\x", true).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
