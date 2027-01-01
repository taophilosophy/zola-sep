//! allowlist 的解析与到期校验（ARCH §6.5）。
//!
//! 两份 allowlist 的 schema 不同，但共同的硬规矩只有一条：**不许匿名豁免**。
//! 每一条都必须写清"为什么放它过去"（`reason`）与"何时必须回头收拾"（`expires`）；
//! 浏览器侧的条目还必须带 `issue`，因为 axe/console 的豁免一定要有人跟进。
//!
//! 到期是**自动收紧**机制：`expires` 过期的条目视为失效，原违规重新计入失败。
//! 这条是 T12（axe allowlist）的硬依赖，所以在本轮就实现并带单测。
//!
//! 日期不引入 `chrono`/`time`：这里只需要"比大小"和"是不是合法日期"，
//! 用 Howard Hinnant 的 `days_from_civil` 二十行就够，少一个依赖少一份供应链面。

use crate::Error;
use crate::format::Finding;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use toml::Value;

/// allowlist 的种类，决定哪些字段是必填的。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowlistKind {
    /// `tests/browser/allowlist.toml`：console/网络/axe 的已知例外。
    /// 必填 `reason` + `issue` + `expires`。
    Browser,
    /// `tests/links/allowlist.toml`：外链 flaky 例外。
    /// 必填 `reason` + `expires`；`issue` 可选（按 host 豁免常常没有对应工单）。
    Links,
}

impl AllowlistKind {
    /// 供报告与消息使用的名字。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::Links => "links",
        }
    }

    /// 是否强制要求 `issue`。
    #[must_use]
    pub fn requires_issue(self) -> bool {
        matches!(self, Self::Browser)
    }
}

/// 一个公历日期（只到日）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    /// 年（公历，允许 1..=9999）。
    pub year: i64,
    /// 月（1..=12）。
    pub month: u32,
    /// 日（1..=31，且不超过当月天数）。
    pub day: u32,
}

impl Date {
    /// 构造并校验一个日期。
    #[must_use]
    pub fn new(year: i64, month: u32, day: u32) -> Option<Self> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        if day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// 解析 `YYYY-MM-DD`（严格：必须是 4 位年、2 位月、2 位日）。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        static RE: OnceLock<Option<Regex>> = OnceLock::new();
        let regex = RE
            .get_or_init(|| Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$").ok())
            .as_ref()?;
        let captures = regex.captures(text)?;
        let year = captures.get(1)?.as_str().parse::<i64>().ok()?;
        let month = captures.get(2)?.as_str().parse::<u32>().ok()?;
        let day = captures.get(3)?.as_str().parse::<u32>().ok()?;
        Self::new(year, month, day)
    }

