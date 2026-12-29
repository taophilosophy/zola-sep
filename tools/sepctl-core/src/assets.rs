//! `assets-sync`：模板与 CSS 里引用的静态资源，必须在 `static/` 里实际存在。
//!
//! ## 为什么这条检查值得单独存在
//!
//! Zola 的 `get_url(path="x")` 对**不存在的文件不会报错**——它只按 base_url 拼一个
//! URL（实测：`get_url(path="nope.css")` 在 0.23.6 上正常构建，产物里是
//! `https://example.org/nope.css`）。于是删掉一个静态文件、或把 `css/tokens.css`
//! 改名成 `css/token.css`，构建照样成功、页面照样"有样式表"，只是那张表全是 404。
//! 页面上最直观的症状是"样式莫名其妙坏了"，而 CI 全绿。
//!
//! 只有走 `get_hash` 的资源会硬失败（`Cannot find file: nope.css`，实测），
//! 而 `get_url` 这条更宽的路覆盖了 `sitemap.xsl`、`logo.svg`、`favicon.ico` 等
//! 不带 SRI 的引用。所以这里把"引用集合"与"文件集合"对一遍。
//!
//! ## 扫什么、不扫什么
//!
//! * 扫 `templates/**/*.html|xml` 里**字面量**的 `get_url(path='…')`／`get_hash(path='…')`。
//!   动态写法（`get_url(path=dark)`、`feed_name`）跳过——它们的值在运行期才知道，
//!   静态核对只能覆盖写死的那部分。
//! * 扫 `static/css/**/*.css` 里的相对 `url(…)`（字体子集：`../fonts/…`）。
//!   字体子集由 cn-font-split 生成，CSS 清单与磁盘文件一旦不同步，字形会静默回退。
//! * **不扫** `static/js/**`：脚本里的地址是运行期 URL（`new URL('mathjax/tex-svg.js', siteBase)`），
//!   其中 `pagefind/pagefind.js` 由构建后的 Pagefind 生成、根本不在 `static/`，
//!   照模板那套规则检查只会得到一堆假红。

use crate::Error;
use crate::format::Finding;
use regex::Regex;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 被扫描的模板数。
    pub templates: usize,
    /// 模板里的字面量静态引用数（去重前）。
    pub references: usize,
    /// CSS 的相对 `url()` 引用数。
    pub css_references: usize,
    /// 诊断。
    pub findings: Vec<Finding>,
}

impl Report {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == crate::format::Level::Error)
    }
}

/// 执行 `sepctl assets-sync`。
pub fn check(root: &Path) -> Result<Report, Error> {
    let templates_dir = root.join("templates");
    let static_dir = root.join("static");
    let mut report = Report::default();

    for entry in WalkDir::new(&templates_dir).sort_by_file_name() {
        let entry = entry.map_err(|error| Error::Other(format!("遍历 templates 失败：{error}")))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let extension = entry.path().extension().and_then(|value| value.to_str());
        if !matches!(extension, Some("html") | Some("xml")) {
            continue;
        }
        let label = relative_posix(root, entry.path());
        let text = std::fs::read_to_string(entry.path())
            .map_err(|error| Error::io(entry.path(), error))?;
        report.templates += 1;
        for (line, raw) in literal_asset_references(&text) {
            report.references += 1;
            if !asset_exists(&static_dir, &raw) {
                report.findings.push(
                    Finding::error(
                        format!("assets-sync/missing:{label}:{line}"),
                        format!(
                            "{label}:{line} 引用的静态资源 static/{raw} 不存在（get_url 不会因此报错，产物里会是一条 404 链接）"
                        ),
                    )
                    .at_path(&label)
                    .at_line(line as u32)
                    .with_hint("改引用指向真实文件，或把文件补回 static/"),
                );
            }
        }
    }

    let css_dir = static_dir.join("css");
    for entry in WalkDir::new(&css_dir).sort_by_file_name() {
        let entry =
            entry.map_err(|error| Error::Other(format!("遍历 static/css 失败：{error}")))?;
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.path().extension().and_then(|value| value.to_str()) != Some("css") {
            continue;
        }
        let label = relative_posix(root, entry.path());
        let text = std::fs::read_to_string(entry.path())
            .map_err(|error| Error::io(entry.path(), error))?;
        let Some(parent) = entry.path().parent() else {
            continue;
        };
        for (line, raw) in css_url_references(&text) {
            report.css_references += 1;
            let Some(resolved) = resolve_relative(parent, &raw) else {
                continue;
            };
            if !resolved.is_file() {
                report.findings.push(
                    Finding::error(
                        format!("assets-sync/css-missing:{label}:{line}"),
                        format!(
                            "{label}:{line} 的 url({raw}) 指向的文件不存在（字体子集清单与磁盘文件不同步时，字形会静默回退）"
                        ),
                    )
                    .at_path(&label)
                    .at_line(line as u32)
                    .with_hint("重新生成字体子集与 CSS，或修正 url() 路径"),
                );
            }
        }
    }

    if report.templates == 0 {
        report.findings.push(Finding::error(
            "assets-sync/no-templates",
            format!(
                "{} 下没有任何模板；静态引用核对实际上是空转",
                templates_dir.display()
            ),
        ));
    }
    if !static_dir.is_dir() {
        report.findings.push(Finding::error(
            "assets-sync/no-static",
            format!("{} 不存在", static_dir.display()),
        ));
    }

    Ok(report)
}

