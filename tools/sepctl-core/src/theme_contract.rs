//! `theme-contract`：`theme.toml` ⇄ `templates/` ⇄ `README.md` 的机械一致性（ARCH §6.2/§6.6）。
//!
//! 主题有两份默认值：`theme.toml` 的 `[extra.sep]`（给人读的真源）与
//! `templates/partials/sep-defaults.html`（"把 templates/ 复制进站点、不装成主题"
//! 时唯一还能生效的那一份）。两份必然可能漂移，所以用门禁挡住。
//!
//! ## 为什么不用正则蛮力
//!
//! Tera 的语句里允许嵌套过滤器、字符串里的 `|`、`{ }` 表参数。纯正则会在
//! 这类地方误伤（本仓 `base.html` 里就有 `fm.aside | default(value=sep_cfg.aside | …)`
//! 这种嵌套）。所以分两层：
//!   1. **结构层**：逐字符扫描，把 `{# #}` 注释段丢掉、`{{ }}` 输出段跳过、
//!      `{% %}` 语句段与 `{{< … />}}` 组件调用段**保留**并记录行号。
//!      跳过时按实际换行数推进行号，所以报告里的行号始终是原文行号。
//!   2. **语句层**：先把语句里的字符串字面量内容替换成等长空格（保留索引），
//!      再在其中找 `sep_cfg.<key>` / `config.extra.sep.<key>`。这样
//!      `{% include "sep_cfg.xxx" %}` 这类字面量不会被当成读取。
//!
//! ## 规则（E01–E15）
//!
//! | 码 | 判据 |
//! | --- | --- |
//! | E01 | 模板读了 `[extra.sep]` 里没有声明的键（3.0 起 allowlist 为空） |
//! | E02 | `[extra.sep]` 声明了但没有任何模板读取（死键，allowlist 初始为空） |
//! | E03 | `sep-defaults.html` 的某个键与 `[extra.sep]` 的类型/字面量不一致 |
//! | E04 | 两边的键集不相等（`i18n` 是表、`outline` 是数组，二者豁免） |
//! | E05 | `sep.setting` 的 `fallback` 写死了字面量，或引用了与 `key` 不匹配的默认值变量 |
//! | E06 | `[extra.sep]` 出现 schema 白名单外的键（防 `pagefnd` 这类拼错） |
//! | E07 | README 配置表的键集 ≠ `[extra.sep]` 键集（3.0 起 allowlist 为空） |
//! | E08 | 出现动态键 `sep_cfg[expr]` / `config.extra.sep[expr]`，无法静态校验 |
//! | E09 | README 配置表的默认值列与 `theme.toml` 不一致 |
//! | E10 | 演示 `zola.toml` 的 `[extra.sep]` 出现 schema 白名单外的键 |
//! | E11 | 演示 `zola.toml` 的 `[extra.sep]` 没列出全部选项 |
//! | E12 | `allowed_schemes` 的 token 不在允许集（`http`／`https`／`https?`／`mailto`／`tel`） |
//! | E13 | `csp_extra` 含双引号、反斜杠或控制字符 |
//! | E14 | `sidebar_source` 不是安全相对路径（拒 `..`、反斜杠、空白、控制字符） |
//! | E15 | `preset` 名不在 `[A-Za-z0-9_-]` 或缺少 `static/sep-i18n/presets/<preset>/{zh,en}.toml` |
//! | E16 | `docs/reference.md` 的扩展契约段（block／component 清单）与模板不一致（含缺标记） |
//! | E17 | `docs/reference.md` 的开关体积表与当前模板／`static/` 实测不一致（手改即红） |
//! | E18 | 模板里把 `@/…` 字面量当 `get_url` 的路径（该文件缺失时 0.23.6 直接构建失败） |

use crate::Error;
use crate::format::Finding;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

/// `[extra.sep]` 的 schema 白名单（ARCH §6.2 的字段表）。
///
/// E06 用它兜"拼错的键"：`pagefnd = true` 这种在 TOML 里完全合法，
/// 模板读不到它、站点以为配上了，是最难查的一类配置事故。
pub const SCHEMA_KEYS: &[&str] = &[
    "preset",
    "nav_mode",
    "toc_per_doc",
    "outline",
    "sidebar",
    "aside",
    "site_title",
    "breadcrumbs",
    "edit_link",
    "last_updated",
    "og_image",
    "sidebar_source",
    "math",
    "lightbox",
    "copy_code",
    "integrity",
    "pagefind",
    "catalog_switch",
    "footer_meta",
    "backlinks",
    "backlinks_limit",
    "reading_time",
    "allowed_schemes",
    "search_result_limit",
    "search_max_pages",
    "csp_extra",
    "csp",
    "i18n",
    "site",
    "doc_key_pattern",
    "toc_skip_key",
    "sitemap_stylesheet",
    "i18n_defaults",
    "preset_i18n_defaults",
];

/// E01 的豁免：模板读了、但 `theme.toml` 故意不设默认的键。
///
/// 3.0 起 `outline_level` 已从模板与 schema 移除（1.x/2.x 的旧别名不再接受），
/// 因此这里没有需要豁免的键；保留常量是为了不改动校验函数的形状。
pub const READ_ALLOW: &[&str] = &[];

/// E04 的豁免：不参与"键集必须相等"比较的键。
///
/// * `i18n` 是**表**不是标量，模板侧默认是 `{}`，与"字面量"不可比；
/// * `outline` 是数组，文本无法回转数组，仍在 base.html 以字面量 `[2, 3]` 提供
///   （单点但不在 sep-defaults.html 里）；
/// * `i18n_defaults`／`preset_i18n_defaults` 是主题词典表（3.2 起由 theme.toml 承载，
///   模板侧回退在 `partials/i18n-defaults.html`，不进标量默认值表）。
pub const DEFAULTS_KEY_ALLOW: &[&str] = &[
    "i18n",
    "site",
    "outline",
    "i18n_defaults",
    "preset_i18n_defaults",
];

/// E07 的豁免：README 里允许出现、但不属于 `[extra.sep]` 的条目。
///
/// 3.0 起 README 不再列 `outline_level`（该键已移除），故为空。
pub const README_ALLOW: &[&str] = &[];

/// E08 的登记表：允许出现动态键访问的位置（文件相对 `templates/` 的 posix 路径）。
///
/// 只有一处：`components/setting.html` 按调用方传入的 `key` 取配置——那正是
/// "页面 → 父分区 → 站点 [extra.sep] 三级覆盖"的唯一实现点。它必须是动态的，
/// 否则每个键都要抄一遍三级覆盖。登记在这里等于"我们知道它动态，且只有它动态"。
pub const DYNAMIC_ALLOW: &[&str] = &["components/setting.html"];

/// 扩展契约段在 `docs/reference.md` 里的起止标记（specs/086 T-19）。
///
/// 段内内容由 `render_extension_contract` 生成：手改会被 E16 判红，
/// 重新生成用 `sepctl theme-contract --update-extension-contract`。
pub const EXT_CONTRACT_START: &str = "<!-- extension-contract:start -->";
/// 扩展契约段的结束标记。
pub const EXT_CONTRACT_END: &str = "<!-- extension-contract:end -->";

/// 扩展契约文档的相对路径（相对仓库根）。
pub const EXT_CONTRACT_DOC: &str = "content/docs/reference.md";