    /// 相对 Unix epoch 的天数（用于比大小）。
    #[must_use]
    pub fn days_since_epoch(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    /// 今天的日期（本地时钟，按 UTC 起点算天数即可——比较只精确到日）。
    #[must_use]
    pub fn today() -> Self {
        let days = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |delta| {
                i64::try_from(delta.as_secs() / 86_400).unwrap_or(0)
            });
        civil_from_days(days)
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// 当月天数。
fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// 闰年判定（公历）。
fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Howard Hinnant `days_from_civil`：公历 → 相对 1970-01-01 的天数。
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 {
        year.saturating_sub(1)
    } else {
        year
    };
    let era = if year >= 0 {
        year
    } else {
        year.saturating_sub(399)
    } / 400;
    let year_of_era = year.saturating_sub(era.saturating_mul(400));
    let shifted_month = if month > 2 {
        i64::from(month).saturating_sub(3)
    } else {
        i64::from(month).saturating_add(9)
    };
    let day_of_year = 153i64.saturating_mul(shifted_month).saturating_add(2) / 5;
    let day_of_year = day_of_year.saturating_add(i64::from(day)).saturating_sub(1);
    let day_of_era = year_of_era
        .saturating_mul(365)
        .saturating_add(year_of_era / 4)
        .saturating_sub(year_of_era / 100)
        .saturating_add(day_of_year);
    era.saturating_mul(146_097)
        .saturating_add(day_of_era)
        .saturating_sub(719_468)
}

/// Howard Hinnant `civil_from_days`：天数的逆运算。
fn civil_from_days(days: i64) -> Date {
    let days = days.saturating_add(719_468);
    let era = if days >= 0 {
        days
    } else {
        days.saturating_sub(146_096)
    } / 146_097;
    let day_of_era = days.saturating_sub(era.saturating_mul(146_097));
    let year_of_era = day_of_era
        .saturating_sub(day_of_era / 1460)
        .saturating_add(day_of_era / 36_524)
        .saturating_sub(day_of_era / 146_096)
        / 365;
    let year = year_of_era.saturating_add(era.saturating_mul(400));
    let day_of_year = day_of_era.saturating_sub(
        365i64
            .saturating_mul(year_of_era)
            .saturating_add(year_of_era / 4)
            .saturating_sub(year_of_era / 100),
    );
    let shifted_month = 5i64.saturating_mul(day_of_year).saturating_add(2) / 153;
    let day = day_of_year
        .saturating_sub(153i64.saturating_mul(shifted_month).saturating_add(2) / 5)
        .saturating_add(1);
    let month = if shifted_month < 10 {
        shifted_month.saturating_add(3)
    } else {
        shifted_month.saturating_sub(9)
    };
    Date {
        year: if month <= 2 {
            year.saturating_add(1)
        } else {
            year
        },
        month: u32::try_from(month).unwrap_or(1),
        day: u32::try_from(day).unwrap_or(1),
    }
}

/// 一条 allowlist 条目。
#[derive(Debug, Clone)]
pub struct AllowlistEntry {
    /// 条目标识：显式 `id`，或由关键字段合成（如 `axe:color-contrast`、`host:doi.org`）。
    pub id: String,
    /// 为什么放它过去。
    pub reason: String,
    /// 跟进链接（浏览器侧必填）。
    pub issue: String,
    /// 到期日 `YYYY-MM-DD`。
    pub expires: Date,
    /// 原始字段，供 T12 的匹配使用（本层不解释）。
    pub fields: toml::Table,
}

impl AllowlistEntry {
    /// 是否仍然有效（未过期）。`expires` 当天仍有效，次日起失效。
    #[must_use]
    pub fn is_valid_at(&self, today: Date) -> bool {
        self.expires >= today
    }
}

/// 一份解析后的 allowlist。
#[derive(Debug, Clone)]
pub struct Allowlist {
    /// 文件路径（便于报告）。
    pub path: PathBuf,
    /// 种类。
    pub kind: AllowlistKind,
    /// 全部条目（包含已过期的，调用方用 `is_valid_at` 过滤）。
    pub entries: Vec<AllowlistEntry>,
    /// 解析期诊断。
    pub findings: Vec<Finding>,
}

impl Allowlist {
    /// 当前有效的条目。
    #[must_use]
    pub fn valid_at(&self, today: Date) -> Vec<&AllowlistEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.is_valid_at(today))
            .collect()
    }

    /// 是否存在 error 级诊断（schema 违规/过期/日期非法）。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == crate::format::Level::Error)
    }
}

/// 读取并校验一份 allowlist；IO 与 TOML 语法错误返回 `Err`（退出 4）。
///
/// # Errors
///
/// 文件读取失败或 TOML 解析失败时返回错误。
pub fn load(path: &Path, kind: AllowlistKind) -> Result<Allowlist, Error> {
    load_at(path, kind, Date::today())
}

/// 同上，但"今天"由调用方给定（单测用）。
///
/// # Errors
///
/// 文件读取失败或 TOML 解析失败时返回错误。
pub fn load_at(path: &Path, kind: AllowlistKind, today: Date) -> Result<Allowlist, Error> {
    let text = std::fs::read_to_string(path).map_err(|error| Error::io(path, error))?;
    parse(&text, path, kind, today)
}

