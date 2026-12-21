//! `sep-site.toml` 契约校验（迁移自 `scripts/check-site.py`，ARCH §6.1）。
//!
//! 迁移原则是**行为等价**：每条检查的判定条件、错误消息、错误出现顺序都照搬。
//! 只有两处是**有意修正**，均已在报告与 CHANGELOG 里单列：
//!
//! 1. `analytics.service` 改为大小写不敏感（ARCH §9-10）。
//!    原 Python 是 `value["service"] not in ("google",)`（严格小写），而
//!    `templates/partials/analytics.html:5` 的注释与 `:22` 的 `| lower` 都承诺
//!    大小写不敏感，`fixture-build.sh` 的 F4c 夹具用的正是 `service = "Google"`
//!    且期望渲染成功。三处承诺与一处门禁互相矛盾，这里站到承诺那边。
//! 2. `active_match` 用 `regex` crate 校验（ARCH §6.1）。`regex` 没有
//!    backreference/lookaround，比 Python `re` 严格；对"合法 Rust 正则"的判定
//!    与 Tera 的 `matching()` 一致。仓库内现有 `active_match` 必须全绿，
//!    若有旧用例被误杀，这里会单独报 `site/regex-engine` 而不是静默放过。

use crate::format::Finding;
use crate::Error;
use std::path::Path;
use toml::Value;

/// 顶层允许键（对齐 `check-site.py` 的 `TOP_KEYS`）。
pub const TOP_KEYS: &[&str] = &[
    "github",
    "license",
    "logo",
    "logo_dark",
    "logo_alt",
    "og_image",
    "edit_base",
    "brand",
    "tagline",
    "description",
    "language_labels",
    "build",
    "nav",
    "analytics",
];

/// `[build]` 表（站点构建器读取，主题忽略）的允许键。
pub const BUILD_KEYS: &[&str] = &[
    "summary_title",
    "home_fallback_title",
    "supplement_suffix",
    "reference_note_marker",
    "date_formats",
];

/// 导航项允许键（对齐 `NAV_KEYS`）。
pub const NAV_KEYS: &[&str] = &[
    "key",
    "text",
    "labels",
    "path",
    "url",
    "items",
    "langs",
    "target",
    "active_match",
];

/// `[analytics]` 允许键（对齐 `ANALYTICS_KEYS`）。
pub const ANALYTICS_KEYS: &[&str] = &["service", "id", "respect_dnt", "send_page_view"];

/// `target` 允许值。
pub const TARGETS: &[&str] = &["_blank", "_self", "_parent", "_top"];

/// 直出到 href/src 的字段只允许这些 scheme（外加相对路径）。
pub const SAFE_URL_SCHEMES: &[&str] = &["http", "https", "mailto", "tel"];

/// 一次校验的结果。
#[derive(Debug, Clone)]
pub struct SiteReport {
    /// 顶层导航项数量（`[[nav]]` 的个数）。
    pub nav_count: usize,
    /// 全部诊断。
    pub findings: Vec<Finding>,
}

impl SiteReport {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.level == crate::format::Level::Error)
    }
}

/// 校验一个 `sep-site.toml` 路径。
///
/// 路径前置检查（`..`、后缀、存在性、可读性）与旧脚本同序同文案；
/// 任何一项失败都返回 `Err`，由子命令映射成 `1`（旧脚本这几条也是 `return 1`）。
pub fn check_file(arg: &Path) -> Result<SiteReport, Error> {
    if arg
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(Error::Other(format!(
            "路径不允许包含 ..: {}",
            arg.display()
        )));
    }
    if arg.extension().is_none_or(|ext| ext != "toml") {
        return Err(Error::Other(format!("只接受 .toml: {}", arg.display())));
    }
    if !arg.is_file() {
        return Err(Error::Other(format!("找不到 {}", arg.display())));
    }
    let text = std::fs::read_to_string(arg)
        .map_err(|error| Error::Other(format!("读取 {} 失败：{error}", arg.display())))?;
    let data: Value = toml::from_str(&text)
        .map_err(|error| Error::Other(format!("读取 {} 失败：{error}", arg.display())))?;
    if is_zola_config(&data) {
        let site = data
            .get("extra")
            .and_then(|extra| extra.get("sep"))
            .and_then(|sep| sep.get("site"));
        let Some(site) = site else {
            return Err(Error::Other(format!(
                "{} 缺 [extra.sep.site] 表（站点身份迁移后的规范位置）",
                arg.display()
            )));
        };
        return Ok(validate(site));
    }
    Ok(validate(&data))
}