/// 从模板单元里抽出 `{% block name %}` 清单：名称 → 定义所在模板（posix、去重、排序）。
#[must_use]
pub fn collect_blocks(units: &[Unit]) -> BTreeMap<String, Vec<String>> {
    collect_named(units, &UnitKind::Block, block_re())
}

/// 从模板单元里抽出 `{% component name(...) %}` 清单：名称 → 定义所在模板。
///
/// 注意：`{{< sep.xxx />}}` 调用点是 `UnitKind::Component`，但**定义**是
/// `{% component … %}`（`UnitKind::Block`）；这里只看定义，正则也要求 `component` 后
/// 紧跟名字与 `(`，所以不会把调用点算进来。
#[must_use]
pub fn collect_components(units: &[Unit]) -> BTreeMap<String, Vec<String>> {
    collect_named(units, &UnitKind::Block, component_re())
}

fn collect_named(
    units: &[Unit],
    kind: &UnitKind,
    re: Option<&Regex>,
) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(re) = re else {
        return out;
    };
    for unit in units.iter().filter(|unit| &unit.kind == kind) {
        let Some(name) = re
            .captures(&unit.body)
            .and_then(|captures| captures.get(1))
            .map(|matched| matched.as_str().to_string())
        else {
            continue;
        };
        let files = out.entry(name).or_default();
        if !files.contains(&unit.file) {
            files.push(unit.file.clone());
        }
    }
    for files in out.values_mut() {
        files.sort();
    }
    out
}

/// 渲染扩展契约段（markdown 表格：block／component 清单）。
///
/// 顺序取 `BTreeMap` 的键序（稳定）；「定义位置」用反引号包路径，避免文档里的相对链接
/// 在别处被 linkcheck 当成待检链接。整段包在 `{% raw %}` 里：说明文字会写到
/// `{{< … />}}` 字面量，不包住的话 Zola 会把文档当模板求值而报"组件调用缺名字"。
#[must_use]
pub fn render_extension_contract(
    blocks: &BTreeMap<String, Vec<String>>,
    components: &BTreeMap<String, Vec<String>>,
) -> String {
    let mut out = String::new();
    out.push_str("{% raw %}\n");
    out.push_str("**block**（子模板可用 `{{ super() }}` 保留父内容）：\n\n");
    out.push_str("| block | 定义位置 |\n| ---- | ---- |\n");
    for (name, files) in blocks {
        let cells = files
            .iter()
            .map(|f| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join("、");
        let _ = writeln!(out, "| `{name}` | {cells} |");
    }
    out.push_str("\n**component**（Tera 2 组件，模板内以组件调用语法 `{{< … />}}` 使用）：\n\n");
    out.push_str("| 组件 | 定义位置 |\n| ---- | ---- |\n");
    for (name, files) in components {
        let cells = files
            .iter()
            .map(|f| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join("、");
        let _ = writeln!(out, "| `{name}` | {cells} |");
    }
    out.push_str("{% endraw %}\n");
    out
}

/// 在文档文本里定位扩展契约段；缺任一标记返回 `None`。
#[must_use]
pub fn extension_contract_section(text: &str) -> Option<&str> {
    let start = text
        .find(EXT_CONTRACT_START)?
        .checked_add(EXT_CONTRACT_START.len())?;
    let rest = &text[start..];
    let end = rest.find(EXT_CONTRACT_END)?;
    Some(&rest[..end])
}

fn block_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{%-?\s*block\s+([A-Za-z0-9_]+)").ok())
        .as_ref()
}

fn component_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{%-?\s*component\s+([A-Za-z0-9_.-]+)\s*\(").ok())
        .as_ref()
}

/// 一段结构单元。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitKind {
    /// `{% … %}` 语句。
    Block,
    /// `{{< … />}}` 组件调用。
    Component,
}

/// 一个结构单元。
#[derive(Debug, Clone)]
pub struct Unit {
    /// 相对 `templates/` 的文件路径（posix）。
    pub file: String,
    /// 原文行号（1 起）。
    pub line: usize,
    /// 单元种类。
    pub kind: UnitKind,
    /// 单元内文（含定界符）。
    pub body: String,
}

/// `sep-defaults.html` 里一个键的默认值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    /// 布尔。
    Bool(bool),
    /// 整数。
    Int(i64),
    /// 字符串（空字符串也算）。
    Str(String),
    /// 无法归类（数组、表等），只带类型名。
    Other(String),
}

impl Literal {
    /// 从一段文本推断字面量。
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let trimmed = text.trim();
        match trimmed {
            "true" => Self::Bool(true),
            "false" => Self::Bool(false),
            "" => Self::Str(String::new()),
            _ => match trimmed.parse::<i64>() {
                Ok(value) => Self::Int(value),
                Err(_) => Self::Str(trimmed.to_string()),
            },
        }
    }

    /// 从 TOML 值推断字面量。
    #[must_use]
    pub fn from_toml(value: &toml::Value) -> Self {
        match value {
            toml::Value::Boolean(flag) => Self::Bool(*flag),
            toml::Value::Integer(number) => Self::Int(*number),
            toml::Value::String(text) => Self::Str(text.clone()),
            toml::Value::Array(_) => Self::Other("array".to_string()),
            toml::Value::Table(_) => Self::Other("table".to_string()),
            toml::Value::Float(_) => Self::Other("float".to_string()),
            toml::Value::Datetime(_) => Self::Other("datetime".to_string()),
        }
    }

    /// 便于报告的类型名。
    #[must_use]
    pub fn type_name(&self) -> &str {
        match self {
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Str(_) => "string",
            Self::Other(name) => name.as_str(),
        }
    }
}

impl std::fmt::Display for Literal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(flag) => write!(f, "{flag}"),
            Self::Int(number) => write!(f, "{number}"),
            Self::Str(text) => write!(f, "{text:?}"),
            Self::Other(name) => write!(f, "<{name}>"),
        }
    }
}

/// 一次校验的统计。
#[derive(Debug, Clone, Default)]
pub struct Stats {
    /// 模板文件数。
    pub templates: usize,
    /// `[extra.sep]` 的键数。
    pub theme_keys: usize,
    /// 模板里出现的不同读取键数。
    pub read_keys: usize,
    /// `sep-defaults.html` 声明的默认值数。
    pub defaults: usize,
    /// README 配置表的键数。
    pub readme_keys: usize,
}

/// 一次校验的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 统计。
    pub stats: Stats,
    /// 诊断（按 E01…E08 顺序）。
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

    /// 每类规则各报了几条（首跑结果用）。
    #[must_use]
    pub fn counts(&self) -> BTreeMap<String, usize> {
        let mut map: BTreeMap<String, usize> = BTreeMap::new();
        for finding in &self.findings {
            let code = finding
                .code
                .split(':')
                .next()
                .unwrap_or_default()
                .to_string();
            let counter = map.entry(code).or_default();
            *counter = counter.saturating_add(1);
        }
        map
    }
}

/// 三个可覆盖的路径。
///
/// 默认按仓库根推导；显式传入的价值在于安装侧：把本主题装成 submodule 的站点
/// 想校验 `themes/zola-sep/theme.toml` 与自己的 README 时，不必先 cd 过去。
#[derive(Debug, Clone)]
pub struct Paths {
    /// `theme.toml` 的完整路径。
    pub theme: PathBuf,
    /// `templates/` 目录的完整路径。
    pub templates: PathBuf,
    /// `README.md` 的完整路径。
    pub readme: PathBuf,
}

