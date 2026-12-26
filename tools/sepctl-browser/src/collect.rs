//! 事件采集与判定（ARCH §4.3）。
//!
//! 这一层的判定规则是纯函数，可以脱离浏览器单测——这很重要，因为
//! `ERR_ABORTED` 的两遍后处理是本设计里最容易写错、也最容易把假红灌满报告的一条。
//!
//! 关键认知：**CSP 违规只出现在 `Log` 域**，`Runtime.consoleAPICalled` 里看不到。
//! 演示站 `csp = true`，所以 `Log.enable` 不是可选项。

use serde_json::{Value, json};
use std::collections::BTreeSet;

/// 一条 console 记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleEntry {
    /// `error` / `warning` / `assert` / `log` / …
    pub kind: String,
    /// 已序列化的参数。
    pub text: String,
    /// 来源 URL。
    pub url: String,
    /// 行号。
    pub line: u32,
}

/// 一条 `Log.entryAdded`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// `javascript` / `network` / `security` / `deprecation` / `violation` …
    pub source: String,
    /// `verbose` / `info` / `warning` / `error`。
    pub level: String,
    /// 文本。
    pub text: String,
    /// 来源 URL。
    pub url: String,
}

/// 一条原始网络失败（尚未应用两遍规则）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFailure {
    /// 请求 URL。
    pub url: String,
    /// `net::ERR_*`。
    pub error_text: String,
    /// 被拦截原因（非空时丢弃）。
    pub blocked_reason: String,
    /// 资源类型（`Document`/`Script`/`Font`…）。
    pub resource_type: String,
}

/// 一条最终计入报告的失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkFailure {
    /// 请求 URL。
    pub url: String,
    /// 原因。
    pub error_text: String,
    /// 规则名：`aborted_never_succeeded` / `loading_failed` / `http_status` / `mime_suspect`。
    pub rule: String,
    /// 资源类型。
    pub resource_type: String,
}

/// 一次加载的网络采样。
#[derive(Debug, Clone, Default)]
pub struct NetworkSamples {
    /// 所有请求过的 URL（用于"请求数"统计）。
    pub requested: Vec<String>,
    /// 成功响应的 URL（`status < 400`）。
    pub succeeded: BTreeSet<String>,
    /// 原始失败。
    pub failures: Vec<RawFailure>,
    /// 同源 `status >= 400` 的响应。
    pub bad_status: Vec<(String, u32)>,
    /// MIME 可疑（`mimeType` 空且扩展名是字体/wasm/js）。
    pub mime_suspect: Vec<String>,
    /// 被过滤规则丢弃的数量（记录用，不判定）。
    pub dropped: usize,
}

/// 明确不计失败的路径。
///
/// `favicon.ico` 是唯一一项：Chrome 在任何未声明 favicon 的页面上都会自动请求它，
/// 站点没放这个文件就得到 404。它属于外观问题（要不要加 favicon 是主题决策），
/// 不是本次套件要守的能力面；把它计成失败会让每一页都红，从而淹没真正的失败。
/// 显式写出来而不是散在过滤逻辑里，是为了让"我们知道自己忽略了什么"可查。
pub const IGNORED_PATHS: &[&str] = &["/favicon.ico"];

/// 是否是明确忽略的路径。
#[must_use]
pub fn is_ignored(url: &str) -> bool {
    let path = url
        .split("://")
        .nth(1)
        .map_or(url, |rest| match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        });
    let path = path.split(['?', '#']).next().unwrap_or(path);
    IGNORED_PATHS.contains(&path)
}

/// 判定一条 URL 是否属于本次测试的关注范围。
///
/// 丢弃非 http(s)、跨 host、以及被 `blockedReason` 拦掉的请求——否则报告会被
/// `data:`、`blob:`、Chrome 内部流量灌满。
#[must_use]
pub fn in_scope(url: &str, allowed_hosts: &[String]) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    allowed_hosts.iter().any(|host| host == authority)
}