/// 是否是 Zola 站点主配置（而不是旧 site.toml 身份文件）。
fn is_zola_config(data: &Value) -> bool {
    let Some(table) = data.as_table() else {
        return false;
    };
    table.contains_key("base_url")
        || table.contains_key("theme")
        || table.contains_key("extra")
        || table.contains_key("markdown")
}

/// `zola.toml` 文本里是否声明了 `[extra.sep.site]`（供自动探测与兼容告警）。
#[must_use]
pub fn zola_has_site(text: &str) -> bool {
    toml::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("extra")
                .and_then(|extra| extra.get("sep"))
                .and_then(|sep| sep.get("site"))
                .cloned()
        })
        .is_some()
}

/// 校验一段 TOML 文本（夹具 F7/F13 直接喂字符串，不起子进程）。
pub fn parse_and_validate(text: &str) -> Result<SiteReport, Error> {
    let data: Value = toml::from_str(text).map_err(|error| Error::parse("site.toml", error))?;
    Ok(validate(&data))
}

/// 校验已解析的 TOML 值。
#[must_use]
pub fn validate(data: &Value) -> SiteReport {
    let mut findings: Vec<Finding> = Vec::new();
    let Some(table) = data.as_table() else {
        findings.push(Finding::error(
            "site/not-table",
            "顶层必须是一个 TOML 表".to_string(),
        ));
        return SiteReport {
            nav_count: 0,
            findings,
        };
    };

    let mut unknown: Vec<&String> = table
        .keys()
        .filter(|key| !TOP_KEYS.contains(&key.as_str()))
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        findings.push(Finding::error(
            "site/unknown-key",
            format!("未知顶层键：{}", join_keys(&unknown)),
        ));
    }

    for key in ["github", "logo", "logo_dark", "og_image", "edit_base"] {
        if let Some(value) = table.get(key) {
            check_url(value, key, &mut findings);
        }
    }

    if let Some(value) = table.get("license") {
        if value.as_str().is_none_or(str::is_empty) {
            findings.push(Finding::error(
                "site/bad-license",
                "license 必须是非空字符串".to_string(),
            ));
        }
    }

    if let Some(value) = table.get("logo_alt") {
        if value.as_str().is_none_or(str::is_empty) {
            findings.push(Finding::error(
                "site/bad-logo-alt",
                "logo_alt 必须是非空字符串".to_string(),
            ));
        }
    }

    for key in ["brand", "tagline", "description"] {
        if let Some(value) = table.get(key) {
            check_localized(value, key, &mut findings);
        }
    }

    if let Some(value) = table.get("nav") {
        check_nav(value, "nav", &mut findings);
    }

    if let Some(value) = table.get("language_labels") {
        check_localized(value, "language_labels", &mut findings);
    }

    if let Some(value) = table.get("build") {
        check_build(value, &mut findings);
    }

    if let Some(value) = table.get("analytics") {
        check_analytics(value, &mut findings);
    }

    let nav_count = table
        .get("nav")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);

    SiteReport {
        nav_count,
        findings,
    }
}