impl Paths {
    /// 按仓库根推导三个默认路径。
    #[must_use]
    pub fn under(root: &Path) -> Self {
        Self {
            theme: root.join("theme.toml"),
            templates: root.join("templates"),
            readme: root.join("README.md"),
        }
    }
}

/// 校验仓库根下的主题契约。
///
/// # Errors
///
/// `theme.toml` 或模板读取、解析失败时返回错误。
pub fn check(root: &Path) -> Result<Report, Error> {
    check_paths(&Paths::under(root))
}

/// `allowed_schemes` 的 token 允许集（逗号分隔，正则片段写法）。
///
/// 模板把逗号换成 `|` 后拼进 `^(...):`：token 不在表内会静默放宽链接 scheme 白名单
/// （`javascript:` 也能过），甚至让正则非法（合法但会构建失败）。
const ALLOWED_SCHEME_TOKENS: &[&str] = &["http", "https", "https?", "mailto", "tel"];

/// 返回 `allowed_schemes` 文本里不在允许集内的 token。
fn bad_scheme_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split(',') {
        let token = token.trim();
        if token.is_empty() || !ALLOWED_SCHEME_TOKENS.contains(&token.to_ascii_lowercase().as_str())
        {
            out.push(token.to_string());
        }
    }
    out
}

/// `csp_extra` 是否会破坏 meta 属性或 CSP：双引号、反斜杠、控制字符一律拒。
fn csp_extra_is_safe(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c == '"' || c == '\\' || c.is_control())
}

/// `sidebar_source` 只允许安全相对路径（`[A-Za-z0-9_-]` 与 `/`）：拒 `..`、反斜杠、空白、控制符。
fn sidebar_source_is_safe(text: &str) -> bool {
    if text.chars().any(|c| c.is_control() || c.is_whitespace()) || text.contains('\\') {
        return false;
    }
    for part in text.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
        if part
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        {
            return false;
        }
    }
    true
}

