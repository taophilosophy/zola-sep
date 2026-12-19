//! 主题 i18n 契约校验（迁移自 `scripts/check-i18n.sh`）。
//!
//! 原脚本用 bash + awk + grep + comm + sort 拼出来，语义全在"按行正则"里。
//! 迁移时**逐条保留**这些语义而不用 TOML 解析器重写，理由：
//!   1. 词典文件不是合法 TOML 判定的对象——原脚本只认
//!      `^[A-Za-z0-9_]+[ \t]*=[ \t]*".*"[ \t]*$` 这一种行，其余行（注释、空行、
//!      多行字符串、转义）一律跳过。改成真解析会让"哪些行被算作键"发生变化。
//!   2. 值里出现 `"` / `\` / `\r` 必须报错：`templates/partials/head.html` 会把
//!      这些文案注入 CSS 变量字符串，一个反斜杠就能把整份 CSS 打断。
//!
//! 与旧脚本的三处差异，都是有意为之：
//!   a. **BOM**：旧脚本对首行带 BOM 的词典会静默丢掉第一个键（正则不匹配）。
//!      这里先剥 BOM 再按行处理。仓库现有词典无 BOM，所以等价性不受影响。
//!   b. **CRLF**：旧脚本 `sub(/\r$/,"")` 逐行剥尾 CR，这里做同样的事。
//!   c. **未引用键的判定**：旧脚本把所有未被模板引用的键都当 `warn` 打出来
//!      （本次实测 8 条）。新实现改成**显式白名单**：白名单内的静默，白名单外
//!      的升为 `error`（PRD P1-06 ③ 要求"白名单为空则 warn 不得不为 0"的反面：
//!      漏登记的键必须能被发现，而不是被一条没人读的 warn 淹掉）。

use crate::format::{Finding, Level};
use crate::Error;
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

