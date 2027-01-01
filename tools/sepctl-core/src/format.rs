//! Human / Json 双输出与 Findings 渲染。
//!
//! **human 措辞逐字对齐旧脚本**（ARCH §T01-4）：`error:` / `warn:` 前缀、每行的句法、
//! 末行汇总的句式都被文档与 issue 引用，改一个字符就是一处分叉。为此：
//!   * `Finding::message` 里已经包含了旧脚本塞在同一行里的路径/键名片段
//!     （例如 `nav[0].url 只允许 …`、`demo/entry/index.html: img 缺少 alt 属性`），
//!     渲染层只负责加 `error: ` / `warn: ` 前缀，不再自行拼路径，避免双重前缀；
//!   * 输出顺序固定为「先全部 warn，再全部 error」——`tools/audit` 与
//!     `check-i18n.sh` 都是这个顺序，反过来会让 diff 噪声遮挡真正的错误。
//!
//! json 模式遵守 ARCH §2.1：**stdout 只有一个 JSON 对象**，其它一律进 stderr。

use crate::exit::{EXIT_FAIL, EXIT_OK};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// 全局 `--format` 的取值。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    /// 给人看：逐条 `error:`/`warn:` + 末行汇总。
    #[default]
    Human,
    /// 给机器看：stdout 只一个 JSON 对象。
    Json,
}

/// 诊断级别。只有两级——旧脚本从没出现过第三种前缀。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// 告警：不改变退出码。
    Warn,
    /// 错误：出现即让该子命令以 `1` 退出。
    Error,
}

impl Level {
    /// 行首前缀，与旧脚本的 `print("error: …")` 完全一致。
    #[must_use]
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// 序列化进 json 的字符串。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// 一条诊断。
///
/// `code` 是稳定的机器可读标识（如 `site/unknown-key`），供后续 allowlist 与
/// 报告分组使用；`path`/`line` 在 human 输出里**不**自动拼进 message，
/// 因为旧脚本把路径拼进了 message 的不同位置，自动再加一个前缀会破坏逐字等价。
#[derive(Clone, Debug)]
pub struct Finding {
    /// 级别。
    pub level: Level,
    /// 稳定的机器可读标识。
    pub code: String,
    /// 相关文件（相对仓库根）。
    pub path: Option<PathBuf>,
    /// 相关行号（1 起）。
    pub line: Option<u32>,
    /// 人读消息；已含旧脚本要求的路径/键名片段。
    pub message: String,
    /// 修复提示（可空）。
    pub hint: Option<String>,
    /// `true` 时 human 输出**不加** `error:`/`warn:` 前缀，直接打 message。
    ///
    /// 为什么需要：`scripts/snapshot.py` 的两条中止消息（`缺少构建产物：…`、
    /// `缺少快照 …`）是裸 `print(msg, file=sys.stderr)`，没有前缀。为了逐字等价，
    /// 渲染层必须能表达"无前缀"。
    pub bare: bool,
}

impl Finding {
    /// 构造一条 error。
    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Error,
            code: code.into(),
            path: None,
            line: None,
            message: message.into(),
            hint: None,
            bare: false,
        }
    }

    /// 构造一条 warn。
    pub fn warn(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Warn,
            code: code.into(),
            path: None,
            line: None,
            message: message.into(),
            hint: None,
            bare: false,
        }
    }

    /// 构造一条 **不带前缀** 的 error（对齐旧脚本的裸 `print(..., file=sys.stderr)`）。
    pub fn bare_error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::error(code, message).without_prefix()
    }

    /// 标记"human 输出不加前缀"。
    #[must_use]
    pub fn without_prefix(mut self) -> Self {
        self.bare = true;
        self
    }

    /// 附上相关路径（不进 human 输出）。
    #[must_use]
    pub fn at_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// 附上行号（不进 human 输出）。
    #[must_use]
    pub fn at_line(mut self, line: u32) -> Self {
        self.line = Some(line);
        self
    }

    /// 附上修复提示。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 旧脚本的一整行：`error: <message>`；`bare` 时只有 message。
    #[must_use]
    pub fn human_line(&self) -> String {
        if self.bare {
            self.message.clone()
        } else {
            format!("{}: {}", self.level.prefix(), self.message)
        }
    }

    /// 序列化为 json 对象。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "level": self.level.as_str(),
            "code": self.code,
            "path": self.path.as_ref().map(|p| p.display().to_string()),
            "line": self.line,
            "message": self.message,
            "hint": self.hint,
            "bare": self.bare,
        })
    }
}

/// 一次子命令运行的诊断收集器。
#[derive(Debug)]
pub struct Reporter {
    format: OutputFormat,
    findings: Vec<Finding>,
}

impl Reporter {
    /// 按全局 `--format` 建立收集器。
    #[must_use]
    pub fn new(format: OutputFormat) -> Self {
        Self {
            format,
            findings: Vec::new(),
        }
    }

    /// 当前输出格式。
    #[must_use]
    pub fn format(&self) -> OutputFormat {
        self.format
    }

    /// 追加一条 error。
    pub fn error(&mut self, code: impl Into<String>, message: impl Into<String>) {
        self.findings.push(Finding::error(code, message));
    }

    /// 追加一条 warn。
    pub fn warn(&mut self, code: impl Into<String>, message: impl Into<String>) {
        self.findings.push(Finding::warn(code, message));
    }

    /// 追加一条现成的 Finding。
    pub fn push(&mut self, finding: Finding) {
        self.findings.push(finding);
    }

