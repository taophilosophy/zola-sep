//! 主题 i18n 契约校验（迁移自 `scripts/check-i18n.sh`，3.2 起词典改由 `theme.toml` 承载）。
//!
//! 词典来源：`theme.toml` 的 `[extra.sep.i18n_defaults.<lang>]`（核心）与
//! `[extra.sep.preset_i18n_defaults.<preset>.<lang>]`（预设）。3.2 之前它们是
//! `static/sep-i18n/**/*.toml`，会随主题 static 被无条件发布到下游站点根，故迁入主题配置。
//! 值里出现 `"` / `\` / 换行必须报错：`templates/partials/head.html` 会把这些文案注入
//! CSS 变量字符串，一个反斜杠就能把整份 CSS 打断。
//!
//! 未引用键的判定：原脚本把所有未被模板引用的键都当 `warn` 打出来（实测 8 条）。
//! 这里是**显式白名单**：白名单内的静默，白名单外的升为 `error`（漏登记的键必须能被发现）。

use crate::Error;
use crate::format::{Finding, Level};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 未被模板直接引用、但属正常（动态键或预留文案）的键。
///
/// 核心词典只剩 `extra_entries` 由 TOC 组件按分组 `key` 动态读取；
/// `lang_<code>` 已改由 site.toml 的 `language_labels` 提供，`nav_*` 由站点
/// site.toml 的 labels 提供，均不再进主题核心词典。
pub const UNREFERENCED_ALLOW: &[&str] = &["extra_entries"];

/// 模板引用正则：`i18n\.[A-Za-z_][A-Za-z0-9_]*`（对齐 `grep -oE`）。
fn ref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"i18n\.[A-Za-z_][A-Za-z0-9_]*").expect("引用正则必须可编译"))
}

/// `[extra.sep.i18n.<lang>]` 段头。
fn cfg_section_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\[extra\.sep\.i18n\.[^]]+\][ \t]*$").expect("段头正则必须可编译")
    })
}

/// 段内合法键行。
fn cfg_key_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9_]+[ \t]*=").expect("键行正则必须可编译"))
}

/// 一次校验的统计数字（用于末行汇总）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct I18nStats {
    /// 核心 `zh.toml` 的键数。
    pub zh_keys: usize,
    /// 全部预设词典（`presets/<name>/zh.toml`）的键数和。
    pub preset_keys: usize,
    /// 模板引用到的不同键数。
    pub used_keys: usize,
    /// warn 条数（白名单已经把"未引用"吸收掉，正常应为 0）。
    pub warns: usize,
}

/// 一次校验的结果。
#[derive(Debug, Clone)]
pub struct I18nReport {
    /// 统计数字。
    pub stats: I18nStats,
    /// 全部诊断。
    pub findings: Vec<Finding>,
}

impl I18nReport {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// error 条数。
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == Level::Error)
            .count()
    }
}