/// `preset` 名白名单（字符级）。
fn preset_name_is_safe(text: &str) -> bool {
    !text
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

/// 校验 `[extra.sep]` 的安全相关选项值（E12–E15）。`theme.toml` 与演示 `zola.toml` 共用。
fn check_option_values(
    sep: &toml::Table,
    label: &str,
    preset_dicts: Option<&toml::Table>,
    report: &mut Report,
) {
    if let Some(value) = sep.get("allowed_schemes") {
        if let Some(text) = value.as_str() {
            if text.trim().is_empty() {
                report.findings.push(Finding::error(
                    format!("theme-contract/E12:allowed_schemes:{label}"),
                    format!("E12 {label} 的 allowed_schemes 不能为空"),
                ));
            } else {
                for token in bad_scheme_tokens(text) {
                    report.findings.push(Finding::error(
                        format!("theme-contract/E12:allowed_schemes:{label}"),
                        format!(
                            "E12 {label} 的 allowed_schemes 含不允许的 token {token:?}（允许集：{}）",
                            ALLOWED_SCHEME_TOKENS.join(", ")
                        ),
                    ));
                }
            }
        } else {
            report.findings.push(Finding::error(
                format!("theme-contract/E12:allowed_schemes:{label}"),
                format!("E12 {label} 的 allowed_schemes 必须是字符串"),
            ));
        }
    }
    if let Some(value) = sep.get("csp_extra") {
        if let Some(text) = value.as_str() {
            if !csp_extra_is_safe(text) {
                report.findings.push(Finding::error(
                    format!("theme-contract/E13:csp_extra:{label}"),
                    format!("E13 {label} 的 csp_extra 不得含双引号、反斜杠或控制字符"),
                ));
            }
        } else {
            report.findings.push(Finding::error(
                format!("theme-contract/E13:csp_extra:{label}"),
                format!("E13 {label} 的 csp_extra 必须是字符串"),
            ));
        }
    }
    if let Some(value) = sep.get("sidebar_source") {
        if let Some(text) = value.as_str() {
            if !text.is_empty() && !sidebar_source_is_safe(text) {
                report.findings.push(Finding::error(
                    format!("theme-contract/E14:sidebar_source:{label}"),
                    format!(
                        "E14 {label} 的 sidebar_source 只允许 [A-Za-z0-9_-] 的相对路径（拒 ..、反斜杠、空白与控制字符）"
                    ),
                ));
            }
        } else {
            report.findings.push(Finding::error(
                format!("theme-contract/E14:sidebar_source:{label}"),
                format!("E14 {label} 的 sidebar_source 必须是字符串"),
            ));
        }
    }
    if let Some(value) = sep.get("preset") {
        if let Some(text) = value.as_str() {
            let preset = text.trim();
            if !preset.is_empty() {
                if preset_name_is_safe(preset) {
                    for lang in ["zh", "en"] {
                        let has_dict = preset_dicts
                            .and_then(|table| table.get(preset))
                            .and_then(toml::Value::as_table)
                            .and_then(|table| table.get(lang))
                            .and_then(toml::Value::as_table)
                            .is_some_and(|table| !table.is_empty());
                        if !has_dict {
                            report.findings.push(Finding::error(
                                format!("theme-contract/E15:preset:{label}"),
                                format!(
                                    "E15 {label} 的 preset={preset} 缺少词典 theme.toml [extra.sep.preset_i18n_defaults.{preset}.{lang}]"
                                ),
                            ));
                        }
                    }
                } else {
                    report.findings.push(Finding::error(
                        format!("theme-contract/E15:preset:{label}"),
                        format!("E15 {label} 的 preset 名 {preset:?} 只允许 [A-Za-z0-9_-]"),
                    ));
                }
            }
        } else {
            report.findings.push(Finding::error(
                format!("theme-contract/E15:preset:{label}"),
                format!("E15 {label} 的 preset 必须是字符串"),
            ));
        }
    }
}

/// 按显式路径校验主题契约。
///
/// # Errors
///
/// `theme.toml`、模板、演示 `zola.toml` 或 `docs/reference.md` 读取/解析失败时返回错误。
#[allow(
    clippy::too_many_lines,
    reason = "E01–E18 逐条规则共享同一份解析结果与诊断顺序，拆分反而破坏规则表可读性"
)]
pub fn check_paths(paths: &Paths) -> Result<Report, Error> {
    let theme_path = &paths.theme;
    let text = std::fs::read_to_string(theme_path).map_err(|error| Error::io(theme_path, error))?;
    let theme: toml::Value =
        toml::from_str(&text).map_err(|error| Error::parse(theme_path.display(), error))?;
    let sep = theme
        .get("extra")
        .and_then(|extra| extra.get("sep"))
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();

    let templates_dir = &paths.templates;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(templates_dir).sort_by_file_name() {
        let entry = entry.map_err(|error| Error::Other(format!("遍历 templates 失败：{error}")))?;
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "html" || extension == "xml")
        {
            files.push(entry.into_path());
        }
    }

    let mut units: Vec<Unit> = Vec::new();
    // E18 要在**原始文本**上查：`get_url(path="@/…")` 通常写在 `{{ … }}` 输出表达式里，
    // 而 `scan_template` 会把输出表达式整段丢弃（那对"配置读取"分析是对的，对
    // "模板里有没有这串字面量"就不对了——第一版挂在 units 上，负向实测没变红）。
    let mut raw_templates: Vec<(String, String)> = Vec::new();
    for file in &files {
        let label = relative_posix(templates_dir, file);
        let body = std::fs::read_to_string(file).map_err(|error| Error::io(file, error))?;
        units.extend(scan_template(&label, &body));
        raw_templates.push((label, body));
    }

    let defaults_path = templates_dir.join("partials").join("sep-defaults.html");
    let defaults_text = std::fs::read_to_string(&defaults_path)
        .map_err(|error| Error::io(&defaults_path, error))?;
    let defaults = parse_defaults(&defaults_text);

    let readme = std::fs::read_to_string(&paths.readme).unwrap_or_default();
    let readme_keys = parse_readme_keys(&readme);

    let mut report = Report {
        stats: Stats {
            templates: files.len(),
            theme_keys: sep.len(),
            read_keys: 0,
            defaults: defaults.len(),
            readme_keys: readme_keys.len(),
        },
        findings: Vec::new(),
    };

    // 收集模板读取。
    let mut reads: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    let mut dynamic: Vec<(String, usize)> = Vec::new();
    for unit in &units {
        for (file, line, key) in extract_reads(unit) {
            reads.entry(key).or_default().push((file, line));
        }
        // `{{<sep.setting key="math" … />}}` 也是一次**读取**：组件内部按 key 取
        // `config.extra.sep[key]`。不把它算进来，math/lightbox/copy_code/breadcrumbs
        // 就会被 E02 误判成死键（第一版实现就是这么误报的）。
        if unit.kind == UnitKind::Component
            && let Some(key) = setting_key_of(unit)
        {
            reads
                .entry(key)
                .or_default()
                .push((unit.file.clone(), unit.line));
        }
        if is_dynamic_access(&unit.body) && !DYNAMIC_ALLOW.contains(&unit.file.as_str()) {
            dynamic.push((unit.file.clone(), unit.line));
        }
    }
    report.stats.read_keys = reads.len();

    let theme_keys: BTreeSet<String> = sep.keys().cloned().collect();

    // ── E01 读了但没声明 ───────────────────────────────────────────────────────
    for (key, sites) in &reads {
        if theme_keys.contains(key) || READ_ALLOW.contains(&key.as_str()) {
            continue;
        }
        let where_ = sites
            .iter()
            .take(3)
            .map(|(file, line)| format!("{file}:{line}"))
            .collect::<Vec<_>>()
            .join(", ");
        report.findings.push(
            Finding::error(
                format!("theme-contract/E01:{key}"),
                format!("E01 模板读取了 theme.toml [extra.sep] 未声明的键 {key}（{where_}）"),
            )
            .with_hint(
                "在 theme.toml 的 [extra.sep] 与 sep-defaults.html 同时补上，或改掉模板里的键名",
            ),
        );
    }

    // ── E02 声明了但没人读 ─────────────────────────────────────────────────────
    for key in &theme_keys {
        if reads.contains_key(key) {
            continue;
        }
        report.findings.push(
            Finding::error(
                format!("theme-contract/E02:{key}"),
                format!("E02 theme.toml 声明了 {key}，但没有任何模板读取（死键）"),
            )
            .with_hint("要么在模板里消费它，要么从 theme.toml 删掉"),
        );
    }

    // ── E03 默认值字面量不一致 ─────────────────────────────────────────────────
    for (key, default) in &defaults {
        let Some(value) = sep.get(key) else {
            continue; // E04 负责键集差异
        };
        let expected = Literal::from_toml(value);
        if expected != *default {
            report.findings.push(Finding::error(
                format!("theme-contract/E03:{key}"),
                format!(
                    "E03 {key} 的默认值不一致：theme.toml 是 {expected}（{}），sep-defaults.html 是 {default}（{}）",
                    expected.type_name(),
                    default.type_name()
                ),
            ));
        }
    }

    // ── E04 键集必须相等 ───────────────────────────────────────────────────────
    let default_keys: BTreeSet<String> = defaults.keys().cloned().collect();
    for key in &default_keys {
        if theme_keys.contains(key) || DEFAULTS_KEY_ALLOW.contains(&key.as_str()) {
            continue;
        }
        report.findings.push(Finding::error(
            format!("theme-contract/E04-defaults-only:{key}"),
            format!("E04 sep-defaults.html 有 {key}，theme.toml [extra.sep] 没有"),
        ));
    }
    for key in &theme_keys {
        if default_keys.contains(key) || DEFAULTS_KEY_ALLOW.contains(&key.as_str()) {
            continue;
        }
        report.findings.push(Finding::error(
            format!("theme-contract/E04-theme-only:{key}"),
            format!("E04 theme.toml [extra.sep] 有 {key}，sep-defaults.html 没有"),
        ));
    }

    // ── E05 sep.setting 的 fallback ───────────────────────────────────────────
    for unit in &units {
        if unit.kind != UnitKind::Component {
            continue;
        }
        for problem in check_setting_fallback(unit) {
            report.findings.push(problem);
        }
    }

    // ── E06 schema 白名单 ─────────────────────────────────────────────────────
    for key in &theme_keys {
        if !SCHEMA_KEYS.contains(&key.as_str()) {
            report.findings.push(
                Finding::error(
                    format!("theme-contract/E06:{key}"),
                    format!("E06 theme.toml [extra.sep] 出现 schema 白名单外的键 {key}（拼错？）"),
                )
                .with_hint("对照 ARCH §6.2 的字段表；新增键必须同时进 SCHEMA_KEYS"),
            );
        }
    }

    // ── E07 README 配置表 ────────────────────────────────────────────────────
    for key in &readme_keys {
        if theme_keys.contains(key) || README_ALLOW.contains(&key.as_str()) {
            continue;
        }
        report.findings.push(Finding::error(
            format!("theme-contract/E07-readme-only:{key}"),
            format!("E07 README 配置表列了 {key}，但 theme.toml [extra.sep] 没有"),
        ));
    }
    for key in &theme_keys {
        if readme_keys.contains(key) {
            continue;
        }
        report.findings.push(Finding::error(
            format!("theme-contract/E07-theme-only:{key}"),
            format!("E07 theme.toml [extra.sep] 有 {key}，README 配置表没有"),
        ));
    }

    // ── E08 动态键 ───────────────────────────────────────────────────────────
    for (file, line) in dynamic {
        report.findings.push(
            Finding::error(
                format!("theme-contract/E08:{file}:{line}"),
                format!("E08 {file}:{line} 使用了动态键访问（sep_cfg[…]），无法静态校验"),
            )
            .with_hint("改成字面键名，或在 theme_contract 里登记该处"),
        );
    }

    // ── E09 README 配置表的默认值列 ──────────────────────────────────────────
    for (key, expected) in &parse_readme_defaults(&readme) {
        if README_ALLOW.contains(&key.as_str()) || DEFAULTS_KEY_ALLOW.contains(&key.as_str()) {
            continue;
        }
        let Some(value) = sep.get(key) else {
            continue;
        };
        let actual = Literal::from_toml(value);
        if actual != *expected {
            report.findings.push(Finding::error(
                format!("theme-contract/E09:{key}"),
                format!(
                    "E09 README 默认值列与 theme.toml 不一致：README 是 {expected}，theme.toml 是 {actual}"
                ),
            ));
        }
    }

    // ── E10/E11 演示 zola.toml 的 [extra.sep] 键集 ─────────────────────────────
    let zola_path = paths
        .theme
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("zola.toml");
    if zola_path.is_file() {
        let zola_text =
            std::fs::read_to_string(&zola_path).map_err(|error| Error::io(&zola_path, error))?;
        let zola: toml::Value =
            toml::from_str(&zola_text).map_err(|error| Error::parse(zola_path.display(), error))?;
        let demo_sep = zola
            .get("extra")
            .and_then(|extra| extra.get("sep"))
            .and_then(toml::Value::as_table);
        if let Some(demo_sep) = demo_sep {
            let demo_keys: BTreeSet<String> = demo_sep.keys().cloned().collect();
            for key in &demo_keys {
                if !SCHEMA_KEYS.contains(&key.as_str()) {
                    report.findings.push(Finding::error(
                        format!("theme-contract/E10:{key}"),
                        format!(
                            "E10 演示 zola.toml [extra.sep] 出现 schema 白名单外的键 {key}（死键）"
                        ),
                    ));
                }
            }
            for key in &theme_keys {
                if matches!(
                    key.as_str(),
                    "i18n" | "i18n_defaults" | "preset_i18n_defaults"
                ) {
                    continue;
                }
                if !demo_keys.contains(key) {
                    report.findings.push(Finding::error(
                        format!("theme-contract/E11:{key}"),
                        format!("E11 演示 zola.toml [extra.sep] 未列出选项 {key}（README 承诺演示站列全）"),
                    ));
                }
            }
            let preset_dicts = sep
                .get("preset_i18n_defaults")
                .and_then(toml::Value::as_table);
            check_option_values(demo_sep, "zola.toml", preset_dicts, &mut report);
        }
    }

    // ── E12–E15 theme.toml 的安全相关选项值 ────────────────────────────────
    let root = paths.theme.parent().unwrap_or_else(|| Path::new("."));
    let preset_dicts = sep
        .get("preset_i18n_defaults")
        .and_then(toml::Value::as_table);
    check_option_values(&sep, "theme.toml", preset_dicts, &mut report);

    // ── E16 扩展契约段（block／component 清单） ─────────────────────────────
    let doc_path = root.join(EXT_CONTRACT_DOC);
    if doc_path.is_file() {
        let doc =
            std::fs::read_to_string(&doc_path).map_err(|error| Error::io(&doc_path, error))?;
        let expected =
            render_extension_contract(&collect_blocks(&units), &collect_components(&units));
        match extension_contract_section(&doc) {
            None => report.findings.push(Finding::error(
                "theme-contract/E16:missing".to_string(),
                format!(
                    "E16 {EXT_CONTRACT_DOC} 缺少扩展契约标记（{EXT_CONTRACT_START} … {EXT_CONTRACT_END}）"
                ),
            )),
            Some(section) if normalize_section(section) != normalize_section(&expected) => {
                report.findings.push(
                    Finding::error(
                        "theme-contract/E16:drift".to_string(),
                        format!("E16 {EXT_CONTRACT_DOC} 的扩展契约段与模板不一致（block／component 清单已漂移）"),
                    )
                    .with_hint("重新生成：sepctl theme-contract --update-extension-contract"),
                );
            }
            Some(_) => {}
        }
    }

    // ── E17 开关体积表（specs/086 T-28） ───────────────────────────────────
    // 表里的数字来自模板的真实结构与 static/ 的真实体积；手改文档必然漂移，
    // 且漂移后没有任何页面会坏，所以必须由门禁守住。
    if doc_path.is_file() {
        let doc =
            std::fs::read_to_string(&doc_path).map_err(|error| Error::io(&doc_path, error))?;
        let measured = crate::weights::measure(root)?;
        let expected = crate::weights::render_table(&measured);
        match crate::weights::weights_section(&doc) {
            None => report.findings.push(Finding::error(
                "theme-contract/E17:missing".to_string(),
                format!(
                    "E17 {EXT_CONTRACT_DOC} 缺少开关体积表标记（{} … {}）",
                    crate::weights::WEIGHTS_START,
                    crate::weights::WEIGHTS_END
                ),
            )),
            Some(section) if normalize_section(section) != normalize_section(&expected) => {
                report.findings.push(
                    Finding::error(
                        "theme-contract/E17:drift".to_string(),
                        format!(
                            "E17 {EXT_CONTRACT_DOC} 的开关体积表与当前模板／static 不一致（数字或文件清单已漂移）"
                        ),
                    )
                    .with_hint("重新生成：sepctl weights --update-docs"),
                );
            }
            Some(_) => {}
        }
    }

    // ── E18 `@/` 字面量（specs/086 T-34） ─────────────────────────────────
    // Zola 的 `@/` 是"站内页引用"：写死在模板里时，只要目标内容文件不存在，
    // 0.23.6 就**直接构建失败**（duckquill 就是这样挂在 `@/blog/_index.ar.md` 上的）。
    // 主题不该对宿主的 content/ 有硬编码依赖——那等于要求每个站点都长成演示站。
    // 例外：`@/` 出现在**数据处理**里（`item.path | trim_start(pat="@/")`）是正常的，
    // 那是把构建器写入的引用串去掉前缀，不是引用本身，故只查 `get_url`/`get_hash` 的
    // `path=` 实参与 `[extra.*]` 的链接字面量之外的形式——这里只查前者（后者在数据里，
    // 由站点为自己的内容负责）。
    for (label, body) in &raw_templates {
        if let Some((line, raw)) = at_literal_path(body) {
            report.findings.push(
                Finding::error(
                    format!("theme-contract/E18:{label}:{line}"),
                    format!(
                        "E18 {label}:{line} 把 `{raw}` 当 get_url／get_hash 的路径：`@/` 是站内页引用，目标文件缺失时 0.23.6 会直接构建失败；模板不该硬编码宿主站点的内容路径"
                    ),
                )
                .at_path(label)
                .at_line(u32::try_from(line).unwrap_or(u32::MAX))
                .with_hint("改用 get_url(path=…) 指向 static/ 资源，或由站点在覆盖模板里写 `@/`"),
            );
        }
    }

    Ok(report)
}