/// 用 `", "` 拼键名（对齐 Python 的 `', '.join(...)`）。
fn join_keys(keys: &[&String]) -> String {
    keys.iter()
        .map(|key| key.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// 校验直出到 href/src 的字段。
fn check_url(value: &Value, path: &str, findings: &mut Vec<Finding>) {
    let Some(raw) = value.as_str() else {
        findings.push(Finding::error(
            format!("site/bad-url:{path}"),
            format!("{path} 必须是非空字符串"),
        ));
        return;
    };
    if raw.is_empty() {
        findings.push(Finding::error(
            format!("site/bad-url:{path}"),
            format!("{path} 必须是非空字符串"),
        ));
        return;
    }
    // 浏览器解析 URL 时会剥除 ASCII 制表符/换行；若不先拒绝控制字符，
    // "java\tscript:" 会绕过下面的 scheme 判定，最终落成可点击的 javascript: 链接。
    if raw.trim() != raw {
        findings.push(Finding::error(
            format!("site/url-whitespace:{path}"),
            format!("{path} 不得含首尾空白"),
        ));
        return;
    }
    if raw.chars().any(|ch| ch < '\u{20}' || ch == '\u{7f}') {
        findings.push(Finding::error(
            format!("site/url-control:{path}"),
            format!("{path} 不得含控制字符（会绕过 scheme 检查）"),
        ));
        return;
    }
    if let Some((scheme, _)) = split_scheme(raw) {
        if !SAFE_URL_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str()) {
            findings.push(Finding::error(
                format!("site/url-scheme:{path}"),
                format!("{path} 只允许 http/https/mailto/tel scheme 或相对路径，拒绝 {scheme}:"),
            ));
        }
    }
}

/// 按 `^([a-zA-Z][a-zA-Z0-9+.\-]*):` 切出 scheme。
///
/// 手写而非 `regex`：这段只跑在短字符串上，手写没有编译期成本，也不会因
/// 正则引擎的 unicode 语义差异与 Python 分叉。
fn split_scheme(raw: &str) -> Option<(&str, &str)> {
    let mut chars = raw.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    for (index, ch) in chars {
        if ch == ':' {
            return Some((&raw[..index], &raw[index + 1..]));
        }
        if ch.is_ascii_alphanumeric() || ch == '+' || ch == '.' || ch == '-' {
            continue;
        }
        return None;
    }
    None
}

/// 校验本地化表 `{ zh = "…", en = "…" }`。
fn check_localized(value: &Value, path: &str, findings: &mut Vec<Finding>) {
    let Some(table) = value.as_table() else {
        findings.push(Finding::error(
            format!("site/localized:{path}"),
            format!(r#"{path} 必须是本地化表 {{ zh = "...", en = "..." }}"#),
        ));
        return;
    };
    if table.is_empty() {
        findings.push(Finding::error(
            format!("site/localized-empty:{path}"),
            format!("{path} 不能为空"),
        ));
    }
    for (lang, text) in table {
        if lang.is_empty() {
            findings.push(Finding::error(
                format!("site/localized-lang:{path}"),
                format!("{path} 的语言键必须是非空字符串"),
            ));
        }
        if text.as_str().is_none_or(str::is_empty) {
            findings.push(Finding::error(
                format!("site/localized-text:{path}.{lang}"),
                format!("{path}.{lang} 必须是非空字符串"),
            ));
        }
    }
}

/// 校验 `[[nav]]` 数组（含嵌套 `items`）。
fn check_nav(items: &Value, path: &str, findings: &mut Vec<Finding>) {
    let Some(array) = items.as_array() else {
        findings.push(Finding::error(
            format!("site/nav-not-array:{path}"),
            format!("{path} 必须是数组"),
        ));
        return;
    };
    for (index, item) in array.iter().enumerate() {
        let here = format!("{path}[{index}]");
        let Some(table) = item.as_table() else {
            findings.push(Finding::error(
                format!("site/nav-not-table:{here}"),
                format!("{here} 必须是表"),
            ));
            continue;
        };
        let mut unknown: Vec<&String> = table
            .keys()
            .filter(|key| !NAV_KEYS.contains(&key.as_str()))
            .collect();
        unknown.sort();
        if !unknown.is_empty() {
            findings.push(Finding::error(
                format!("site/nav-unknown-key:{here}"),
                format!("{here} 有未知键：{}", join_keys(&unknown)),
            ));
        }

        let path_value = table
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let url_value = table.get("url").and_then(Value::as_str).unwrap_or_default();
        let has_path = !path_value.is_empty();
        let has_url = !url_value.is_empty();

        if has_path && has_url {
            findings.push(Finding::error(
                format!("site/nav-both:{here}"),
                format!("{here} 不能同时写 path 与 url"),
            ));
        }
        if !has_path && !has_url && !table.contains_key("items") {
            findings.push(Finding::error(
                format!("site/nav-empty:{here}"),
                format!("{here} 必须写 path、url 或 items 之一"),
            ));
        }
        if has_path && !path_value.starts_with("@/") {
            findings.push(Finding::error(
                format!("site/nav-path-prefix:{here}"),
                format!("{here}.path 必须以 @/ 开头（Zola 内容路径）"),
            ));
        }
        if has_url {
            check_url(
                table.get("url").expect("has_url 已确认存在"),
                &format!("{here}.url"),
                findings,
            );
        }

        if let Some(labels) = table.get("labels") {
            check_localized(labels, &format!("{here}.labels"), findings);
        }
        if table
            .get("key")
            .is_some_and(|value| value.as_str().is_none_or(str::is_empty))
        {
            findings.push(Finding::error(
                format!("site/nav-key:{here}"),
                format!("{here}.key 必须是非空字符串"),
            ));
        }
        if table
            .get("text")
            .is_some_and(|value| value.as_str().is_none_or(str::is_empty))
        {
            findings.push(Finding::error(
                format!("site/nav-text:{here}"),
                format!("{here}.text 必须是非空字符串"),
            ));
        }
        if !["labels", "key", "text"]
            .iter()
            .any(|key| table.contains_key(*key))
        {
            findings.push(Finding::error(
                format!("site/nav-label:{here}"),
                format!("{here} 至少要写 labels、key 或 text 之一"),
            ));
        }

        if let Some(children) = table.get("items") {
            check_nav(children, &format!("{here}.items"), findings);
        }
        if let Some(langs) = table.get("langs") {
            let ok = langs.as_array().is_some_and(|list| {
                list.iter()
                    .all(|item| item.as_str().is_some_and(|text| !text.is_empty()))
            });
            if !ok {
                findings.push(Finding::error(
                    format!("site/nav-langs:{here}"),
                    format!("{here}.langs 必须是非空字符串数组"),
                ));
            }
        }
        if let Some(target) = table.get("target") {
            let ok = target
                .as_str()
                .is_some_and(|value| TARGETS.contains(&value));
            if !ok {
                let mut sorted = TARGETS.to_vec();
                sorted.sort_unstable();
                findings.push(Finding::error(
                    format!("site/nav-target:{here}"),
                    format!("{here}.target 只能是 {}", sorted.join(", ")),
                ));
            }
        }
        if let Some(pattern) = table.get("active_match") {
            match pattern.as_str() {
                None => findings.push(Finding::error(
                    format!("site/nav-active-match:{here}"),
                    format!("{here}.active_match 必须是非空字符串"),
                )),
                Some("") => findings.push(Finding::error(
                    format!("site/nav-active-match:{here}"),
                    format!("{here}.active_match 必须是非空字符串"),
                )),
                Some(value) => {
                    if let Err(error) = regex::Regex::new(value) {
                        findings.push(Finding::error(
                            format!("site/nav-active-match-regex:{here}"),
                            format!("{here}.active_match 不是合法正则：{error}"),
                        ));
                    }
                }
            }
        }
    }
}

/// 校验 `[build]` 表（站点构建器显示文案；主题不消费）。
fn check_build(value: &Value, findings: &mut Vec<Finding>) {
    let Some(table) = value.as_table() else {
        findings.push(Finding::error(
            "site/build-not-table",
            "build 必须是表".to_string(),
        ));
        return;
    };
    let mut unknown: Vec<&String> = table
        .keys()
        .filter(|key| !BUILD_KEYS.contains(&key.as_str()))
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        findings.push(Finding::error(
            "site/build-unknown-key",
            format!("build 有未知键：{}", join_keys(&unknown)),
        ));
    }
    for key in ["summary_title", "home_fallback_title", "supplement_suffix"] {
        if let Some(field) = table.get(key) {
            check_localized(field, &format!("build.{key}"), findings);
        }
    }
    if let Some(formats) = table.get("date_formats") {
        check_localized(formats, "build.date_formats", findings);
    }
    if let Some(marker) = table.get("reference_note_marker") {
        if marker.as_str().is_none_or(str::is_empty) {
            findings.push(Finding::error(
                "site/build-marker",
                "build.reference_note_marker 必须是非空字符串".to_string(),
            ));
        }
    }
}

/// 校验 `[analytics]`。
fn check_analytics(value: &Value, findings: &mut Vec<Finding>) {
    let Some(table) = value.as_table() else {
        findings.push(Finding::error(
            "site/analytics-not-table",
            "analytics 必须是表".to_string(),
        ));
        return;
    };
    let mut unknown: Vec<&String> = table
        .keys()
        .filter(|key| !ANALYTICS_KEYS.contains(&key.as_str()))
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        findings.push(Finding::error(
            "site/analytics-unknown-key",
            format!("analytics 有未知键：{}", join_keys(&unknown)),
        ));
    }
    if let Some(service) = table.get("service") {
        // 有意修正（ARCH §9-10）：与模板注释、`| lower`、F4c 夹具对齐，大小写不敏感。
        let ok = service
            .as_str()
            .is_some_and(|value| value.eq_ignore_ascii_case("google"));
        if !ok {
            findings.push(Finding::error(
                "site/analytics-service",
                "analytics.service 目前只支持 google".to_string(),
            ));
        }
    }
    if let Some(id) = table.get("id") {
        let ok = id.as_str().is_some_and(|value| is_ga4_id(value.as_bytes()));
        if !ok {
            findings.push(Finding::error(
                "site/analytics-id",
                "analytics.id 必须是 GA4 格式 G-XXXX".to_string(),
            ));
        }
    }
    for key in ["respect_dnt", "send_page_view"] {
        if let Some(value) = table.get(key) {
            if !value.is_bool() {
                findings.push(Finding::error(
                    format!("site/analytics-bool:{key}"),
                    format!("analytics.{key} 必须是布尔值"),
                ));
            }
        }
    }
}