/// 校验仓库根 `root` 下的 i18n 契约。
///
/// 词典来源（3.2 起）：主题词典不再落 `static/sep-i18n/*.toml`（会被主题 static
/// 无条件发布到下游站点根 `/sep-i18n/*.toml`），改为 `theme.toml` 的
/// `[extra.sep.i18n_defaults.<lang>]` 与 `[extra.sep.preset_i18n_defaults.<preset>.<lang>]`
/// （模板侧由 `partials/i18n.html` 合并读取）。门禁因此直接解析 theme.toml 的两张表。
pub fn check(root: &Path) -> Result<I18nReport, Error> {
    let mut findings: Vec<Finding> = Vec::new();
    let sep = load_theme_sep(root, &mut findings);
    // theme.toml 缺失或解析失败时已经记过一条，不再叠报两份"缺词典"。
    let (zh_keys, en_keys) = if sep.is_some() {
        let core = sep
            .as_ref()
            .and_then(|sep| sep.get("i18n_defaults"))
            .and_then(toml::Value::as_table);
        (
            dict_keys(core, "zh", "extra.sep.i18n_defaults", &mut findings),
            dict_keys(core, "en", "extra.sep.i18n_defaults", &mut findings),
        )
    } else {
        (BTreeSet::new(), BTreeSet::new())
    };

    // 键集一致性：zh 有而 en 无，en 有而 zh 无（BTreeSet 迭代顺序 = LC_ALL=C sort）。
    for key in zh_keys.difference(&en_keys) {
        findings.push(Finding::error(
            format!("i18n/zh-only:{key}"),
            format!("i18n_defaults.zh 有键 {key}，i18n_defaults.en 缺失"),
        ));
    }
    for key in en_keys.difference(&zh_keys) {
        findings.push(Finding::error(
            format!("i18n/en-only:{key}"),
            format!("i18n_defaults.en 有键 {key}，i18n_defaults.zh 缺失"),
        ));
    }

    // 预设词典：theme.toml [extra.sep.preset_i18n_defaults.<preset>.<lang>]。
    let preset_table = sep
        .as_ref()
        .and_then(|sep| sep.get("preset_i18n_defaults"))
        .and_then(toml::Value::as_table);
    let mut presets: Vec<(String, BTreeSet<String>, BTreeSet<String>)> = Vec::new();
    if let Some(preset_table) = preset_table {
        for (preset, langs) in preset_table {
            let langs = langs.as_table();
            let section = format!("extra.sep.preset_i18n_defaults.{preset}");
            let pzh = dict_keys(langs, "zh", &section, &mut findings);
            let pen = dict_keys(langs, "en", &section, &mut findings);
            for key in pzh.difference(&pen) {
                findings.push(Finding::error(
                    format!("i18n/preset-zh-only:{preset}:{key}"),
                    format!("{section}.zh 有键 {key}，en 缺失"),
                ));
            }
            for key in pen.difference(&pzh) {
                findings.push(Finding::error(
                    format!("i18n/preset-en-only:{preset}:{key}"),
                    format!("{section}.en 有键 {key}，zh 缺失"),
                ));
            }
            presets.push((preset.clone(), pzh, pen));
        }
    }

    // 模板静态引用：按文件路径排序，文件内按键排序去重。
    // 预设模板（templates/presets/<preset>/...）可引用核心或该预设的键；
    // 核心模板只认核心词典。
    let used = collect_refs(root)?;
    for (file, key) in &used {
        let preset_for_file = file
            .strip_prefix("templates/presets/")
            .and_then(|rest| rest.split_once('/'))
            .map(|(preset, _)| preset.to_string());
        for (name, core) in [("zh", &zh_keys), ("en", &en_keys)] {
            let in_core = core.contains(key);
            let in_preset = if let Some(preset) = &preset_for_file {
                presets
                    .iter()
                    .find(|(p, _, _)| p == preset)
                    .is_some_and(|(_, pzh, pen)| {
                        if name == "zh" {
                            pzh.contains(key)
                        } else {
                            pen.contains(key)
                        }
                    })
            } else {
                false
            };
            if in_core || in_preset {
                continue;
            }
            if let Some(preset) = &preset_for_file {
                findings.push(Finding::error(
                    format!("i18n/missing-ref:{name}:{preset}:{key}"),
                    format!("{file}: 引用 i18n.{key}, 核心 {name} 与预设 {preset} 均缺失"),
                ));
            } else {
                findings.push(Finding::error(
                    format!("i18n/missing-ref:{name}:{key}"),
                    format!("{file}: 引用 i18n.{key}, {name} 词典缺失"),
                ));
            }
        }
    }

    let used_keys: BTreeSet<String> = used.iter().map(|(_, key)| key.clone()).collect();

    // 站点配置层交叉校验：`[extra.sep.i18n.<lang>]` 的键必须是主题词典已知键
    // （核心或任一预设）。
    let mut known_keys: BTreeSet<String> = zh_keys.clone();
    for (_, pzh, _) in &presets {
        for key in pzh {
            known_keys.insert(key.clone());
        }
    }
    let zola_toml = root.join("zola.toml");
    if zola_toml.is_file() {
        let text = std::fs::read(&zola_toml)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|error| Error::io(&zola_toml, error))?;
        for key in config_i18n_keys(&text) {
            if !known_keys.contains(&key) {
                findings.push(Finding::error(
                    format!("i18n/config-key:{key}"),
                    format!("zola.toml [extra.sep.i18n.*] 的键 {key} 不在主题词典中"),
                ));
            }
        }
    }

    // 未被引用的键：核心与各预设分别检查；核心白名单内静默，其余升为 error。
    let mut warns = 0usize;
    let mut preset_key_count = 0usize;
    for key in zh_keys.difference(&used_keys) {
        if UNREFERENCED_ALLOW.contains(&key.as_str()) {
            continue;
        }
        warns += 1;
        findings.push(Finding::error(
            format!("i18n/unreferenced:{key}"),
            format!(
                "键 {key} 未被模板直接引用（可能是动态键或预留文案）；确认后加入 UNREFERENCED_ALLOW"
            ),
        ));
    }
    for (preset, pzh, _) in &presets {
        preset_key_count += pzh.len();
        for key in pzh.difference(&used_keys) {
            warns += 1;
            findings.push(Finding::error(
                format!("i18n/unreferenced-preset:{preset}:{key}"),
                format!("预设 {preset} 的键 {key} 未被模板直接引用"),
            ));
        }
    }

    Ok(I18nReport {
        stats: I18nStats {
            zh_keys: zh_keys.len(),
            preset_keys: preset_key_count,
            used_keys: used_keys.len(),
            warns,
        },
        findings,
    })
}