/// 模板单元里是否出现 `get_url(path="@/…")`／`get_hash(path="@/…")`。
///
/// 只认这一种形状（含单双引号）：`path=item.path` 这类动态实参无法静态判定，
/// 而 `trim_start(pat="@/")` 这种**数据处理**里的 `@/` 也不是引用，都不在此列。
fn at_literal_path(body: &str) -> Option<(usize, String)> {
    let captures = at_path_re()?.captures(body)?;
    let whole = captures.get(0)?;
    let raw = captures.get(1).or_else(|| captures.get(2))?;
    let line = body[..whole.start()].lines().count().max(1);
    Some((line, raw.as_str().to_string()))
}

fn at_path_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?:get_url|get_hash)\s*\(\s*path\s*=\s*(?:'|")(@/[^'"]*)(?:'|")"#).ok()
    })
    .as_ref()
}

/// 段内容比较前的归一：去掉首尾空行与行尾空白（生成器与手改的换行差异不算漂移）。
fn normalize_section(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// 用当前模板重写 `docs/reference.md` 的扩展契约段（`--update-extension-contract`）。
///
/// 只替换两个标记之间的内容，标记外一字不动；缺任一标记即报错（不整段生成），
/// 避免在没有锚点的文档里"顺手"插入一大段生成内容。
///
/// # Errors
///
/// 文档或模板读取失败、缺少扩展契约标记或写回失败时返回错误。
pub fn update_extension_contract(root: &Path, templates_dir: &Path) -> Result<String, Error> {
    let doc_path = root.join(EXT_CONTRACT_DOC);
    let doc = std::fs::read_to_string(&doc_path).map_err(|error| Error::io(&doc_path, error))?;
    if extension_contract_section(&doc).is_none() {
        return Err(Error::Other(format!(
            "{EXT_CONTRACT_DOC} 缺少扩展契约标记（{EXT_CONTRACT_START} … {EXT_CONTRACT_END}）"
        )));
    }
    let mut units: Vec<Unit> = Vec::new();
    for entry in WalkDir::new(templates_dir).sort_by_file_name() {
        let entry = entry.map_err(|error| Error::Other(format!("遍历 templates 失败：{error}")))?;
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "html" || extension == "xml")
        {
            let label = relative_posix(templates_dir, entry.path());
            let body = std::fs::read_to_string(entry.path())
                .map_err(|error| Error::io(entry.path(), error))?;
            units.extend(scan_template(&label, &body));
        }
    }
    let rendered = render_extension_contract(&collect_blocks(&units), &collect_components(&units));
    let start = doc
        .find(EXT_CONTRACT_START)
        .and_then(|offset| offset.checked_add(EXT_CONTRACT_START.len()))
        .ok_or_else(|| {
            Error::Other(format!(
                "{EXT_CONTRACT_DOC} 缺少扩展契约开始标记（{EXT_CONTRACT_START}）"
            ))
        })?;
    let rest = &doc[start..];
    let end = rest.find(EXT_CONTRACT_END).ok_or_else(|| {
        Error::Other(format!(
            "{EXT_CONTRACT_DOC} 缺少扩展契约结束标记（{EXT_CONTRACT_END}）"
        ))
    })?;
    let replacement = format!("\n{rendered}\n");
    let updated = format!("{}{}{}", &doc[..start], replacement, &rest[end..]);
    std::fs::write(&doc_path, updated).map_err(|error| Error::io(&doc_path, error))?;
    Ok(format!("已更新 {EXT_CONTRACT_DOC} 的扩展契约段"))
}