/// 词典行正则：与 awk 的 `/^[A-Za-z0-9_]+[ \t]*=[ \t]*".*"[ \t]*$/` 等价。
fn dict_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"^[A-Za-z0-9_]+[ \t]*=[ \t]*".*"[ \t]*$"#).expect("词典行正则必须可编译")
    })
}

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
pub fn check(root: &Path) -> Result<I18nReport, Error> {
    let dict_dir = root.join("static").join("sep-i18n");
    let mut findings: Vec<Finding> = Vec::new();

    let (zh_keys, mut zh_findings) = parse_dict_file(&dict_dir.join("zh.toml"), "zh")?;
    findings.append(&mut zh_findings);
    let (en_keys, mut en_findings) = parse_dict_file(&dict_dir.join("en.toml"), "en")?;
    findings.append(&mut en_findings);

    // 键集一致性：zh 有而 en 无，en 有而 zh 无（BTreeSet 迭代顺序 = LC_ALL=C sort）。
    for key in zh_keys.difference(&en_keys) {
        findings.push(Finding::error(
            format!("i18n/zh-only:{key}"),
            format!("zh.toml 有键 {key}，en.toml 缺失"),
        ));
    }
    for key in en_keys.difference(&zh_keys) {
        findings.push(Finding::error(
            format!("i18n/en-only:{key}"),
            format!("en.toml 有键 {key}，zh.toml 缺失"),
        ));
    }

    // 预设词典：static/sep-i18n/presets/<preset>/{zh,en}.toml。
    let mut preset_names: BTreeSet<String> = BTreeSet::new();
    let presets_dir = dict_dir.join("presets");
    if presets_dir.is_dir() {
        for entry in walkdir::WalkDir::new(&presets_dir).sort_by_file_name() {
            let entry =
                entry.map_err(|error| Error::Other(format!("遍历 presets 失败：{error}")))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = relative_posix(&presets_dir, &entry.into_path());
            if let Some((name, _)) = rel.split_once('/') {
                preset_names.insert(name.to_string());
            }
        }
    }
    let mut presets: Vec<(String, BTreeSet<String>, BTreeSet<String>)> = Vec::new();
    for preset in &preset_names {
        let zh_rel = format!("presets/{preset}/zh.toml");
        let en_rel = format!("presets/{preset}/en.toml");
        let (pzh, mut pfzh) =
            parse_dict_path(&presets_dir.join(preset).join("zh.toml"), "zh", &zh_rel)?;
        findings.append(&mut pfzh);
        let (pen, mut pfen) =
            parse_dict_path(&presets_dir.join(preset).join("en.toml"), "en", &en_rel)?;
        findings.append(&mut pfen);
        for key in pzh.difference(&pen) {
            findings.push(Finding::error(
                format!("i18n/preset-zh-only:{preset}:{key}"),
                format!("{zh_rel} 有键 {key}，en.toml 缺失"),
            ));
        }
        for key in pen.difference(&pzh) {
            findings.push(Finding::error(
                format!("i18n/preset-en-only:{preset}:{key}"),
                format!("{en_rel} 有键 {key}，zh.toml 缺失"),
            ));
        }
        presets.push((preset.clone(), pzh, pen));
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
                    format!("{file}: 引用 i18n.{key}, 核心 {name}.toml 与预设 {preset} 均缺失"),
                ));
            } else {
                findings.push(Finding::error(
                    format!("i18n/missing-ref:{name}:{key}"),
                    format!("{file}: 引用 i18n.{key}, {name}.toml 缺失"),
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

/// 解析一个显式展示路径的词典文件（预设词典用）。
fn parse_dict_path(
    path: &Path,
    name: &str,
    display_rel: &str,
) -> Result<(BTreeSet<String>, Vec<Finding>), Error> {
    let mut findings = Vec::new();
    if !path.is_file() {
        findings.push(Finding::error(
            format!("i18n/missing-dict:{display_rel}"),
            format!("缺少 static/sep-i18n/{display_rel}"),
        ));
        return Ok((BTreeSet::new(), findings));
    }
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (keys, mut value_findings) = parse_dict(&text, name);
    findings.append(&mut value_findings);
    Ok((keys, findings))
}

/// 解析单个词典文件；缺失即一条 error（对齐旧脚本），不中止。
fn parse_dict_file(path: &Path, name: &str) -> Result<(BTreeSet<String>, Vec<Finding>), Error> {
    let mut findings = Vec::new();
    if !path.is_file() {
        findings.push(Finding::error(
            format!("i18n/missing-dict:{name}"),
            format!("缺少 static/sep-i18n/{name}.toml"),
        ));
        return Ok((BTreeSet::new(), findings));
    }
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (keys, mut value_findings) = parse_dict(&text, name);
    findings.append(&mut value_findings);
    Ok((keys, findings))
}

/// 解析一段词典文本，返回（键集，诊断）。
///
/// 公开出来是为了让单测直接喂字符串，不必搭临时目录。
#[must_use]
pub fn parse_dict(text: &str, name: &str) -> (BTreeSet<String>, Vec<Finding>) {
    let mut keys = BTreeSet::new();
    let mut findings = Vec::new();
    // 剥 BOM：旧脚本会被 BOM 打断首行的正则，这里是有意修正。
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.split('\n') {
        // awk 的 `sub(/\r$/,"")`：只剥行尾 CR（行内 CR 保留，后面会当非法字符报错）。
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !dict_line_re().is_match(line) {
            continue;
        }
        let Some(eq) = line.find('=') else {
            continue;
        };
        let key: String = line[..eq]
            .chars()
            .filter(|ch| *ch != ' ' && *ch != '\t')
            .collect();
        let rest = line[eq + 1..].trim_matches(|ch| ch == ' ' || ch == '\t');
        // rest 至少是 `""`（正则已保证首尾各一个引号）。
        let value = if rest.len() >= 2 {
            &rest[1..rest.len() - 1]
        } else {
            ""
        };
        keys.insert(key.clone());
        if value.contains('"') || value.contains('\\') || value.contains('\r') {
            findings.push(
                Finding::error(
                    format!("i18n/bad-value:{name}:{key}"),
                    format!(
                        "{name}.toml: 键 {key} 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入"
                    ),
                )
                .at_path(format!("static/sep-i18n/{name}.toml")),
            );
        }
    }
    (keys, findings)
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
    fn parse_dict_keeps_only_quoted_single_line_entries() {
        let text = "\
# 注释不算键
skip = \"跳到正文\"
bad_no_quotes = 正文
  indented = \"值\"
toc = \"本页目录\"   # 行尾注释会让整行不算键
empty = \"\"
";
        let (keys, findings) = parse_dict(text, "zh");
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(keys.into_iter().collect::<Vec<_>>(), vec!["empty", "skip"]);
    }

    #[test]
    fn parse_dict_rejects_quotes_backslash_and_cr_in_value() {
        let text = "a = \"x\\\"y\"\nb = \"x\\\\y\"\nc = \"x\ry\"\n";
        let (keys, findings) = parse_dict(text, "zh");
        assert_eq!(keys.len(), 3);
        let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            messages,
            vec![
                "zh.toml: 键 a 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入",
                "zh.toml: 键 b 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入",
                "zh.toml: 键 c 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入",
            ]
        );
    }

    #[test]
    fn parse_dict_strips_bom() {
        let text = "\u{feff}skip = \"跳到正文\"\n";
        let (keys, findings) = parse_dict(text, "zh");
        assert!(findings.is_empty());
        assert_eq!(keys.into_iter().collect::<Vec<_>>(), vec!["skip"]);
    }

    #[test]
    fn parse_dict_tolerates_crlf() {
        let text = "skip = \"跳到正文\"\r\ntoc = \"本页目录\"\r\n";
        let (keys, findings) = parse_dict(text, "zh");
        assert!(findings.is_empty());
        assert_eq!(keys.len(), 2);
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