/// 模板里**字面量**静态引用：`get_url(path='…')`／`get_hash(path='…')`。
///
/// 返回 `(行号, 路径)`；动态参数（`path=dark`）与根路径（`path='/'`）不进结果。
/// 单双引号分成两个分支而不是用反向引用：Rust 的 `regex` crate 明确不支持 backreference
/// （写成 `(['"])…\1` 会在首次调用时 panic，实测）。
#[must_use]
pub fn literal_asset_references(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for captures in asset_ref_re().captures_iter(text) {
        let Some(quoted) = captures.get(1).or_else(|| captures.get(2)) else {
            continue;
        };
        let Some(whole) = captures.get(0) else {
            continue;
        };
        // 紧跟 `~` 说明是 Tera 字符串拼接（`path='css/' ~ name`）：引号在拼接处就闭合了，
        // 取到的只是前缀，不是完整路径。目录形态（以 `/` 结尾）同理跳过。
        if text[whole.end()..].trim_start().starts_with('~') {
            continue;
        }
        let line = text[..whole.start()].lines().count().max(1);
        // 前导 `/` 归一掉：`get_url(path='/js/nav.js')` 与 `path='js/nav.js'` 指向
        // 同一个 static/ 文件，不归一就会出现「同一文件两种写法只有一种通过」。
        let path = quoted.as_str().trim_start_matches('/');
        if path.is_empty() || path.ends_with('/') {
            continue;
        }
        out.push((line, path.to_string()));
    }
    out
}

/// CSS 里的相对 `url(…)`；返回 `(行号, 原始路径)`。
///
/// 跳过 `data:`（内联 SVG）、`http(s):`、协议相对 `//`。
#[must_use]
pub fn css_url_references(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for captures in css_url_re().captures_iter(text) {
        let Some(quoted) = captures
            .get(1)
            .or_else(|| captures.get(2))
            .or_else(|| captures.get(3))
        else {
            continue;
        };
        let Some(whole) = captures.get(0) else {
            continue;
        };
        let path = quoted.as_str().trim();
        if path.is_empty()
            || path.starts_with("data:")
            || path.starts_with("http:")
            || path.starts_with("https:")
            || path.starts_with("//")
        {
            continue;
        }
        let line = text[..whole.start()].lines().count().max(1);
        out.push((line, path.to_string()));
    }
    out
}

/// `static/<raw>` 是否存在（raw 为 posix 相对路径；拒绝绝对路径与 `..`）。
fn asset_exists(static_dir: &Path, raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return false;
    }
    let mut resolved = static_dir.to_path_buf();
    for part in trimmed.split('/') {
        if part == ".." || part == "." || part.is_empty() {
            return false;
        }
        resolved.push(part);
    }
    resolved.is_file()
}

/// 把 CSS 里的相对引用解析成绝对路径；越出仓库根的 `..` 返回 `None`（不检查、不报错）。
fn resolve_relative(base: &Path, raw: &str) -> Option<PathBuf> {
    let mut out = base.to_path_buf();
    for part in raw.split('/') {
        match part {
            "" | "." => continue,
            ".." => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other),
        }
    }
    // 归一后仍应落在仓库内（这里只做"能不能读"的判断，越界视为不检查）。
    if out
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return None;
    }
    Some(out)
}