// ── 结构扫描 ─────────────────────────────────────────────────────────────────────

/// 把模板拆成语句单元与组件调用单元。
///
/// 丢弃：`{# … #}` 注释（本仓大量注释里有 `sep_cfg.xxx` 的例子，是最容易被忽略的误报源）
/// 与 `{{ … }}` 输出表达式（`{{ sep_cfg.x }}` 是"直接输出"，不算"读取配置"）。
#[must_use]
pub fn scan_template(file: &str, text: &str) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut index = 0usize;
    let mut line = 1usize;
    while index < text.len() {
        let rest = &text[index..];
        if rest.starts_with("{#") {
            index = advance(text, index, "#}", &mut line);
            continue;
        }
        if rest.starts_with("{{<") {
            let start_line = line;
            let end = advance(text, index, ">}}", &mut line);
            units.push(Unit {
                file: file.to_string(),
                line: start_line,
                kind: UnitKind::Component,
                body: text[index..end].to_string(),
            });
            index = end;
            continue;
        }
        if rest.starts_with("{{") {
            index = advance(text, index, "}}", &mut line);
            continue;
        }
        if rest.starts_with("{%") {
            let start_line = line;
            let end = advance(text, index, "%}", &mut line);
            units.push(Unit {
                file: file.to_string(),
                line: start_line,
                kind: UnitKind::Block,
                body: text[index..end].to_string(),
            });
            index = end;
            continue;
        }
        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            if ch == '\n' {
                line = line.saturating_add(1);
            }
            index = index.saturating_add(ch.len_utf8());
        }
    }
    units
}

/// 从 `from` 起找到 `needle`，返回其后的索引，并推进行号。
fn advance(text: &str, from: usize, needle: &str, line: &mut usize) -> usize {
    let rest = &text[from..];
    if let Some(offset) = rest.find(needle) {
        let end = from.saturating_add(offset).saturating_add(needle.len());
        *line = (*line).saturating_add(text[from..end].matches('\n').count());
        end
    } else {
        // 未闭合：吃到文末。
        *line = (*line).saturating_add(rest.matches('\n').count());
        text.len()
    }
}

/// 把字符串字面量的内容替换成等长空格（保留索引与长度）。
#[must_use]
pub fn blank_strings(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut quote: Option<char> = None;
    for ch in body.chars() {
        match quote {
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    out.push(ch);
                } else {
                    out.push(ch);
                }
            }
            Some(active) => {
                if ch == active {
                    quote = None;
                    out.push(ch);
                } else {
                    out.push(' ');
                }
            }
        }
    }
    out
}

/// 从一个语句单元里抽出所有 `sep_cfg.<key>` / `config.extra.sep.<key>` 读取。
#[must_use]
pub fn extract_reads(unit: &Unit) -> Vec<(String, usize, String)> {
    let blanked = blank_strings(&unit.body);
    let mut out = Vec::new();
    let Some(pattern) = read_re() else {
        return out;
    };
    for captures in pattern.captures_iter(&blanked) {
        if let Some(key) = captures.get(1) {
            out.push((unit.file.clone(), unit.line, key.as_str().to_string()));
        }
    }
    out
}

/// 是否出现动态键访问。
#[must_use]
pub fn is_dynamic_access(body: &str) -> bool {
    let blanked = blank_strings(body);
    dynamic_re().is_some_and(|pattern| pattern.is_match(&blanked))
}

/// 从一个 `sep.setting` 组件调用里取 `key="…"`。
#[must_use]
pub fn setting_key_of(unit: &Unit) -> Option<String> {
    if !unit.body.contains("sep.setting") {
        return None;
    }
    setting_key_re()?
        .captures(&unit.body)
        .and_then(|captures| captures.get(1))
        .map(|matched| matched.as_str().to_string())
}

/// `sep.setting` 的 fallback 检查。
fn check_setting_fallback(unit: &Unit) -> Vec<Finding> {
    let mut findings = Vec::new();
    let Some(key) = setting_key_of(unit) else {
        return findings;
    };
    let Some(fallback_caps) = fallback_re().and_then(|pattern| pattern.captures(&unit.body)) else {
        findings.push(Finding::error(
            format!("theme-contract/E05-missing:{}:{}", unit.file, unit.line),
            format!(
                "E05 {}:{} sep.setting(key=\"{key}\") 没有 fallback；默认值必须来自 sep-defaults.html",
                unit.file, unit.line
            ),
        ));
        return findings;
    };
    let quoted = fallback_caps.get(1).map(|matched| matched.as_str());
    let braced = fallback_caps.get(2).map(|matched| matched.as_str());
    let bare = fallback_caps.get(3).map(|matched| matched.as_str());

    if let Some(literal) = quoted {
        findings.push(Finding::error(
            format!("theme-contract/E05-literal:{}:{}", unit.file, unit.line),
            format!(
                "E05 {}:{} sep.setting(key=\"{key}\") 的 fallback 写死成 \"{literal}\"；必须引用 sep-defaults.html 的单点",
                unit.file, unit.line
            ),
        ));
        return findings;
    }
    let name = braced.or(bare).unwrap_or_default();
    let expected = format!("{key}_default");
    if name != expected {
        findings.push(Finding::error(
            format!("theme-contract/E05-mismatch:{}:{}", unit.file, unit.line),
            format!(
                "E05 {}:{} sep.setting(key=\"{key}\") 的 fallback 引用了 {name}，应为 {expected}",
                unit.file, unit.line
            ),
        ));
    }
    findings
}