/// 对齐 `re.fullmatch(r"G-[A-Z0-9]+", value)`。
///
/// 按字节判定：`A-Z0-9` 是 ASCII 类，多字节字符必然不匹配（与 Python 一致，
/// Python 的 `[A-Z]` 也只匹配 ASCII）。
fn is_ga4_id(bytes: &[u8]) -> bool {
    let Some(rest) = bytes.strip_prefix(b"G-") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(report: &SiteReport) -> Vec<String> {
        report
            .findings
            .iter()
            .map(|finding| finding.message.clone())
            .collect()
    }

    const GOOD: &str = r#"
github = "https://github.com/taophilosophy/zola-sep"
license = "BSD-2-Clause"
logo = "logo.svg"
edit_base = "https://github.com/taophilosophy/zola-sep/edit/main/"

[brand]
zh = "SEP CN 主题"

[[nav]]
key = "nav_home"
path = "@/_index.md"
labels = { zh = "首页", en = "Home" }

[[nav]]
key = "nav_library"
labels = { zh = "资料", en = "Library" }
items = [
  { key = "nav_zola", url = "https://www.getzola.org", target = "_blank", labels = { zh = "Zola 官网", en = "Zola" } },
]
"#;

    #[test]
    fn accepts_repository_fixture() {
        let report = parse_and_validate(GOOD).expect("应能解析");
        assert!(report.findings.is_empty(), "{:?}", messages(&report));
        assert_eq!(report.nav_count, 2);
    }

    #[test]
    fn rejects_javascript_scheme() {
        let text = r#"
github = "javascript:alert(document.domain)"
[[nav]]
text = "坏链"
url = "javascript:alert(1)"
"#;
        let report = parse_and_validate(text).expect("应能解析");
        let messages = messages(&report);
        assert!(
            messages.iter().any(|m| m.contains(
                "github 只允许 http/https/mailto/tel scheme 或相对路径，拒绝 javascript:"
            )),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.contains("nav[0].url 只允许")),
            "{messages:?}"
        );
        assert!(report.has_errors());
    }

    #[test]
    fn rejects_control_characters_in_url() {
        // java\tscript: 是 F13 夹具的核心：浏览器会剥掉制表符后当成 javascript: 执行。
        let text = "github = \"java\tscript:alert(1)\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        assert_eq!(
            messages(&report),
            vec!["github 不得含控制字符（会绕过 scheme 检查）"]
        );
    }

    #[test]
    fn accepts_analytics_service_in_any_case() {
        // ARCH §9-10：旧 Python 只接受小写 google，与模板注释/|lower/F4c 夹具矛盾。
        for service in ["google", "Google", "GOOGLE"] {
            let text = format!("[analytics]\nservice = \"{service}\"\nid = \"G-TEST1234\"\n");
            let report = parse_and_validate(&text).expect("应能解析");
            assert!(
                report.findings.is_empty(),
                "service={service} 应通过：{:?}",
                messages(&report)
            );
        }
    }

    #[test]
    fn rejects_unknown_analytics_service_and_bad_id() {
        let text = "[analytics]\nservice = \"plausible\"\nid = \"UA-LEGACY123\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        assert_eq!(
            messages(&report),
            vec![
                "analytics.service 目前只支持 google".to_string(),
                "analytics.id 必须是 GA4 格式 G-XXXX".to_string(),
            ]
        );
    }

    #[test]
    fn rejects_nav_with_both_path_and_url() {
        let text = "[[nav]]\ntext = \"x\"\npath = \"@/a.md\"\nurl = \"https://example.com/\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        let messages = messages(&report);
        assert!(
            messages
                .iter()
                .any(|m| m.contains("不能同时写 path 与 url")),
            "{messages:?}"
        );
    }

    #[test]
    fn rejects_nav_without_path_url_items() {
        let text = "[[nav]]\ntext = \"x\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        assert_eq!(
            messages(&report),
            vec!["nav[0] 必须写 path、url 或 items 之一".to_string()]
        );
    }

    #[test]
    fn rejects_nav_path_without_at_prefix() {
        let text = "[[nav]]\ntext = \"x\"\npath = \"demo/_index.md\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        assert_eq!(
            messages(&report),
            vec!["nav[0].path 必须以 @/ 开头（Zola 内容路径）".to_string()]
        );
    }

    #[test]
    fn rejects_bad_target_and_active_match() {
        let text = "[[nav]]\ntext = \"x\"\nurl = \"/a\"\ntarget = \"_new\"\nactive_match = \"(unclosed\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        let messages = messages(&report);
        assert!(
            messages
                .iter()
                .any(|m| m == "nav[0].target 只能是 _blank, _parent, _self, _top"),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.starts_with("nav[0].active_match 不是合法正则：")),
            "{messages:?}"
        );
    }

    #[test]
    fn rejects_empty_localized_table_and_bad_lang_value() {
        let text = "[brand]\n[tagline]\nzh = \"\"\n";
        let report = parse_and_validate(text).expect("应能解析");
        let messages = messages(&report);
        assert!(
            messages.contains(&"brand 不能为空".to_string()),
            "{messages:?}"
        );
        assert!(
            messages.contains(&"tagline.zh 必须是非空字符串".to_string()),
            "{messages:?}"
        );
    }

    #[test]
    fn rejects_unknown_top_level_key() {
        // 键名排序按字节（对齐 Python 的 sorted(set(...))）；license 缺席本身不算错。
        let text = "licence = \"BSD-2-Clause\"\nzoo = 1\n";
        let report = parse_and_validate(text).expect("应能解析");
        assert_eq!(messages(&report), vec!["未知顶层键：licence, zoo"]);
    }

    #[test]
    fn rejects_parent_dir_path() {
        let error = check_file(Path::new("../sep-site.toml")).expect_err("应拒绝");
        assert!(error.to_string().contains("路径不允许包含 .."));
    }

    #[test]
    fn rejects_non_toml_suffix() {
        let error = check_file(Path::new("sep-site.yaml")).expect_err("应拒绝");
        assert!(error.to_string().contains("只接受 .toml"));
    }

    #[test]
    fn rejects_missing_file() {
        let error = check_file(Path::new("tests/definitely-missing.toml")).expect_err("应拒绝");
        assert!(error.to_string().contains("找不到"));
    }

    #[test]
    fn ga4_id_rule_matches_python_fullmatch() {
        assert!(is_ga4_id(b"G-TEST123456"));
        assert!(!is_ga4_id(b"G-"));
        assert!(!is_ga4_id(b"UA-LEGACY123"));
        assert!(!is_ga4_id(b"G-test123456"));
        assert!(!is_ga4_id(b"XG-ABC"));
    }
}