/// 读 `theme.toml` 的 `[extra.sep]` 表；缺失或解析失败时记一条 error。
fn load_theme_sep(root: &Path, findings: &mut Vec<Finding>) -> Option<toml::Table> {
    let path = root.join("theme.toml");
    if !path.is_file() {
        findings.push(
            Finding::error(
                "i18n/missing-theme".to_string(),
                "缺少 theme.toml（主题词典已迁入 [extra.sep.i18n_defaults.<lang>]，预设词典在 [extra.sep.preset_i18n_defaults.<preset>.<lang>]）",
            )
            .at_path("theme.toml"),
        );
        return None;
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            findings.push(
                Finding::error(
                    "i18n/io-theme".to_string(),
                    format!("读取 theme.toml 失败：{error}"),
                )
                .at_path("theme.toml"),
            );
            return None;
        }
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match toml::from_str::<toml::Value>(&text) {
        Ok(value) => value
            .get("extra")
            .and_then(|extra| extra.get("sep"))
            .and_then(toml::Value::as_table)
            .cloned(),
        Err(error) => {
            findings.push(
                Finding::error(
                    "i18n/bad-theme".to_string(),
                    format!("theme.toml 解析失败：{error}"),
                )
                .at_path("theme.toml"),
            );
            None
        }
    }
}

/// 从一层词典表（`<lang> → 键 → 字符串`）抽出某语言的键集并校验值安全性。
///
/// 值里出现双引号、反斜杠或换行必须报错：`templates/partials/head.html` 会把这些
/// 文案注入 CSS 变量字符串，一个反斜杠就能把整份 CSS 打断（与迁入 theme.toml 前一致）。
fn dict_keys(
    table: Option<&toml::Table>,
    lang: &str,
    section: &str,
    findings: &mut Vec<Finding>,
) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let Some(lang_table) = table
        .and_then(|table| table.get(lang))
        .and_then(toml::Value::as_table)
    else {
        findings.push(
            Finding::error(
                format!("i18n/missing-dict:{section}.{lang}"),
                format!("缺少词典 theme.toml [{section}.{lang}]"),
            )
            .at_path("theme.toml"),
        );
        return keys;
    };
    for (key, value) in lang_table {
        keys.insert(key.clone());
        match value.as_str() {
            Some(text) => {
                if text.contains('"')
                    || text.contains('\\')
                    || text.contains('\r')
                    || text.contains('\n')
                {
                    findings.push(
                        Finding::error(
                            format!("i18n/bad-value:{section}.{lang}:{key}"),
                            format!(
                                "{section}.{lang} 的键 {key} 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入"
                            ),
                        )
                        .at_path("theme.toml"),
                    );
                }
            }
            None => findings.push(
                Finding::error(
                    format!("i18n/bad-value:{section}.{lang}:{key}"),
                    format!("{section}.{lang} 的键 {key} 必须是字符串"),
                )
                .at_path("theme.toml"),
            ),
        }
    }
    keys
}

/// 抽取 `templates/**/*.html` 里的 `i18n.<key>` 引用，返回（相对路径, 键）。
///
/// 顺序对齐旧脚本：文件按路径排序，文件内键按 `LC_ALL=C sort -u` 去重。
pub fn collect_refs(root: &Path) -> Result<Vec<(String, String)>, Error> {
    let templates = root.join("templates");
    let mut files: Vec<PathBuf> = Vec::new();
    if templates.is_dir() {
        for entry in walkdir::WalkDir::new(&templates).sort_by_file_name() {
            let entry =
                entry.map_err(|error| Error::Other(format!("遍历 templates 失败：{error}")))?;
            if !entry.file_type().is_file() {
                continue;
            }
            if entry.path().extension().is_none_or(|ext| ext != "html") {
                continue;
            }
            files.push(entry.into_path());
        }
    }
    files.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));

    let mut used: Vec<(String, String)> = Vec::new();
    for file in files {
        let bytes = std::fs::read(&file).map_err(|error| Error::io(&file, error))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for matched in ref_re().find_iter(&text) {
            // 排除文件名/路径里的 `i18n.html`（`{% include "partials/i18n.html" %}`、
            // 注释里的路径等）：前一字符是路径或标识符字符时不是词典键引用。
            let path_like = text[..matched.start()]
                .chars()
                .next_back()
                .is_some_and(|ch| {
                    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '/' | '.' | '-')
                });
            if path_like {
                continue;
            }
            keys.insert(matched.as_str()["i18n.".len()..].to_string());
        }
        if keys.is_empty() {
            continue;
        }
        let rel = relative_posix(root, &file);
        for key in keys {
            used.push((rel.clone(), key));
        }
    }
    Ok(used)
}