/// 解析 `sep-defaults.html` 的 `key → 字面量` 映射。
///
/// 该文件形态是固定的（组件 + `{%- if/elif key == "x" -%}<字面量>`），
/// 所以按行解析即可；格式一旦被改坏，`__UNKNOWN_KEY__` 哨兵与 E04 会一起报警。
#[must_use]
pub fn parse_defaults(text: &str) -> BTreeMap<String, Literal> {
    let mut map = BTreeMap::new();
    let Some(pattern) = defaults_branch_re() else {
        return map;
    };
    for line in text.lines() {
        let Some(captures) = pattern.captures(line) else {
            continue;
        };
        let key = captures
            .get(1)
            .map_or_default(|matched| matched.as_str().to_string());
        let body = captures.get(2).map_or("", |matched| matched.as_str());
        if key.is_empty() {
            continue;
        }
        map.insert(key, Literal::from_text(body));
    }
    map
}

/// 解析 README 配置表的默认值列（形如 `| [extra.sep].key | 类型 | 默认 | 说明 |`）。
///
/// 只读取能确定为标量的格子（布尔、整数、带引号字符串）；数组、表、`—` 与
/// 别名行一律跳过（它们在主题侧是数组/表或 1.x 别名，不是可比较字面量）。
#[must_use]
pub fn parse_readme_defaults(text: &str) -> BTreeMap<String, Literal> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("| `[extra.sep].") {
            continue;
        }
        let fields: Vec<&str> = trimmed.split('|').collect();
        if fields.len() < 4 {
            continue;
        }
        let Some(key_cell) = fields.get(1) else {
            continue;
        };
        let key_cell = key_cell.trim().trim_matches('`').trim();
        let Some(rest) = key_cell.strip_prefix("[extra.sep].") else {
            continue;
        };
        let key = rest.split('.').next().unwrap_or_default();
        if key.is_empty() || key == "i18n" {
            continue;
        }
        let Some(default_cell) = fields.get(3) else {
            continue;
        };
        let default = default_cell.trim().trim_matches('`').trim();
        if default.is_empty() || default == "—" {
            continue;
        }
        let literal = if default == "true" {
            Literal::Bool(true)
        } else if default == "false" {
            Literal::Bool(false)
        } else if default.starts_with('"') && default.ends_with('"') && default.len() >= 2 {
            Literal::Str(
                default
                    .strip_prefix('"')
                    .and_then(|inner| inner.strip_suffix('"'))
                    .unwrap_or_default()
                    .to_string(),
            )
        } else if let Ok(number) = default.parse::<i64>() {
            Literal::Int(number)
        } else {
            continue;
        };
        map.insert(key.to_string(), literal);
    }
    map
}

/// 解析 README 配置表的键（形如 `| [extra.sep].key | ...`）。
///
/// `[extra.sep].i18n.<lang>` 归一成 `i18n`：那是同一张表，README 用它说明"按语言写"。
#[must_use]
pub fn parse_readme_keys(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let Some(pattern) = readme_row_re() else {
        return keys;
    };
    for line in text.lines() {
        let Some(captures) = pattern.captures(line) else {
            continue;
        };
        let raw = captures.get(1).map_or("", |matched| matched.as_str());
        let key = raw.split('.').next().unwrap_or_default().to_string();
        if !key.is_empty() {
            keys.insert(key);
        }
    }
    keys
}

fn read_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:sep_cfg|config\.extra\.sep)\.([a-z][a-z0-9_]*)").ok())
        .as_ref()
}

fn dynamic_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:sep_cfg|config\.extra\.sep)\s*\[").ok())
        .as_ref()
}

fn setting_key_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"sep\.setting[^>]*?key\s*=\s*"([a-z0-9_]+)""#).ok())
        .as_ref()
}

fn fallback_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"fallback\s*=\s*(?:"([^"]*)"|\{\s*([A-Za-z_][A-Za-z0-9_]*)\s*\}|([A-Za-z_][A-Za-z0-9_]*))"#)
            .ok()
    })
    .as_ref()
}

fn defaults_branch_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"^\s*\{%-?\s*(?:if|elif)\s+key\s*==\s*"([a-z][a-z0-9_]*)"\s*-?%\}(.*)$"#).ok()
    })
    .as_ref()
}