/// 解析一段 allowlist 文本。
///
/// 结构约定：顶层一个 `[[allow]]` 数组（与 ARCH §6.5 的两份示例一致）。
/// 缺失 `[[allow]]` 视为空表——占位文件就是这种形态。
///
/// # Errors
///
/// TOML 解析失败或顶层不是表时返回错误。
pub fn parse(
    text: &str,
    path: &Path,
    kind: AllowlistKind,
    today: Date,
) -> Result<Allowlist, Error> {
    let data: Value = toml::from_str(text).map_err(|error| Error::parse(path.display(), error))?;
    let display = path.display().to_string();
    let mut findings: Vec<Finding> = Vec::new();
    let mut entries: Vec<AllowlistEntry> = Vec::new();

    let table = data
        .as_table()
        .ok_or_else(|| Error::parse(display.clone(), "allowlist 顶层必须是 TOML 表"))?;

    let allow_items = match table.get("allow") {
        None => Vec::new(),
        Some(Value::Array(items)) => items.clone(),
        Some(_) => {
            findings.push(Finding::error(
                format!("allowlist/not-array:{}", kind.as_str()),
                format!("{display}: allow 必须是 [[allow]] 数组"),
            ));
            Vec::new()
        }
    };

    for (index, item) in allow_items.iter().enumerate() {
        let here = format!("allow[{index}]");
        let Some(entry_table) = item.as_table() else {
            findings.push(Finding::error(
                format!("allowlist/not-table:{}:{index}", kind.as_str()),
                format!("{display}: {here} 必须是表"),
            ));
            continue;
        };

        let reason = entry_table
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if reason.is_empty() {
            findings.push(Finding::error(
                format!("allowlist/missing-reason:{}:{index}", kind.as_str()),
                format!("{display}: {here} 缺少 reason（不允许匿名豁免）"),
            ));
        }

        let issue = entry_table
            .get("issue")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if issue.is_empty() && kind.requires_issue() {
            findings.push(Finding::error(
                format!("allowlist/missing-issue:{}:{index}", kind.as_str()),
                format!("{display}: {here} 缺少 issue（豁免必须有跟进链接）"),
            ));
        }

        let expires = match entry_table.get("expires").and_then(expires_text) {
            None => {
                findings.push(Finding::error(
                    format!("allowlist/missing-expires:{}:{index}", kind.as_str()),
                    format!("{display}: {here} 缺少 expires（YYYY-MM-DD）"),
                ));
                continue;
            }
            Some(text_value) => match Date::parse(&text_value) {
                None => {
                    findings.push(Finding::error(
                        format!("allowlist/bad-expires:{}:{index}", kind.as_str()),
                        format!("{display}: {here}.expires 不是合法日期 YYYY-MM-DD：{text_value}"),
                    ));
                    continue;
                }
                Some(parsed_date) => parsed_date,
            },
        };

        if expires < today {
            findings.push(Finding::error(
                format!("allowlist/expired:{}:{index}", kind.as_str()),
                format!("{display}: {here} 已于 {expires} 过期，豁免失效"),
            ));
        }

        let id = derive_id(entry_table, index, kind);
        entries.push(AllowlistEntry {
            id,
            reason,
            issue,
            expires,
            fields: entry_table.clone(),
        });
    }

    Ok(Allowlist {
        path: path.to_path_buf(),
        kind,
        entries,
        findings,
    })
}

/// 把 `expires` 的 TOML 值折成字符串。
///
/// 接受两种写法：TOML 日期 `expires = 2027-03-01`（ARCH §6.5 的写法）与
/// 字符串 `expires = "2027-03-01"`（人手写时常带引号）。其它类型直接失败。
fn expires_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_string()),
        // toml 把 `2027-03-01` 解析成 Datetime；只有纯日期（无时间、无偏移）才接受。
        Value::Datetime(datetime) => Some(datetime.to_string()),
        _ => None,
    }
}