/// 两遍后处理：把原始失败折成最终失败列表。
///
/// 规则（ARCH §4.3）：
///   * 先收集本次加载所有**成功**响应的 URL 集合 `ok_urls`；
///   * `ERR_ABORTED` 且 `url ∈ ok_urls` ⇒ **丢弃**（preload 重复、跳转取消、交互取消）；
///   * 剩余 `ERR_ABORTED` ⇒ 失败，规则名 `aborted_never_succeeded`；
///   * 其它 `error_text` ⇒ 失败，规则名 `loading_failed`；
///   * `blockedReason` 非空的先被丢掉；
///   * 同源 `status >= 400` ⇒ `http_status`；
///   * `mime_suspect` ⇒ `mime_suspect`。
#[must_use]
pub fn finalize(samples: &NetworkSamples) -> Vec<NetworkFailure> {
    let mut out: Vec<NetworkFailure> = Vec::new();
    for failure in &samples.failures {
        if !failure.blocked_reason.is_empty() {
            continue;
        }
        let aborted = failure.error_text.contains("ERR_ABORTED");
        if aborted {
            if samples.succeeded.contains(&failure.url) {
                continue; // 第一遍：同 URL 已经成功过，这次取消是正常现象。
            }
            out.push(NetworkFailure {
                url: failure.url.clone(),
                error_text: failure.error_text.clone(),
                rule: "aborted_never_succeeded".to_string(),
                resource_type: failure.resource_type.clone(),
            });
            continue;
        }
        out.push(NetworkFailure {
            url: failure.url.clone(),
            error_text: failure.error_text.clone(),
            rule: "loading_failed".to_string(),
            resource_type: failure.resource_type.clone(),
        });
    }
    for (url, status) in &samples.bad_status {
        out.push(NetworkFailure {
            url: url.clone(),
            error_text: format!("HTTP {status}"),
            rule: "http_status".to_string(),
            resource_type: String::new(),
        });
    }
    for url in &samples.mime_suspect {
        out.push(NetworkFailure {
            url: url.clone(),
            error_text: "响应缺 MIME 且扩展名是字体/wasm/js".to_string(),
            rule: "mime_suspect".to_string(),
            resource_type: String::new(),
        });
    }
    out
}