fn readme_row_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\|\s*`\[extra\.sep\]\.([A-Za-z0-9_.<>]+)`").ok())
        .as_ref()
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
    fn extension_contract_lists_blocks_and_components() {
        let text = "{% block content %}{% endblock content %}\n{% block head_extra %}{% endblock head_extra %}\n{% component sep.setting(key: string, fallback: string) %}{% endcomponent %}\n{{<sep.setting key=\"math\" fallback=\"false\" />}}\n{% component badge(text: string) %}{% endcomponent %}\n";
        let units = scan_template("t.html", text);
        let blocks = collect_blocks(&units);
        assert!(blocks.contains_key("content"), "{blocks:?}");
        assert!(blocks.contains_key("head_extra"), "{blocks:?}");
        let components = collect_components(&units);
        assert!(components.contains_key("sep.setting"), "{components:?}");
        assert!(components.contains_key("badge"), "{components:?}");
        // 调用点 `{{<sep.setting …/>}}` 不是定义，不能把组件算成"在别的文件定义"。
        assert_eq!(components["sep.setting"], vec!["t.html".to_string()]);
        let rendered = render_extension_contract(&blocks, &components);
        assert!(
            rendered.contains("{% raw %}"),
            "生成段落必须包 raw：{rendered}"
        );
        assert!(rendered.contains("| `content` | `t.html` |"), "{rendered}");
        assert!(rendered.contains("| `badge` | `t.html` |"), "{rendered}");
    }

    #[test]
    fn extension_contract_section_is_detected_and_normalized() {
        let doc = format!("前言\n{EXT_CONTRACT_START}\n| a | b |\n{EXT_CONTRACT_END}\n后记");
        let section = extension_contract_section(&doc).expect("应命中标记");
        assert_eq!(normalize_section(section), "| a | b |");
        assert!(extension_contract_section("没有标记").is_none());
    }

    #[test]
    fn scanner_drops_comments_and_outputs_keeps_blocks() {
        let text = "{# sep_cfg.commented #}\n{{ sep_cfg.output }}\n{% set x = sep_cfg.block %}\n{{<sep.setting key=\"math\" fallback={math_default} />}}\n";
        let units = scan_template("t.html", text);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].kind, UnitKind::Block);
        assert_eq!(units[0].line, 3);
        assert_eq!(units[1].kind, UnitKind::Component);
        assert_eq!(units[1].line, 4);
    }

    #[test]
    fn scanner_keeps_original_line_numbers_across_multiline_comments() {
        let text = "{#\n  多行\n  注释 sep_cfg.nope\n#}\n{% set x = sep_cfg.real %}";
        let units = scan_template("t.html", text);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].line, 5);
        assert_eq!(
            extract_reads(&units[0])
                .into_iter()
                .map(|(_, _, key)| key)
                .collect::<Vec<_>>(),
            vec!["real"]
        );
    }

    #[test]
    fn string_literals_do_not_count_as_reads() {
        let text = "{% include \"sep_cfg.inside_string\" %}";
        let units = scan_template("t.html", text);
        assert_eq!(extract_reads(&units[0]).len(), 0);
    }

    #[test]
    fn reads_include_the_config_extra_form() {
        let text = "{% set i = config.extra.sep.integrity | default(value=true) %}";
        let units = scan_template("t.html", text);
        assert_eq!(
            extract_reads(&units[0])
                .into_iter()
                .map(|(_, _, key)| key)
                .collect::<Vec<_>>(),
            vec!["integrity"]
        );
    }

    #[test]
    fn dynamic_access_is_detected() {
        let text = "{% set v = sep_cfg[mode] %}";
        let units = scan_template("t.html", text);
        assert!(is_dynamic_access(&units[0].body));
        assert!(!is_dynamic_access("{% set v = sep_cfg.math %}"));
    }

    #[test]
    fn at_literal_path_detects_get_url_and_ignores_trim_start() {
        // 真引用：`@/` 当 get_url 的路径（目标缺失时 0.23.6 直接构建失败）。
        let hit = at_literal_path(r#"{{ get_url(path="@/blog/_index.md") }}"#);
        assert_eq!(hit, Some((1, "@/blog/_index.md".to_string())));
        // 数据处理里的 `@/` 不是引用（本仓 sidebar-data.html 就有 4 处这种写法）。
        assert!(at_literal_path(r#"{{ item.path | trim_start(pat="@/") }}"#).is_none());
        // 动态实参无法静态判定，不报。
        assert!(at_literal_path("{{ get_url(path=item.path) }}").is_none());
    }

    #[test]
    fn defaults_parser_reads_key_and_literal() {
        let text = "{%- if key == \"preset\" -%}\n{%- elif key == \"math\" -%}false\n{%- elif key == \"nav_mode\" -%}auto\n{%- elif key == \"outline\" -%}[2, 3]\n";
        let map = parse_defaults(text);
        assert_eq!(map["preset"], Literal::Str(String::new()));
        assert_eq!(map["math"], Literal::Bool(false));
        assert_eq!(map["nav_mode"], Literal::Str("auto".to_string()));
        assert_eq!(map["outline"], Literal::Str("[2, 3]".to_string()));
    }

    #[test]
    fn readme_defaults_parse_only_scalars() {
        let text = "\
| `[extra.sep].math` | 布尔 | `false` | x |
| `[extra.sep].nav_mode` | 字符串 | `\"auto\"` | x |
| `[extra.sep].outline` | 数组 | `[2, 3]` | x |
| `[extra.sep].i18n.<lang>` | 表 | — | x |
";
        let map = parse_readme_defaults(text);
        assert_eq!(map["math"], Literal::Bool(false));
        assert_eq!(map["nav_mode"], Literal::Str("auto".to_string()));
        assert!(!map.contains_key("outline"));
        assert!(!map.contains_key("i18n"));
    }

    #[test]
    fn readme_rows_are_normalised() {
        let text = "\
| `[extra.sep].sidebar` | 布尔 | `true` | x |
| `[extra.sep].i18n.<lang>` | 表 | — | x |
| `brand` | 本地化表 | — | 不是 [extra.sep] 的行 |
";
        let keys = parse_readme_keys(text);
        assert_eq!(
            keys.into_iter().collect::<Vec<_>>(),
            vec!["i18n".to_string(), "sidebar".to_string()]
        );
    }

    /// 3.0：移除的旧别名 `outline_level` 不得再出现在 schema 或 README 豁免里。
    #[test]
    fn removed_outline_level_is_not_accepted() {
        assert!(!SCHEMA_KEYS.contains(&"outline_level"));
        assert!(!READ_ALLOW.contains(&"outline_level"));
        assert!(!DEFAULTS_KEY_ALLOW.contains(&"outline_level"));
        assert!(!README_ALLOW.contains(&"outline_level"));
    }

    /// 取第一个组件单元。
    ///
    /// 不能直接用 `units[0]`：`{%- set m %}{{<…/>}}{% endset -%}` 会被拆成
    /// Block（`{%- set m %}`）与 Component（`{{<…/>}}`）两个单元，[0] 是前者。
    fn first_component(units: &[Unit]) -> &Unit {
        units
            .iter()
            .find(|unit| unit.kind == UnitKind::Component)
            .expect("测试用例里必须有组件调用单元")
    }

    #[test]
    fn setting_fallback_rules() {
        let good = scan_template(
            "b.html",
            "{%- set m %}{{<sep.setting key=\"math\" fallback={math_default} page={p} section={s} />}}{% endset -%}",
        );
        assert!(check_setting_fallback(first_component(&good)).is_empty());

        let literal = scan_template(
            "b.html",
            "{%- set m %}{{<sep.setting key=\"math\" fallback=\"true\" page={p} />}}{% endset -%}",
        );
        let findings = check_setting_fallback(first_component(&literal));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("写死"));

        let mismatched = scan_template(
            "b.html",
            "{%- set m %}{{<sep.setting key=\"math\" fallback={lightbox_default} />}}{% endset -%}",
        );
        let findings = check_setting_fallback(first_component(&mismatched));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("应为 math_default"));
    }

    #[test]
    fn literal_comparison_is_type_strict() {
        assert_eq!(Literal::from_text("true"), Literal::Bool(true));
        assert_eq!(Literal::from_text("false"), Literal::Bool(false));
        assert_eq!(Literal::from_text("auto"), Literal::Str("auto".to_string()));
        assert_eq!(Literal::from_text("2"), Literal::Int(2));
        assert_ne!(Literal::from_text("2"), Literal::Str("2".to_string()));
        assert_eq!(
            Literal::from_toml(&toml::Value::Boolean(false)),
            Literal::Bool(false)
        );
    }

    #[test]
    fn option_value_validators() {
        assert_eq!(bad_scheme_tokens("https?,mailto,tel"), Vec::<String>::new());
        assert_eq!(
            bad_scheme_tokens("http, https , mailto"),
            Vec::<String>::new()
        );
        assert_eq!(
            bad_scheme_tokens("https?,javascript"),
            vec!["javascript".to_string()]
        );
        assert_eq!(bad_scheme_tokens("").len(), 1);
        assert!(csp_extra_is_safe(""));
        assert!(csp_extra_is_safe("img-src 'self'"));
        assert!(!csp_extra_is_safe("a\"b"));
        assert!(!csp_extra_is_safe("a\\b"));
        assert!(!csp_extra_is_safe("a\nb"));
        assert!(sidebar_source_is_safe("nav"));
        assert!(sidebar_source_is_safe("sidebar/v2"));
        assert!(!sidebar_source_is_safe("../etc"));
        assert!(!sidebar_source_is_safe("a\\b"));
        assert!(!sidebar_source_is_safe("a b"));
        assert!(preset_name_is_safe("sep-cn"));
        assert!(!preset_name_is_safe("sep/cn"));
        assert!(!preset_name_is_safe("sep cn"));
    }
}