/// 合成条目标识：优先显式 `id`，否则用最有辨识度的关键字段。
fn derive_id(entry_table: &toml::Table, index: usize, kind: AllowlistKind) -> String {
    if let Some(id) = entry_table.get("id").and_then(Value::as_str)
        && !id.trim().is_empty()
    {
        return id.trim().to_string();
    }
    let pick = |key: &str| {
        entry_table
            .get(key)
            .and_then(Value::as_str)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    match kind {
        AllowlistKind::Browser => {
            if let Some(rule) = pick("rule") {
                return format!("axe:{rule}");
            }
            if let Some(host) = pick("match") {
                return format!("browser:{host}");
            }
        }
        AllowlistKind::Links => {
            if let Some(host) = pick("host") {
                return format!("links:{host}");
            }
        }
    }
    format!("{}#{}", kind.as_str(), index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        Date::parse(text).expect("测试里的日期必须合法")
    }

    fn parse_text(text: &str, kind: AllowlistKind, today: &str) -> Allowlist {
        parse(
            text,
            Path::new("tests/browser/allowlist.toml"),
            kind,
            date(today),
        )
        .expect("解析不应失败")
    }

    const VALID: &str = r#"
[[allow]]
target   = "reading"
page     = "/en/demo/entry/"
kind     = "console"
match    = "Refused to execute inline script"
rule     = ""
reason   = "GitHub Pages 注入的 404 处理脚本，源码不可改"
issue    = "https://github.com/taophilosophy/zola-sep/issues/123"
expires  = 2027-03-01
"#;

    #[test]
    fn accepts_a_complete_entry() {
        let list = parse_text(VALID, AllowlistKind::Browser, "2026-12-12");
        assert!(!list.has_errors(), "{:?}", list.findings);
        assert_eq!(list.entries.len(), 1);
        let entry = &list.entries[0];
        assert_eq!(entry.expires, date("2027-03-01"));
        assert_eq!(
            entry.issue,
            "https://github.com/taophilosophy/zola-sep/issues/123"
        );
        assert!(entry.is_valid_at(date("2027-03-01")), "到期当天仍有效");
        assert!(!entry.is_valid_at(date("2027-03-02")), "次日失效");
    }

    #[test]
    fn rejects_expired_entry() {
        let list = parse_text(VALID, AllowlistKind::Browser, "2027-03-02");
        assert!(list.has_errors());
        assert_eq!(list.findings.len(), 1);
        assert!(
            list.findings[0]
                .message
                .contains("已于 2027-03-01 过期，豁免失效")
        );
        assert!(list.valid_at(date("2027-03-02")).is_empty());
    }

    #[test]
    fn rejects_missing_reason() {
        let text = r#"
[[allow]]
rule    = "color-contrast"
issue   = "https://github.com/taophilosophy/zola-sep/issues/9"
expires = 2027-03-01
"#;
        let list = parse_text(text, AllowlistKind::Browser, "2026-12-12");
        assert!(list.has_errors());
        assert!(list.findings[0].message.contains("缺少 reason"));
    }

    #[test]
    fn rejects_missing_issue_for_browser_entries() {
        let text = r#"
[[allow]]
rule    = "color-contrast"
reason  = "第三方配色无法调整"
expires = 2027-03-01
"#;
        let list = parse_text(text, AllowlistKind::Browser, "2026-12-12");
        assert!(list.has_errors());
        assert!(list.findings[0].message.contains("缺少 issue"));
    }

    #[test]
    fn links_entries_do_not_require_issue() {
        let text = r#"
[[allow]]
host    = "doi.org"
status  = [403, 429]
reason  = "Crossref 对 HEAD 请求返回 403"
expires = 2027-06-01
"#;
        let list = parse_text(text, AllowlistKind::Links, "2026-12-12");
        assert!(!list.has_errors(), "{:?}", list.findings);
        assert_eq!(list.entries[0].id, "links:doi.org");
    }

    #[test]
    fn rejects_malformed_date() {
        let text = r#"
[[allow]]
rule    = "color-contrast"
reason  = "x"
issue   = "https://example.com/1"
expires = "2027-3-1"
"#;
        let list = parse_text(text, AllowlistKind::Browser, "2026-12-12");
        assert!(list.has_errors());
        assert!(
            list.findings
                .iter()
                .any(|f| f.message.contains("不是合法日期 YYYY-MM-DD：2027-3-1"))
        );
    }

    #[test]
    fn rejects_impossible_date() {
        assert!(Date::parse("2027-02-30").is_none());
        assert!(Date::parse("2027-13-01").is_none());
        assert!(Date::parse("2027-00-10").is_none());
        assert!(Date::parse("2028-02-29").is_some(), "2028 是闰年");
        assert!(Date::parse("2027-02-29").is_none(), "2027 不是闰年");
    }

    #[test]
    fn empty_allowlist_is_valid() {
        let list = parse_text("# 只有注释\n", AllowlistKind::Browser, "2026-12-12");
        assert!(!list.has_errors());
        assert!(list.entries.is_empty());
    }

    #[test]
    fn day_arithmetic_round_trips() {
        for text in ["1970-01-01", "2000-02-29", "2026-12-12", "2027-06-01"] {
            let parsed = date(text);
            let round_trip = civil_from_days(parsed.days_since_epoch());
            assert_eq!(round_trip, parsed, "{text}");
        }
        assert_eq!(date("1970-01-01").days_since_epoch(), 0);
        assert_eq!(date("1970-01-02").days_since_epoch(), 1);
    }

    #[test]
    fn today_is_a_valid_date() {
        let today = Date::today();
        assert!(today.year >= 2024);
        assert_eq!(Date::parse(&today.to_string()), Some(today));
    }
}