/// 抽取 `zola.toml` 里 `[extra.sep.i18n.<lang>]` 各段内的键。
#[must_use]
pub fn config_i18n_keys(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut in_section = false;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if cfg_section_re().is_match(line) {
            in_section = true;
            continue;
        }
        if line.starts_with('[') {
            in_section = false;
            continue;
        }
        if !in_section || !cfg_key_re().is_match(line) {
            continue;
        }
        if let Some(eq) = line.find('=') {
            let key: String = line[..eq]
                .chars()
                .filter(|ch| *ch != ' ' && *ch != '\t')
                .collect();
            keys.insert(key);
        }
    }
    keys
}

/// 相对 `root` 的 posix 路径（旧脚本 `rel="${rel//\\//}"`）。
#[must_use]
pub fn relative_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 按文件名分组的引用表（供报告使用，本轮不放 json）。
#[must_use]
pub fn group_refs(used: &[(String, String)]) -> BTreeMap<String, Vec<String>> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (file, key) in used {
        grouped.entry(file.clone()).or_default().push(key.clone());
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dict_keys_reads_table_and_skips_other_languages() {
        let text = r#"
[extra.sep.i18n_defaults.zh]
skip = "跳到正文"
empty = ""

[extra.sep.i18n_defaults.en]
skip = "Skip"
"#;
        let value: toml::Value = toml::from_str(text).expect("TOML 合法");
        let table = value["extra"]["sep"]["i18n_defaults"].as_table();
        let mut findings = Vec::new();
        let zh = dict_keys(table, "zh", "extra.sep.i18n_defaults", &mut findings);
        let en = dict_keys(table, "en", "extra.sep.i18n_defaults", &mut findings);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(zh.into_iter().collect::<Vec<_>>(), vec!["empty", "skip"]);
        assert_eq!(en.into_iter().collect::<Vec<_>>(), vec!["skip"]);
    }

    #[test]
    fn dict_keys_rejects_quotes_backslash_and_newline_in_value() {
        let text = "[zh]\na = \"x\\\"y\"\nb = \"x\\\\y\"\nc = \"x\\ny\"\nd = 1\n";
        let value: toml::Value = toml::from_str(text).expect("TOML 合法");
        let table = value.as_table();
        let mut findings = Vec::new();
        let keys = dict_keys(table, "zh", "extra.sep.i18n_defaults", &mut findings);
        assert_eq!(keys.len(), 4);
        let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(messages.len(), 4, "{messages:?}");
        assert!(
            messages[0].contains("extra.sep.i18n_defaults.zh 的键 a 的值含双引号、反斜杠或换行"),
            "{messages:?}"
        );
        assert!(
            messages[3].contains("extra.sep.i18n_defaults.zh 的键 d 必须是字符串"),
            "{messages:?}"
        );
    }

    #[test]
    fn dict_keys_reports_missing_language_table() {
        let value: toml::Value =
            toml::from_str("[extra.sep.i18n_defaults.zh]\nskip = \"x\"\n").expect("TOML 合法");
        let table = value["extra"]["sep"]["i18n_defaults"].as_table();
        let mut findings = Vec::new();
        let en = dict_keys(table, "en", "extra.sep.i18n_defaults", &mut findings);
        assert!(en.is_empty());
        assert_eq!(findings.len(), 1);
        assert!(
            findings[0]
                .message
                .contains("缺少词典 theme.toml [extra.sep.i18n_defaults.en]"),
            "{:?}",
            findings[0]
        );
    }

    #[test]
    fn config_keys_only_from_i18n_sections() {
        let text = "\
[extra.sep]
math = true

[extra.sep.i18n.zh]
skip = \"跳到主要内容\"
nav_extra = \"额外\"

[extra.sep.i18n.en]
skip = \"Skip to content\"

[extra]
other = 1
";
        let keys = config_i18n_keys(text);
        assert_eq!(
            keys.into_iter().collect::<Vec<_>>(),
            vec!["nav_extra", "skip"]
        );
    }

    #[test]
    fn reference_extraction_ignores_dynamic_keys() {
        let text = "{{ trans(key=\"i18n.skip\") }}{{ i18n.toc }}{{ i18n[\"lang_\" ~ code] }}";
        let keys: BTreeSet<&str> = ref_re().find_iter(text).map(|m| m.as_str()).collect();
        assert_eq!(
            keys.into_iter().collect::<Vec<_>>(),
            vec!["i18n.skip", "i18n.toc"]
        );
    }
}