/// `mimeType` 为空且扩展名是"必须声明 MIME"的类型时才算可疑。
#[must_use]
pub fn is_mime_suspect(url: &str, mime_type: &str) -> bool {
    if !mime_type.trim().is_empty() {
        return false;
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    [".woff2", ".woff", ".ttf", ".wasm", ".js", ".mjs", ".css"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

/// 失败严重度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// 只报告。
    ReportOnly,
    /// 告警。
    Warn,
    /// 失败。
    Error,
}

/// 一次加载的判定汇总。
#[derive(Debug, Clone, Default)]
pub struct Verdict {
    /// CSP 违规（优先级最高：其它失败可能只是它的后果）。
    pub csp_violations: Vec<LogEntry>,
    /// 失败的 console 记录。
    pub console_errors: Vec<ConsoleEntry>,
    /// 全部 console API 消息（含 log/info/debug/warning/error，供告警审计）。
    pub console_all: Vec<ConsoleEntry>,
    /// 失败的 log 记录（`level == error` 且非 CSP）。
    pub log_errors: Vec<LogEntry>,
    /// 全部 `Log.entryAdded` 条目（含 verbose/info/warning/error 与全部 source，供告警审计）。
    pub log_all: Vec<LogEntry>,
    /// Chrome DevTools Issues（`Audits.issueAdded`）原样记录。
    pub issues: Vec<serde_json::Value>,
    /// 异常。
    pub exceptions: Vec<String>,
    /// 网络失败（已过两遍规则）。
    pub network_failures: Vec<NetworkFailure>,
    /// JS 弹窗。
    pub dialogs: Vec<String>,
}

impl Verdict {
    /// 是否失败。
    #[must_use]
    pub fn failed(&self) -> bool {
        !self.csp_violations.is_empty()
            || !self.console_errors.is_empty()
            || !self.log_errors.is_empty()
            || !self.exceptions.is_empty()
            || !self.network_failures.is_empty()
            || !self.dialogs.is_empty()
    }

    /// 序列化进报告。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "csp_violations": self.csp_violations.iter().map(|entry| json!({
                "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
            })).collect::<Vec<_>>(),
            "console": self.console_errors.iter().map(|entry| json!({
                "type": entry.kind, "text": entry.text, "url": entry.url, "line": entry.line,
            })).collect::<Vec<_>>(),
            "console_all": self.console_all.iter().map(|entry| json!({
                "type": entry.kind, "text": entry.text, "url": entry.url, "line": entry.line,
            })).collect::<Vec<_>>(),
            "log_errors": self.log_errors.iter().map(|entry| json!({
                "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
            })).collect::<Vec<_>>(),
            "log_all": self.log_all.iter().map(|entry| json!({
                "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
            })).collect::<Vec<_>>(),
            "issues": self.issues,
            "exceptions": self.exceptions,
            "network": { "failed": self.network_failures.iter().map(|failure| json!({
                "url": failure.url, "error": failure.error_text,
                "rule": failure.rule, "type": failure.resource_type,
            })).collect::<Vec<_>>() },
            "dialogs": self.dialogs,
            "failed": self.failed(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts() -> Vec<String> {
        vec!["127.0.0.1:8899".to_string()]
    }

    #[test]
    fn scope_filters_schemes_and_hosts() {
        assert!(in_scope("http://127.0.0.1:8899/css/a.css", &hosts()));
        assert!(!in_scope("data:image/png;base64,AAAA", &hosts()));
        assert!(!in_scope("blob:http://127.0.0.1:8899/x", &hosts()));
        assert!(!in_scope(
            "https://www.googletagmanager.com/gtag/js",
            &hosts()
        ));
        assert!(in_scope(
            "https://www.googletagmanager.com/gtag/js",
            &["www.googletagmanager.com".to_string()]
        ));
    }

    #[test]
    fn aborted_with_previous_success_is_dropped() {
        let mut samples = NetworkSamples::default();
        samples
            .succeeded
            .insert("http://127.0.0.1:8899/fonts/a.woff2".to_string());
        samples.failures.push(RawFailure {
            url: "http://127.0.0.1:8899/fonts/a.woff2".to_string(),
            error_text: "net::ERR_ABORTED".to_string(),
            blocked_reason: String::new(),
            resource_type: "Font".to_string(),
        });
        assert!(finalize(&samples).is_empty());
    }

    #[test]
    fn aborted_never_succeeded_is_a_failure() {
        let mut samples = NetworkSamples::default();
        samples.failures.push(RawFailure {
            url: "http://127.0.0.1:8899/js/math.js".to_string(),
            error_text: "net::ERR_ABORTED".to_string(),
            blocked_reason: String::new(),
            resource_type: "Script".to_string(),
        });
        let failures = finalize(&samples);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].rule, "aborted_never_succeeded");
    }

    #[test]
    fn blocked_and_other_failures() {
        let mut samples = NetworkSamples::default();
        samples.failures.push(RawFailure {
            url: "http://127.0.0.1:8899/a.js".to_string(),
            error_text: "net::ERR_FAILED".to_string(),
            blocked_reason: "inspector".to_string(),
            resource_type: "Script".to_string(),
        });
        samples.failures.push(RawFailure {
            url: "http://127.0.0.1:8899/b.js".to_string(),
            error_text: "net::ERR_CONNECTION_REFUSED".to_string(),
            blocked_reason: String::new(),
            resource_type: "Script".to_string(),
        });
        let failures = finalize(&samples);
        assert_eq!(failures.len(), 1, "blockedReason 非空的先被丢掉");
        assert_eq!(failures[0].rule, "loading_failed");
    }

    #[test]
    fn http_status_and_mime_suspect() {
        let mut samples = NetworkSamples::default();
        samples
            .bad_status
            .push(("http://127.0.0.1:8899/nope.js".to_string(), 404));
        samples
            .mime_suspect
            .push("http://127.0.0.1:8899/fonts/a.woff2".to_string());
        let failures = finalize(&samples);
        let rules: Vec<&str> = failures
            .iter()
            .map(|failure| failure.rule.as_str())
            .collect();
        assert!(rules.contains(&"http_status"));
        assert!(rules.contains(&"mime_suspect"));
    }

    #[test]
    fn favicon_is_the_only_ignored_path() {
        assert!(is_ignored("http://127.0.0.1:8899/favicon.ico"));
        assert!(!is_ignored("http://127.0.0.1:8899/css/tokens.css"));
        assert!(!is_ignored("http://127.0.0.1:8899/favicon.png"));
        assert_eq!(IGNORED_PATHS, &["/favicon.ico"]);
    }

    #[test]
    fn mime_suspect_rule() {
        assert!(is_mime_suspect("http://x/a.woff2", ""));
        assert!(is_mime_suspect("http://x/a.wasm", "  "));
        assert!(!is_mime_suspect("http://x/a.woff2", "font/woff2"));
        assert!(!is_mime_suspect("http://x/a.png", ""));
    }

    #[test]
    fn verdict_reports_json_shape() {
        let verdict = Verdict {
            csp_violations: vec![LogEntry {
                source: "security".to_string(),
                level: "error".to_string(),
                text: "Refused to load the script".to_string(),
                url: "http://127.0.0.1:8899/".to_string(),
            }],
            ..Verdict::default()
        };
        assert!(verdict.failed(), "CSP 违规必须计入失败");
        let json = verdict.to_json();
        assert_eq!(json["csp_violations"][0]["source"], json!("security"));
        assert_eq!(json["failed"], json!(true));
        assert!(
            json["network"]["failed"]
                .as_array()
                .expect("数组")
                .is_empty()
        );
    }
}