    /// 批量追加。
    pub fn extend(&mut self, findings: impl IntoIterator<Item = Finding>) {
        self.findings.extend(findings);
    }

    /// 只读访问全部诊断。
    #[must_use]
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// error 条数。
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == Level::Error)
            .count()
    }

    /// warn 条数。
    #[must_use]
    pub fn warn_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == Level::Warn)
            .count()
    }

    /// 是否有 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// human 模式下把诊断打到 stderr：先全部 warn，再全部 error。
    ///
    /// json 模式什么都不做——诊断已经在 stdout 的 JSON 里，重复打一遍会让
    /// "stdout 只有一个对象"这条约定变得难测。
    pub fn emit(&self) {
        if self.format == OutputFormat::Json {
            return;
        }
        for finding in &self.findings {
            if finding.level == Level::Warn {
                eprintln!("{}", finding.human_line());
            }
        }
        for finding in &self.findings {
            if finding.level == Level::Error {
                eprintln!("{}", finding.human_line());
            }
        }
    }

    /// 收尾：human 打汇总行、json 打单对象，并给出退出码。
    ///
    /// `ok_line` 是全部通过时的 stdout 末行（逐字对齐旧脚本）；
    /// `fail_line` 是存在 error 时的 stderr 末行，**调用方需自带前导 `\n`**，
    /// 因为旧脚本用 `print(f"\n…")` 制造空行。
    /// `payload` 是 json 模式额外要带的命令专有字段（必须是对象）。
    #[must_use]
    pub fn finish(&self, ok_line: &str, fail_line: &str, payload: Option<Value>) -> u8 {
        match self.format {
            OutputFormat::Human => {
                self.emit();
                if self.has_errors() {
                    eprintln!("{fail_line}");
                    EXIT_FAIL
                } else {
                    println!("{ok_line}");
                    EXIT_OK
                }
            }
            OutputFormat::Json => {
                println!("{}", self.json_report(payload));
                if self.has_errors() {
                    EXIT_FAIL
                } else {
                    EXIT_OK
                }
            }
        }
    }

    /// 构造 json 报告对象：`{status, findings, …payload}`。
    #[must_use]
    pub fn json_report(&self, payload: Option<Value>) -> Value {
        let mut object = Map::new();
        object.insert(
            "status".to_string(),
            Value::String(if self.has_errors() { "fail" } else { "ok" }.to_string()),
        );
        object.insert(
            "findings".to_string(),
            Value::Array(self.findings.iter().map(Finding::to_json).collect()),
        );
        object.insert("error_count".to_string(), json!(self.error_count()));
        object.insert("warn_count".to_string(), json!(self.warn_count()));
        match payload {
            Some(Value::Object(extra)) => {
                for (key, value) in extra {
                    object.insert(key, value);
                }
            }
            Some(other) => {
                object.insert("result".to_string(), other);
            }
            None => {}
        }
        Value::Object(object)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_line_matches_legacy_prefix() {
        let finding = Finding::error("site/unknown-key", "未知顶层键：foo");
        assert_eq!(finding.human_line(), "error: 未知顶层键：foo");

        let warning = Finding::warn(
            "i18n/unreferenced",
            "键 nav_zola 未被模板直接引用（可能是动态键或预留文案）",
        );
        assert_eq!(
            warning.human_line(),
            "warn: 键 nav_zola 未被模板直接引用（可能是动态键或预留文案）"
        );
    }

    #[test]
    fn bare_finding_has_no_prefix() {
        let finding = Finding::bare_error(
            "snapshot/missing",
            "缺少构建产物：public/index.html（先运行 zola build）",
        );
        assert_eq!(
            finding.human_line(),
            "缺少构建产物：public/index.html（先运行 zola build）"
        );
    }

    #[test]
    fn reporter_counts_by_level() {
        let mut reporter = Reporter::new(OutputFormat::Human);
        reporter.error("a/b", "x");
        reporter.warn("a/c", "y");
        reporter.push(Finding::warn("a/d", "z"));
        assert_eq!(reporter.error_count(), 1);
        assert_eq!(reporter.warn_count(), 2);
        assert!(reporter.has_errors());
    }

    #[test]
    fn json_report_carries_status_and_payload() {
        let mut reporter = Reporter::new(OutputFormat::Json);
        reporter.error("site/unknown-key", "未知顶层键：foo");
        let payload = json!({ "nav_count": 3 });
        let value = reporter.json_report(Some(payload));
        assert_eq!(value["status"], json!("fail"));
        assert_eq!(value["error_count"], json!(1));
        assert_eq!(value["nav_count"], json!(3));
        assert_eq!(value["findings"][0]["level"], json!("error"));
        assert_eq!(value["findings"][0]["code"], json!("site/unknown-key"));
    }

    #[test]
    fn json_report_wraps_non_object_payload() {
        let reporter = Reporter::new(OutputFormat::Json);
        let value = reporter.json_report(Some(json!([1, 2])));
        assert_eq!(value["status"], json!("ok"));
        assert_eq!(value["result"], json!([1, 2]));
    }

    #[test]
    fn finish_returns_ok_without_errors() {
        let reporter = Reporter::new(OutputFormat::Human);
        assert_eq!(reporter.finish("通过", "失败", None), EXIT_OK);
    }

    #[test]
    fn finish_returns_fail_with_errors() {
        let mut reporter = Reporter::new(OutputFormat::Human);
        reporter.error("a/b", "x");
        assert_eq!(reporter.finish("通过", "\n失败", None), EXIT_FAIL);
    }
}