fn asset_ref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // 单引号与双引号各一个分支：`path='x'` / `path="x"`。
        // 排除 `{`、`}`、`%`、`~`：那是 Tera 的拼接与过滤器语法（`path='css/' ~ name`），
        // 值在运行期才知道，静态核对覆盖不到。
        Regex::new(
            r#"(?:get_url|get_hash)\s*\(\s*path\s*=\s*'([^'"{}~%]+)'|(?:get_url|get_hash)\s*\(\s*path\s*=\s*"([^'"{}~%]+)""#,
        )
        .expect("静态引用正则必须可编译")
    })
}

fn css_url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"url\(\s*'([^')]+)'\s*\)|url\(\s*"([^")]+)"\s*\)|url\(\s*([^'")\s][^')]*)\s*\)"#,
        )
        .expect("CSS url 正则必须可编译")
    })
}

/// 相对 `root` 的 posix 路径。
fn relative_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_references_skip_dynamic_and_root() {
        let text = concat!(
            "a={{ get_url(path='css/base.css') }}\n",
            "<p>{{ get_url(path=\"/js/nav.js\") }}</p>\n",
            "{% set x = get_url(path=dark) %}\n",
            "{{ get_url(path='/', lang=lang) }}\n",
            "{{ get_hash(path='fonts/sourcesanspro/x.woff2', sha_type=384) }}\n",
        );
        let refs = literal_asset_references(text);
        assert_eq!(refs.len(), 3, "{refs:?}");
        assert_eq!(refs[0], (1, "css/base.css".to_string()));
        assert_eq!(refs[1], (2, "js/nav.js".to_string()));
        assert_eq!(refs[2], (5, "fonts/sourcesanspro/x.woff2".to_string()));
    }

    #[test]
    fn literal_references_ignore_tera_template_names() {
        // 拼接（`~`）与目录形态不构成可核对的静态路径，跳过以免假引用。
        assert!(literal_asset_references("{{ get_url(path='css/' ~ name) }}").is_empty());
        assert!(literal_asset_references("{{ get_url(path='css/') }}").is_empty());
    }

    #[test]
    fn css_urls_skip_inline_and_remote() {
        let text = concat!(
            "a{src:url(\"../fonts/x.woff2\")}\n",
            "b{src:url(data:image/svg+xml;utf8,<svg></svg>)}\n",
            "c{src:url(https://cdn.example/x.woff2)}\n",
            "d{src:url(//cdn.example/x.woff2)}\n",
        );
        let refs = css_url_references(text);
        assert_eq!(refs.len(), 1, "{refs:?}");
        assert_eq!(refs[0], (1, "../fonts/x.woff2".to_string()));
    }

    #[test]
    fn asset_exists_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-assets-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("css")).expect("建目录");
        std::fs::write(dir.join("css").join("a.css"), "a{}").expect("写");
        assert!(asset_exists(&dir, "css/a.css"));
        assert!(!asset_exists(&dir, "css/nope.css"));
        assert!(!asset_exists(&dir, "../escape.css"));
        assert!(!asset_exists(&dir, "/abs.css"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_reports_missing_template_reference() {
        let root = std::env::temp_dir().join(format!(
            "sepctl-assets-check-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(root.join("templates")).expect("建模板");
        std::fs::create_dir_all(root.join("static/css")).expect("建 static");
        std::fs::write(root.join("static/css/ok.css"), "a{}").expect("写 ok.css");
        std::fs::write(
            root.join("static/css/bad.css"),
            "a{src:url(../fonts/gone.woff2)}",
        )
        .expect("写 bad.css");
        std::fs::write(
            root.join("templates/index.html"),
            "<p>{{ get_url(path='css/ok.css') }}{{ get_url(path='css/gone.css') }}</p>\n",
        )
        .expect("写模板");

        let report = check(&root).expect("检查");
        assert!(report.has_errors());
        let codes: Vec<&str> = report
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect();
        assert!(
            codes
                .iter()
                .any(|code| code.starts_with("assets-sync/missing:")),
            "{codes:?}"
        );
        assert!(
            codes
                .iter()
                .any(|code| code.starts_with("assets-sync/css-missing:")),
            "{codes:?}"
        );
        assert_eq!(report.templates, 1);
        assert_eq!(report.references, 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
