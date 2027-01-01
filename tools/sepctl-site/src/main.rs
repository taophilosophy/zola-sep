#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        reason = "测试中对固定字符串片段与计数做算术检查没有意义"
    )
)]
//! SEP-CN → Zola 内容构建器。
//!
//! 只读内容仓（docs 子模块）的 zh/、en/、baseline/entries.json、README.md、
//! zh/SUMMARY.md，把页面写入 Zola 的 content/ 目录：
//! - 原生多语言：zh 为默认语言（`page.md`），en 为译文（`page.en.md`）
//! - 显式 `path` 固定 URL；zh 侧另写 `aliases` 保留旧 `/zh/...` 地址
//! - 注入 TOML front matter：`title`/`template`/`path`/`weight`/`updated`/`[extra].lang`/`source`/`[extra.version]`
//! - 相对链接改写为站点绝对路径；`^{...}`/`_{...}` 转 `<sup>`/`<sub>`
//! - 标题注入显式锚点 ID（保留中日韩字符，接近旧站锚点）
//! - zh 侧按 SUMMARY 顺序赋 weight；en 侧按标题排序
//! - README.md → _index.md；生成每个目录的 section _index.md
//! - zh/assets → static/assets，en/assets → static/en/assets（图片参考可解析）
//!
//! 源文件不改；content/ 与 static/ 都是构建产物。

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub mod gitbook;
mod toc;
mod toc_build;

#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    zh_doc: Option<String>,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    archive_edition: Option<String>,
    #[serde(default)]
    authors: Option<Vec<String>>,
    #[serde(default)]
    pubinfo: Option<PubInfo>,
    #[serde(default)]
    yuanwen: Option<Yuanwen>,
    #[serde(default)]
    files: Option<Vec<File>>,
}

#[derive(Deserialize)]
struct PubInfo {
    #[serde(default)]
    first_published: Option<String>,
    #[serde(default)]
    substantive_revision: Option<String>,
}

#[derive(Deserialize)]
struct Yuanwen {
    #[serde(default)]
    md: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Clone, Default)]
struct Version {
    authors: Vec<String>,
    source_url: String,
    edition: String,
    first_published: String,
    substantive_revision: String,
    sha256: String,
}

/// 作者索引（specs/086 T-15）：聚合 zh 词条页的 `extra.authors`，并用
/// `zh/ren-ming-biao.md` 归一别名与中文译名，产出 `content/authors.json` 与
/// `content/authors.md`（单页 `/authors/`，不启 taxonomy、不建 per-author 页）。
#[derive(Default)]
struct AuthorIndex {
    /// 人名表行：原文与清洗后的中文译名（无汉字时为 None）。
    registry: Vec<RegistryPerson>,
    /// 归一化姓名键（折叠变音符、小写、姓/名两种顺序）→ registry 下标。
    lookup: HashMap<String, usize>,
    /// 规范作者键 → 该作者的条目列表。
    buckets: HashMap<String, AuthorBucket>,
    /// 至少有一位作者的词条 URL（去重计数用）。
    entries: HashSet<String>,
}

struct RegistryPerson {
    zh: Option<String>,
}

#[derive(Default)]
struct AuthorBucket {
    /// 排序键：优先「姓, 名」原文；无逗号时用展示名。
    sort_key: String,
    /// 展示名（名 姓）。
    name: String,
    /// 人名表中文译名（可选）。
    zh: Option<String>,
    entries: Vec<AuthorEntry>,
}

#[derive(Clone, PartialEq, Eq)]
struct AuthorEntry {
    title: String,
    url: String,
}

/// 拉丁字母变音符折叠（作者名排序/归一分节用；不引入额外 crate）。
fn fold_latin_char(c: char) -> Option<char> {
    Some(match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å'
        | 'ā' | 'ă' | 'ą' | 'Æ' | 'æ' => 'a',
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' | 'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'Ď' | 'Đ' | 'ď' | 'đ' | 'Ð' | 'ð' => 'd',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ'
        | 'ė' | 'ę' | 'ě' => 'e',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'Ĥ' | 'Ħ' | 'ĥ' | 'ħ' => 'h',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī'
        | 'ĭ' | 'į' | 'ı' => 'i',
        'Ĵ' | 'ĵ' => 'j',
        'Ķ' | 'ķ' => 'k',
        'Ł' | 'ł' => 'l',
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ń' | 'Ņ' | 'Ň' | 'Ñ' | 'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ń' | 'ņ' | 'ň'
        | 'ñ' => 'n',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø'
        | 'ō' | 'ŏ' | 'ő' | 'Œ' | 'œ' => 'o',
        'Ŕ' | 'Ŗ' | 'Ř' | 'ŕ' | 'ŗ' | 'ř' => 'r',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'ś' | 'ŝ' | 'ş' | 'š' | 'ß' => 's',
        'Ţ' | 'Ť' | 'Ŧ' | 'ţ' | 'ť' | 'ŧ' | 'Þ' | 'þ' => 't',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'ù' | 'ú' | 'û' | 'ü' | 'ũ'
        | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'Ŵ' | 'ŵ' => 'w',
        'Ý' | 'Ÿ' | 'Ŷ' | 'ý' | 'ÿ' | 'ŷ' => 'y',
        'Ź' | 'Ż' | 'Ž' | 'ź' | 'ż' | 'ž' => 'z',
        _ => return None,
    })
}

/// 姓名折叠：小写、去变音符、标点/空白归一为单个空格。
fn fold_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for c in name.chars() {
        let folded = if c.is_ascii_alphanumeric() {
            Some(c.to_ascii_lowercase())
        } else if let Some(f) = fold_latin_char(c) {
            Some(f)
        } else if c.is_alphanumeric() {
            Some(c.to_lowercase().next().unwrap_or(c))
        } else {
            None
        };
        match folded {
            Some(ch) => {
                out.push(ch);
                last_space = false;
            }
            None => {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            }
        }
    }
    out.trim().to_string()
}

/// 姓名的归一化查找键：「名 姓」与「姓 名」两种顺序（仅当原文含逗号时给出逆序）。
fn person_keys(name: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let folded = fold_name(name);
    if !folded.is_empty() {
        keys.push(folded.clone());
    }
    if let Some((last, first)) = name.split_once(',') {
        let reversed = fold_name(&format!("{first} {last}"));
        if !reversed.is_empty() && !keys.contains(&reversed) {
            keys.push(reversed);
        }
    }
    keys
}

/// 人名表「译法」列清洗：去掉括注；只有主文含汉字才作为中文名。
fn clean_zh_name(cell: &str) -> Option<String> {
    let main = cell.split(['（', '(']).next().unwrap_or("").trim();
    if main.is_empty() {
        return None;
    }
    if main.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
        Some(main.to_string())
    } else {
        None
    }
}

/// 作者分节字母：折叠后的首个拉丁字母大写，否则 `#`。
fn bucket_letter(sort_key: &str) -> char {
    let folded = fold_name(sort_key);
    match folded.chars().next() {
        Some(c) if c.is_ascii_lowercase() => c.to_ascii_uppercase(),
        _ => '#',
    }
}

impl AuthorIndex {
    fn new(docs: &Path) -> Self {
        let mut index = Self::default();
        index.load_registry(&docs.join("zh").join("ren-ming-biao.md"));
        index
    }

    /// 读 `zh/ren-ming-biao.md`：| 原文 | 别名 | 译法 | ... |；缺失时保持空表。
    fn load_registry(&mut self, path: &Path) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with("| ")
                || trimmed.starts_with("| ---")
                || trimmed.starts_with("| 原文")
            {
                continue;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() < 3 {
                continue;
            }
            let Some(&original) = cells.first() else {
                continue;
            };
            if original.is_empty() {
                continue;
            }
            let Some(&zh_cell) = cells.get(2) else {
                continue;
            };
            let original = original.to_string();
            let zh = clean_zh_name(zh_cell);
            let idx = self.registry.len();
            self.registry.push(RegistryPerson { zh });
            let mut names = vec![original];
            let alias_cell = cells.get(1).copied().unwrap_or_default();
            for alias in alias_cell.split([';', '；', '、', '/']) {
                let alias = alias.trim();
                if !alias.is_empty() && alias != "—" {
                    names.push(alias.to_string());
                }
            }
            for name in names {
                for key in person_keys(&name) {
                    self.lookup.entry(key).or_insert(idx);
                }
            }
        }
    }

    /// 记录一位作者与一个词条（zh 页）。
    fn record(&mut self, raw: &str, title: &str, url: &str) {
        let raw = raw.trim();
        if raw.is_empty() || title.is_empty() || url.is_empty() {
            return;
        }
        let display = display_author(raw);
        let mut row = None;
        for key in person_keys(raw).into_iter().chain(person_keys(&display)) {
            if let Some(&idx) = self.lookup.get(&key) {
                row = Some(idx);
                break;
            }
        }
        let sort_key = if raw.contains(',') {
            raw.to_string()
        } else {
            display.clone()
        };
        let (canonical, zh) = match row {
            Some(idx) => (
                format!("row:{idx}"),
                self.registry.get(idx).and_then(|person| person.zh.clone()),
            ),
            None => (format!("name:{}", fold_name(&display)), None),
        };
        let bucket = self
            .buckets
            .entry(canonical)
            .or_insert_with(|| AuthorBucket {
                sort_key: sort_key.clone(),
                name: display.clone(),
                zh: zh.clone(),
                entries: Vec::new(),
            });
        if bucket.zh.is_none() {
            bucket.zh = zh;
        }
        if !bucket.entries.iter().any(|e| e.url == url) {
            bucket.entries.push(AuthorEntry {
                title: title.to_string(),
                url: url.to_string(),
            });
        }
        self.entries.insert(url.to_string());
    }

    /// 输出 JSON 载荷：A–Z 全部分节（含空节，保证锚点齐全）＋有内容时追加 `#`。
    fn to_json(&self) -> serde_json::Value {
        let mut groups: BTreeMap<char, Vec<&AuthorBucket>> = BTreeMap::new();
        for bucket in self.buckets.values() {
            groups
                .entry(bucket_letter(&bucket.sort_key))
                .or_default()
                .push(bucket);
        }
        let mut letters: Vec<char> = ('A'..='Z').collect();
        if groups.contains_key(&'#') {
            letters.push('#');
        }
        let groups_json: Vec<serde_json::Value> = letters
            .iter()
            .map(|letter| {
                let mut list: Vec<&AuthorBucket> = groups.get(letter).cloned().unwrap_or_default();
                list.sort_by(|a, b| {
                    fold_name(&a.sort_key)
                        .cmp(&fold_name(&b.sort_key))
                        .then_with(|| a.name.cmp(&b.name))
                });
                let authors: Vec<serde_json::Value> = list
                    .iter()
                    .map(|bucket| {
                        let mut entries = bucket.entries.clone();
                        entries.sort_by(|a, b| a.url.cmp(&b.url));
                        serde_json::json!({
                            "name": bucket.name,
                            "zh": bucket.zh,
                            "sort": bucket.sort_key,
                            "entries": entries.iter().map(|e| serde_json::json!({
                                "title": e.title,
                                "url": e.url,
                            })).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                serde_json::json!({ "letter": letter.to_string(), "authors": authors })
            })
            .collect();
        serde_json::json!({
            "count": self.buckets.len(),
            "entry_count": self.entries.len(),
            "groups": groups_json,
        })
    }
}

/// 写 `content/authors.json` 与 `content/authors.md`（T-15）。
///
/// 必须在 `write_toc_files` 之后调用：作者页不进目录数据（导航入口由站点 nav 提供）。
fn write_authors(out: &Path, index: &AuthorIndex) -> Result<(), String> {
    let json = index.to_json();
    let json_path = out.join("authors.json");
    fs::write(
        &json_path,
        serde_json::to_string(&json).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写 {} 失败: {e}", json_path.display()))?;
    // 作者页同样是登记表（无章节结构）：不显示左侧目录（2026-12-27 裁定 2.4），
    // 宽版正文与首页同宽 80vw（2026-12-29 裁定）。
    let md = "+++\ntitle = \"作者列表\"\ntemplate = \"authors.html\"\npath = \"authors\"\nweight = 999999\n\n[extra]\nlayout = \"wide\"\nsidebar = false\nlang = \"zh\"\nsource = \"authors\"\n+++\n";
    let md_path = out.join("authors.md");
    fs::write(&md_path, md).map_err(|e| format!("写 {} 失败: {e}", md_path.display()))?;
    Ok(())
}

#[derive(Default)]
struct Stats {
    pages: usize,
    sections: usize,
    md_links: usize,
    rewritten: usize,
    unresolved: usize,
    sup: usize,
    sub: usize,
    ids: usize,
    updated: usize,
    anchor_fallbacks: usize,
    bytes_in: u64,
}

struct Counts {
    md_links: usize,
    rewritten: usize,
    unresolved: usize,
    sup: usize,
    sub: usize,
    ids: usize,
}

/// 站点构建器读取的配置（site.toml 的 `[build]` 表）。
///
/// 站点显示文案不再写死在构建器里；主题不消费本表。空配置 + 内容自带的
/// 标题/日期原样回退，保证脱离 site.toml 的最小内容树仍可构建。
#[derive(Clone, Default)]
struct BuildConfig {
    summary_title: HashMap<String, String>,
    home_fallback_title: HashMap<String, String>,
    supplument_suffix: HashMap<String, String>,
    reference_note_marker: String,
    date_formats: HashMap<String, String>,
}

impl BuildConfig {
    fn localized(map: &HashMap<String, String>, lang: &str) -> String {
        map.get(lang).cloned().unwrap_or_default()
    }
    fn summary_title(&self, lang: &str) -> String {
        Self::localized(&self.summary_title, lang)
    }
    fn home_fallback_title(&self, lang: &str) -> String {
        Self::localized(&self.home_fallback_title, lang)
    }
    fn supplument_suffix(&self, lang: &str) -> String {
        Self::localized(&self.supplument_suffix, lang)
    }
    fn date_format(&self, lang: &str) -> String {
        Self::localized(&self.date_formats, lang)
    }
}

/// 把一段 `"..."` TOML 字符串值还原（支持 `\"` 与 `\\`）。
#[allow(
    dead_code,
    reason = "旧 site.toml 内联表解析入口，保留兼容测试与旧调用"
)]
fn parse_quoted(value: &str) -> Result<String, String> {
    let v = value.trim();
    if v.len() < 2 || !v.starts_with('"') || !v.ends_with('"') {
        return Err(format!("期望双引号字符串，得到: {v}"));
    }
    let inner = &v[1..v.len().saturating_sub(1)];
    let mut out = String::new();
    let mut chars = inner.char_indices();
    while let Some((_, ch)) = chars.next() {
        if ch == '\\' {
            if let Some((_, next)) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

/// 解析 TOML 内联表 `{ zh = "...", en = "..." }`。
#[allow(
    dead_code,
    reason = "旧 site.toml 内联表解析入口，保留兼容测试与旧调用"
)]
fn parse_inline_table(value: &str, key: &str) -> Result<HashMap<String, String>, String> {
    let v = value.trim();
    if !v.starts_with('{') || !v.ends_with('}') {
        return Err(format!(
            "[build].{key} 必须是 {{ zh = \"...\", en = \"...\" }} 形式"
        ));
    }
    let inner = &v[1..v.len().saturating_sub(1)];
    let mut map = HashMap::new();
    // 按引号外的逗号切分；值里不含逗号以外嵌套结构。
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quoted {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
            current.push(ch);
            continue;
        }
        if ch == ',' && !quoted {
            parts.push(current.clone());
            current = String::new();
            continue;
        }
        current.push(ch);
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((name, raw)) = part.split_once('=') else {
            return Err(format!("[build].{key} 的内联表项缺少 =: {part}"));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("[build].{key} 的内联表项缺键名: {part}"));
        }
        let text = parse_quoted(raw).map_err(|e| format!("[build].{key}.{name}: {e}"))?;
        map.insert(name.to_string(), text);
    }
    Ok(map)
}

/// 解析 `[build]` 表（兼容旧 `site.toml` 的 TOML 与 `zola.toml` 的
/// `[extra.sep.site.build]`）。未知键显式报错，避免拼写错误静默丢失文案。
fn parse_build_table(table: &toml::Value) -> Result<BuildConfig, String> {
    let Some(entries) = table.as_table() else {
        return Err("[build] 必须是表".to_string());
    };
    let mut cfg = BuildConfig::default();
    for (key, value) in entries {
        match key.as_str() {
            "summary_title" => cfg.summary_title = toml_string_map(value, key)?,
            "home_fallback_title" => cfg.home_fallback_title = toml_string_map(value, key)?,
            "supplement_suffix" => cfg.supplument_suffix = toml_string_map(value, key)?,
            "reference_note_marker" => {
                cfg.reference_note_marker = value
                    .as_str()
                    .ok_or_else(|| format!("[build].{key} 必须是字符串"))?
                    .to_string();
            }
            "date_formats" => cfg.date_formats = toml_string_map(value, key)?,
            other => return Err(format!("[build] 未知键: {other}")),
        }
    }
    Ok(cfg)
}

fn toml_string_map(value: &toml::Value, key: &str) -> Result<HashMap<String, String>, String> {
    let Some(table) = value.as_table() else {
        return Err(format!(
            "[build].{key} 必须是 {{ zh = \"...\", en = \"...\" }} 表"
        ));
    };
    let mut out = HashMap::new();
    for (name, item) in table {
        let Some(text) = item.as_str() else {
            return Err(format!("[build].{key}.{name} 必须是字符串"));
        };
        out.insert(name.clone(), text.to_string());
    }
    Ok(out)
}

/// 解析旧 `site.toml` 文本中的 `[build]` 表（保留给旧测试与旧入口）。
#[allow(dead_code, reason = "旧 site.toml 解析入口，保留给旧测试与旧站点配置")]
fn parse_build_config(text: &str) -> Result<BuildConfig, String> {
    let value: toml::Value =
        toml::from_str(text).map_err(|error| format!("解析 [build] 失败: {error}"))?;
    match value.get("build") {
        Some(table) => parse_build_table(table),
        None => Ok(BuildConfig::default()),
    }
}

/// 读取站点配置：显式 `--site` 优先；自动探测顺序
/// `zola.toml [extra.sep.site.build]` → `site.toml` → `sep-site.toml`；
/// 都没有时返回空配置（最小内容树可独立构建）。
fn load_build_config(site_path: Option<&Path>) -> Result<BuildConfig, String> {
    let path: Option<PathBuf> = if let Some(path) = site_path {
        Some(path.to_path_buf())
    } else if Path::new("site.toml").is_file() {
        Some(PathBuf::from("site.toml"))
    } else if Path::new("sep-site.toml").is_file() {
        Some(PathBuf::from("sep-site.toml"))
    } else if Path::new("zola.toml").is_file() {
        Some(PathBuf::from("zola.toml"))
    } else {
        None
    };
    let Some(path) = path else {
        return Ok(BuildConfig::default());
    };
    let text = read_text_checked(&path, "site.toml")?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|error| format!("解析 {} 失败: {error}", path.display()))?;
    if let Some(build) = value
        .get("extra")
        .and_then(|extra| extra.get("sep"))
        .and_then(|sep| sep.get("site"))
        .and_then(|site| site.get("build"))
    {
        return parse_build_table(build);
    }
    match value.get("build") {
        Some(build) => parse_build_table(build),
        None => Ok(BuildConfig::default()),
    }
}

/// 命令行入口：解析参数并执行站点构建；参数错误或构建失败时以非零状态退出。
pub fn main() {
    let mut docs = PathBuf::from("docs");
    let mut out = PathBuf::from("content");
    let mut static_dir = PathBuf::from("static");
    let mut site_arg: Option<PathBuf> = None;
    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--docs" => docs = next_arg(&mut it, "--docs").into(),
            "--out" => out = next_arg(&mut it, "--out").into(),
            "--static" => static_dir = next_arg(&mut it, "--static").into(),
            "--site" => site_arg = Some(next_arg(&mut it, "--site").into()),
            "-h" | "--help" => {
                println!(
                    "用法: sep-site-builder --docs <内容仓> --out <content 目录> --static <static 目录> [--site <site.toml>]"
                );
                return;
            }
            other => {
                eprintln!("未知参数: {other}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = run(&docs, &out, &static_dir, site_arg.as_deref()) {
        eprintln!("builder: {e}");
        std::process::exit(1);
    }
}

/// 取命令行选项的参数值；缺失时输出错误并以状态码 2 退出。
fn next_arg(it: &mut impl Iterator<Item = String>, flag: &str) -> String {
    if let Some(value) = it.next() {
        value
    } else {
        eprintln!("{flag} 缺参数");
        std::process::exit(2);
    }
}

fn read_text_checked(path: &Path, label: &str) -> Result<String, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("{label}: 读取 {} 元数据失败: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{label}: {} 是符号链接，拒绝读取", path.display()));
    }
    if !meta.is_file() {
        return Err(format!("{label}: {} 不是普通文件", path.display()));
    }
    fs::read_to_string(path).map_err(|e| format!("{label}: 读 {} 失败: {e}", path.display()))
}

fn dir_if_present(path: &Path, label: &str) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("{label}: {} 是符号链接，拒绝处理", path.display()));
            }
            if !meta.is_dir() {
                return Err(format!("{label}: {} 不是目录", path.display()));
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{label}: 读取 {} 元数据失败: {e}", path.display())),
    }
}

fn canonical_dir(path: &Path, label: &str) -> Result<PathBuf, String> {
    let abs =
        fs::canonicalize(path).map_err(|e| format!("{label}: 无法解析 {}: {e}", path.display()))?;
    if !abs.is_dir() {
        return Err(format!("{label}: {} 不是目录", abs.display()));
    }
    Ok(abs)
}

/// 输出目录必须是显式命名、不含 `..`、且与 docs 无包含关系。
/// 这样 `--out .`、`--out ..`、`--out docs/content` 都不会删掉源码或仓库根。
fn guarded_output(docs: &Path, path: &Path, label: &str) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err(format!("{label}: 输出路径不能为空"));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "{label}: 输出路径不允许包含 ..: {}",
            path.display()
        ));
    }
    let Some(name) = path.file_name() else {
        return Err(format!("{label}: 输出路径缺少目录名: {}", path.display()));
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("{label}: 创建父目录 {} 失败: {e}", parent.display()))?;
    let parent_abs = fs::canonicalize(parent)
        .map_err(|e| format!("{label}: 无法解析父目录 {}: {e}", parent.display()))?;
    let abs = parent_abs.join(name);
    if abs == docs || abs.starts_with(docs) || docs.starts_with(&abs) {
        return Err(format!(
            "{label}: 输出路径不能与 docs 重叠: {} / {}",
            abs.display(),
            docs.display()
        ));
    }
    if abs.parent().is_none() {
        return Err(format!(
            "{label}: 输出路径不能是文件系统根: {}",
            abs.display()
        ));
    }
    Ok(abs)
}

/// 逐目录写出的相对路径必须只含普通组件：拒绝绝对路径、`.`/`..`、反斜杠与控制字符。
/// `walk_dir` 已拒绝异常文件名，这里是对 `dirs` 集合的第二道防线（也便于单测直接覆盖）。
fn safe_output_dir(dir: &str) -> Option<PathBuf> {
    if dir.is_empty() {
        return None;
    }
    let path = Path::new(dir);
    if path.is_absolute() {
        return None;
    }
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if text.is_empty() || text.contains('\\') || text.chars().any(char::is_control) {
                    return None;
                }
                cleaned.push(part);
            }
            _ => return None,
        }
    }
    if cleaned.as_os_str().is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// zh 目录 README 的 alias 行：目录组件先过白名单，再用 `toml_string` 转义输出。
fn zh_dir_alias_line(dir_rel: &str) -> Result<String, String> {
    if dir_rel.is_empty()
        || dir_rel.contains('\\')
        || dir_rel.chars().any(char::is_control)
        || safe_output_dir(dir_rel).is_none()
    {
        return Err(format!("不安全的目录路径，拒绝生成 alias: {dir_rel}"));
    }
    let alias = format!("/zh/{dir_rel}/");
    Ok(format!("aliases = [{}]\n", toml_string(&alias)))
}

/// 执行站点构建：读取内容仓，写出 Zola `content/` 与 `static/`。
///
/// # Errors
///
/// 输入目录非法、路径越界、遇到符号链接，或读取/写出失败时返回错误信息。
pub fn run(
    docs: &Path,
    out: &Path,
    static_dir: &Path,
    site_path: Option<&Path>,
) -> Result<(), String> {
    let docs = canonical_dir(docs, "docs")?;
    if !dir_if_present(&docs.join("zh"), "docs/zh")?
        || !dir_if_present(&docs.join("en"), "docs/en")?
    {
        return Err(format!("{} 下找不到 zh/ 或 en/", docs.display()));
    }
    let out = guarded_output(&docs, out, "out")?;
    let static_dir = guarded_output(&docs, static_dir, "static")?;
    if out == static_dir {
        return Err("out 与 static 不能是同一目录".to_string());
    }
    let build = load_build_config(site_path)?;
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("清理 {} 失败: {e}", out.display()))?;
    }
    if static_dir.exists() {
        fs::remove_dir_all(&static_dir)
            .map_err(|e| format!("清理 {} 失败: {e}", static_dir.display()))?;
    }
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    let versions = load_versions(&docs)?;
    let summary = load_summary(&docs.join("zh").join("SUMMARY.md"))?;
    let git_times = load_git_times(&docs);
    // URL → 暂存内容路径（`a/foo.md` / `a/foo.en.md`）：把站内链接改写成 Zola `@/` 形式，
    // 这样 Zola 会记录 page.internal_links 并计算 page.backlinks（只有 `@/` 链接进反链）。
    let pages = build_page_map(&docs)?;

    write_homepage(&docs, &out, "zh", &git_times, &build, &pages)?;
    write_homepage(&docs, &out, "en", &git_times, &build, &pages)?;

    let mut stats = Stats::default();
    let mut dirs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut index_dirs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut authors = AuthorIndex::new(&docs);

    stage_lang(
        &docs,
        &out,
        "zh",
        &summary,
        &versions,
        &git_times,
        &mut dirs,
        &mut index_dirs,
        &mut stats,
        &build,
        &mut authors,
        &pages,
    )?;
    stage_lang(
        &docs,
        &out,
        "en",
        &summary,
        &versions,
        &git_times,
        &mut dirs,
        &mut index_dirs,
        &mut stats,
        &build,
        &mut authors,
        &pages,
    )?;

    write_sections(&out, &dirs, &index_dirs, &summary)?;
    stats.sections = dirs.len().saturating_add(2);
    // `@/` 链接的锚点校验（与 `zola check` 同口径的保守集合）：目标页不存在的锚点
    // 回退为原站内 URL（旧行为：页面能打开，锚点仍由浏览器尽力匹配），避免构建/检查失败；
    // 其余有效锚点与无锚点链接保留 `@/` 并计入 Zola 反链。
    stats.anchor_fallbacks = sanitize_anchor_links(&out)?;

    // 逐卷目录：SUMMARY 顺序 + 分类目录（mu-lu-s）。替代运行期抽取 HTML 片段。
    write_toc_files(&docs, &out, &static_dir)?;

    // 作者单页（T-15）：在目录数据生成之后写出，作者页不混进侧栏「未列入目录」分组。
    write_authors(&out, &authors)?;

    copy_assets(&docs, &static_dir)?;

    println!("pages={}", stats.pages);
    println!("sections={}", stats.sections);
    println!("bytes_in={}", stats.bytes_in);
    println!("md_links={}", stats.md_links);
    println!("rewritten={}", stats.rewritten);
    println!("anchor_fallbacks={}", stats.anchor_fallbacks);
    println!("unresolved={}", stats.unresolved);
    println!("sup={}", stats.sup);
    println!("sub={}", stats.sub);
    println!("ids={}", stats.ids);
    println!("updated={}", stats.updated);
    Ok(())
}

fn load_versions(docs: &Path) -> Result<HashMap<String, Version>, String> {
    let path = docs.join("baseline").join("entries.json");
    let raw = read_text_checked(&path, "entries.json")?;
    let root: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let entries = root
        .get("entries")
        .and_then(|v| v.as_array())
        .ok_or("entries.json 缺 entries 数组")?;

    let mut map = HashMap::new();
    for e in entries {
        let entry: Entry = serde_json::from_value(e.clone()).map_err(|e| e.to_string())?;
        let sha = entry
            .files
            .as_ref()
            .and_then(|f| f.iter().find(|x| x.kind.as_deref() == Some("main")))
            .and_then(|x| x.sha256.clone())
            .unwrap_or_default();
        let ver = Version {
            authors: entry.authors.unwrap_or_default(),
            source_url: entry.source_url,
            edition: entry.archive_edition.unwrap_or_default(),
            first_published: entry
                .pubinfo
                .as_ref()
                .and_then(|p| p.first_published.clone())
                .unwrap_or_default(),
            substantive_revision: entry
                .pubinfo
                .as_ref()
                .and_then(|p| p.substantive_revision.clone())
                .unwrap_or_default(),
            sha256: sha,
        };
        if let Some(doc) = entry.zh_doc {
            map.insert(normalize_path(&doc), ver.clone());
        }
        if let Some(md) = entry.yuanwen.as_ref().and_then(|y| y.md.clone()) {
            map.insert(normalize_path(&md), ver);
        }
    }
    Ok(map)
}

fn normalize_path(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches("./").to_string()
}

/// SUMMARY 解析：href → (weight, title)。weight 按全文出现序单调递增，
/// 保证每个 section 内按 SUMMARY 顺序排列；title 用于目录与页面标题回退。
struct Summary {
    weight: HashMap<String, u64>,
    title: HashMap<String, String>,
    group_title: HashMap<String, String>,
}

fn load_summary(path: &Path) -> Result<Summary, String> {
    let mut out = Summary {
        weight: HashMap::new(),
        title: HashMap::new(),
        group_title: HashMap::new(),
    };
    if !path.exists() {
        return Ok(out);
    }
    let text = read_text_checked(path, "SUMMARY")?;
    let mut counter: u64 = 0;
    let mut group = String::new();
    for line in text.lines() {
        if let Some(g) = line.strip_prefix("## ") {
            group = g.trim().to_string();
            continue;
        }
        let m = parse_bullet(line);
        let Some((title, href)) = m else {
            continue;
        };
        let href = href.trim_start_matches("./");
        if href == "../README.md" {
            continue; // 首页
        }
        let key = format!("zh/{}", normalize_path(href));
        out.weight.entry(key.clone()).or_insert_with(|| {
            let w = counter;
            counter = counter.saturating_add(1);
            w
        });
        out.title.entry(key).or_insert(title);
        if !group.is_empty() {
            out.group_title
                .entry(group.clone())
                .or_insert_with(|| group.clone());
        }
    }
    Ok(out)
}

/// 解析 `* [title](href)`；`* \*...`（别名/占位母行）返回 None。
fn parse_bullet(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let body = trimmed.strip_prefix('*')?.trim_start();
    if body.starts_with("\\*") {
        return None;
    }
    let rest = body.strip_prefix('[')?;
    let close = rest.find("](")?;
    let title = rest[..close].to_string();
    let after = &rest[close.saturating_add(2)..];
    let end = after.find(')')?;
    let href = after[..end].to_string();
    Some((title, href))
}

/// 逐文件取最近一次提交时间（一次 git log 扫描，按新→旧取首见）。
fn load_git_times(docs: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let output = Command::new("git")
        .arg("-C")
        .arg(docs)
        .args([
            "log",
            "--pretty=format:%ct",
            "--name-only",
            "--no-renames",
            "--",
            ".",
        ])
        .output();
    let Ok(output) = output else { return map };
    if !output.status.success() {
        return map;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut stamp = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.len() >= 8 && line.chars().all(|c| c.is_ascii_digit()) {
            stamp = line.to_string();
            continue;
        }
        if stamp.is_empty() {
            continue;
        }
        if let Ok(ts) = stamp.parse::<i64>()
            && let Some(time) = rfc3339(ts)
        {
            map.entry(line.to_string()).or_insert(time);
        }
    }
    map
}

/// "Finlayson, James Gordon" → "James Gordon Finlayson"；无逗号则原样。
fn display_author(name: &str) -> String {
    match name.split_once(", ") {
        Some((last, first)) => format!("{first} {last}"),
        None => name.to_string(),
    }
}

/// 解析 "Mar 10, 2007" 这类英文日期为 `(月, 日, 年)`；无法解析返回 `None`。
fn parse_pubinfo_date(value: &str) -> Option<(u32, u32, i32)> {
    let months = [
        ("january", 1),
        ("february", 2),
        ("march", 3),
        ("april", 4),
        ("may", 5),
        ("june", 6),
        ("july", 7),
        ("august", 8),
        ("september", 9),
        ("october", 10),
        ("november", 11),
        ("december", 12),
    ];
    let cleaned = value.replace(',', " ");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let month = parts.first()?.to_lowercase();
    let month = months
        .iter()
        .find(|(name, _)| *name == month || name[..3] == month)
        .map(|(_, n)| *n)?;
    let day = parts.get(1)?.parse::<u32>().ok()?;
    let year = parts.get(2)?.parse::<i32>().ok()?;
    Some((month, day, year))
}

/// 机器可读日期（ISO 8601 `YYYY-MM-DD`）。
///
/// 结构化数据（JSON-LD 的 `datePublished`、Google Scholar 的 `citation_publication_date`）
/// 只认机器格式；展示用的本地化文本仍由 `localize_date` 产出。两者必须分成两张表，
/// 否则「2011年3月9日」会被当成日期值写进 JSON-LD（2026-12-25 线上实测的缺陷）。
///
/// 无法解析时返回空串（不猜）；输入本身已是 ISO 时原样保留（只做补零）。
fn iso_date(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    if let Some((month, day, year)) = parse_pubinfo_date(value) {
        return format!("{year:04}-{month:02}-{day:02}");
    }
    let trimmed = value.trim();
    let date_part = trimmed.split(['T', ' ']).next().unwrap_or(trimmed);
    let numbers: Vec<&str> = date_part.split(['-', '/']).collect();
    let Some(year_text) = numbers.first() else {
        return String::new();
    };
    if numbers.len() == 3
        && year_text.len() == 4
        && numbers
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        let month = numbers.get(1).and_then(|part| part.parse::<u32>().ok());
        let day = numbers.get(2).and_then(|part| part.parse::<u32>().ok());
        if let (Some(month), Some(day)) = (month, day) {
            return format!("{year_text}-{month:02}-{day:02}");
        }
    }
    String::new()
}

/// 把 "Mar 10, 2007" 这类英文日期按目标语言本地化；无法解析则原样返回。
fn localize_date(value: &str, lang: &str, build: &BuildConfig) -> String {
    if value.is_empty() {
        return value.to_string();
    }
    let date_format = build.date_format(lang);
    if date_format.is_empty() {
        return value.to_string();
    }
    match parse_pubinfo_date(value) {
        Some((m, d, y)) => date_format
            .replace("{year}", &format!("{y}"))
            .replace("{month}", &format!("{m}"))
            .replace("{day}", &format!("{d}")),
        None => value.to_string(),
    }
}

fn rfc3339(ts: i64) -> Option<String> {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days)?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    ))
}

/// Howard Hinnant 的 `civil_from_days`；日期超出可表示范围时返回 `None`。
fn civil_from_days(z: i64) -> Option<(i64, u32, u32)> {
    let z = z.checked_add(719_468)?;
    let shifted = if z >= 0 { z } else { z.checked_sub(146_096)? };
    let era = shifted.checked_div(146_097)?;
    let doe = z.checked_sub(era.checked_mul(146_097)?)?;
    let doe = u64::try_from(doe).ok()?;
    let yoe = doe
        .checked_sub(doe / 1_460)?
        .checked_add(doe / 36_524)?
        .checked_sub(doe / 146_096)?
        .checked_div(365)?;
    let y = i64::try_from(yoe)
        .ok()?
        .checked_add(era.checked_mul(400)?)?;
    let doy = doe.checked_sub(
        yoe.checked_mul(365)?
            .checked_add(yoe / 4)?
            .checked_sub(yoe / 100)?,
    )?;
    let mp = doy.checked_mul(5)?.checked_add(2)?.checked_div(153)?;
    let d = u32::try_from(
        doy.checked_sub(mp.checked_mul(153)?.checked_add(2)?.checked_div(5)?)?
            .checked_add(1)?,
    )
    .ok()?;
    let m_value = if mp < 10 {
        mp.checked_add(3)?
    } else {
        mp.checked_sub(9)?
    };
    let m = u32::try_from(m_value).ok()?;
    let year = if m <= 2 { y.checked_add(1)? } else { y };
    Some((year, m, d))
}

fn write_homepage(
    docs: &Path,
    out: &Path,
    lang: &str,
    git_times: &HashMap<String, String>,
    build: &BuildConfig,
    pages: &PageMap,
) -> Result<(), String> {
    let (src, full_rel) = if lang == "zh" {
        (docs.join("README.md"), "README.md".to_string())
    } else {
        (
            docs.join("en").join("README.md"),
            "en/README.md".to_string(),
        )
    };
    let raw = read_text_checked(&src, &full_rel)?;
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let (_, body) = split_front_matter(raw);
    // 标题必须在 transform 之前取：transform 会给标题加显式 {#锚点}，
    // 之后再取会把锚点带进 <title> 与 OG 标题。
    let title = if let Some(title) = first_h1(body) {
        title
    } else {
        let fallback = build.home_fallback_title(lang);
        if fallback.is_empty() {
            return Err(format!(
                "{full_rel} 缺 H1，且 site.toml [build].home_fallback_title 未配置 {lang} 文标题"
            ));
        }
        fallback
    };
    let mut ids = HashMap::new();
    let mut upstream = UpstreamAnchors::default();
    let (body, _counts) = transform(body, &full_rel, docs, &mut ids, &mut upstream, pages);
    let mut s = String::new();
    s.push_str("+++\n");
    let _ = writeln!(s, "title = {}", toml_string(&title));
    s.push_str("template = \"index.html\"\n");
    s.push_str("sort_by = \"none\"\n");
    if lang == "zh" {
        s.push_str("aliases = [\"/zh/\"]\n");
    }
    let _ = git_times;
    let _ = write!(
        s,
        "\n[extra]\nlang = {}\nsource = {}\n",
        toml_string(lang),
        toml_string(&full_rel)
    );
    s.push_str("+++\n\n");
    s.push_str(&body);
    if !body.ends_with('\n') {
        s.push('\n');
    }
    let dest = out.join(if lang == "zh" {
        "_index.md"
    } else {
        "_index.en.md"
    });
    fs::write(dest, s).map_err(|e| e.to_string())
}

/// 站内页面 URL（带/不带尾斜杠）→ 暂存内容文件路径（`a/foo.md` / `a/foo.en.md`）。
type PageMap = HashMap<String, String>;

/// 扫描 docs/{zh,en} 建立页面 URL 映射：站内链接据此改写为 `@/<staged>.md`。
///
/// 只收页面与分区（`README.md` → `_index.md`）；`SUMMARY*.md` 与语言根 README 跳过
/// （根 README 是首页 `/`，保留绝对链接不进反链）。`assets/` 不参与。
fn build_page_map(docs: &Path) -> Result<PageMap, String> {
    let mut map = PageMap::new();
    for lang in ["zh", "en"] {
        let root = docs.join(lang);
        if root.is_dir() {
            collect_page_urls(&root, &root, lang, &mut map)?;
        }
    }
    Ok(map)
}

fn collect_page_urls(dir: &Path, root: &Path, lang: &str, map: &mut PageMap) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if entry.file_name() == "assets" {
                continue;
            }
            collect_page_urls(&path, root, lang, map)?;
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.starts_with("SUMMARY") {
            continue;
        }
        if dir == root && (name == "README.md" || name == "index.md") {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let (staged_rel, _) = staged_name(rel, lang);
        let staged = staged_rel.to_string_lossy().replace('\\', "/");
        let Some(url) = url_for(&format!("{lang}/{rel_str}")) else {
            continue;
        };
        map.insert(url.clone(), staged.clone());
        if let Some(trimmed) = url.strip_suffix('/')
            && !trimmed.is_empty()
        {
            map.entry(trimmed.to_string())
                .or_insert_with(|| staged.clone());
        }
    }
    Ok(())
}

/// 把站内页面 URL（`/en/a/foo/`、`/a/foo/#sec` 或解析后的相对链接 URL）映射为
/// Zola `@/` 目标；非页面路径（资源、外部链接、锚点、未收录 URL）返回 `None`。
fn map_anchor_target(target: &str, pages: &PageMap) -> Option<String> {
    let (path_part, anchor) = match target.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor)),
        None => (target, None),
    };
    if !path_part.starts_with('/') || path_part.starts_with("//") {
        return None;
    }
    let staged = pages.get(path_part)?;
    let mut out = format!("@/{staged}");
    if let Some(anchor) = anchor {
        out.push('#');
        out.push_str(anchor);
    }
    Some(out)
}

/// 递归收集 `out` 下的全部 `.md` 暂存文件（按路径排序，供锚点后处理使用）。
fn collect_staged_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            collect_staged_md_files(&path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("md") {
            out.push(path);
        }
    }
    Ok(())
}

/// 收集每个暂存文件可用的锚点集合（与 Zola 校验口径的保守近似）：
/// - 标题行显式 `{#id}`（构建器给所有 Markdown 标题都加）；
/// - 原始 HTML 的 `id`/`name` 属性（只认空白边界后的 ` id=`/` name=`，跳过 `data-id=`/`filename=` 等），
///   且分区文件（`_index*.md`）按 Zola `section.has_anchor` 只收标题锚点；
/// - 围栏代码块与行内代码中的内容不采集（避免代码示例里的 `{#id}` 误当锚点）。
fn collect_anchor_sets(out: &Path) -> Result<HashMap<String, HashSet<String>>, String> {
    let mut files = Vec::new();
    collect_staged_md_files(out, &mut files)?;
    let mut sets = HashMap::with_capacity(files.len());
    for file in files {
        let rel = file
            .strip_prefix(out)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let mut heading_ids = HashSet::new();
        let mut html_ids = HashSet::new();
        let mut in_fence = false;
        let mut fence_marker = String::new();
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let marker = &trimmed[..3];
                if !in_fence {
                    in_fence = true;
                    fence_marker = marker.to_string();
                } else if marker == fence_marker {
                    in_fence = false;
                }
                continue;
            }
            if in_fence {
                continue;
            }
            // 去掉行内代码段（反引号成对），避免代码里的 `{#id}` 或 `id="x"` 误判。
            let content: String = line
                .split('`')
                .enumerate()
                .filter(|(idx, _)| idx % 2 == 0)
                .map(|(_, segment)| segment)
                .collect::<String>();
            if trimmed.starts_with('#')
                && let Some(pos) = content.find("{#")
                && let Some(start) = pos.checked_add(2)
                && let Some(rest) = content.get(start..)
                && let Some(end) = rest.find('}')
                && end > 0
                && let Some(id) = content.get(start..start.saturating_add(end))
            {
                heading_ids.insert(id.to_string());
            }
            for (attr, quote) in [
                (" id=\"", '"'),
                (" id='", '\''),
                (" name=\"", '"'),
                (" name='", '\''),
            ] {
                let mut rest = content.as_str();
                while let Some(pos) = rest.find(attr) {
                    rest = &rest[pos.saturating_add(attr.len())..];
                    if let Some(end) = rest.find(quote) {
                        if end > 0 {
                            html_ids.insert(rest[..end].to_string());
                        }
                        rest = &rest[end.saturating_add(1)..];
                    } else {
                        break;
                    }
                }
            }
        }
        let is_section = file
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("_index"));
        let mut anchors = heading_ids;
        if !is_section {
            anchors.extend(html_ids);
        }
        sets.insert(rel, anchors);
    }
    Ok(sets)
}

/// 暂存文件相对路径 → 站点 URL（与 `url_for` 对页面/分区的输出一致）。
fn staged_url(staged: &str) -> Option<String> {
    let (english, rest) = if let Some(base) = staged.strip_suffix(".en.md") {
        (true, base)
    } else {
        let base = staged.strip_suffix(".md")?;
        (false, base)
    };
    let (dir, stem) = match rest.rsplit_once('/') {
        Some((dir, stem)) => (dir, stem),
        None => ("", rest),
    };
    let mut url = String::from("/");
    if english {
        url.push_str("en/");
    }
    if !dir.is_empty() {
        for part in dir.split('/') {
            if !part.is_empty() {
                url.push_str(&slug_component(part));
                url.push('/');
            }
        }
    }
    if stem != "_index" && stem != "index" {
        url.push_str(stem);
        url.push('/');
    }
    Some(url)
}

/// 是否允许该页面作为 `@/` 反链来源：站点级导航/目录页（隐藏的 SUMMARY 与分类目录
/// `mu-lu-s.md`）不算“引用条目”，把它们改写成 `@/` 会让近 1,900 个词条都冒出
/// “被以下条目引用：SEP 原版中文目录 / 分类目录”，并挤占 `backlinks_limit` 名额。
fn is_backlink_source(lang: &str, rel_str: &str, is_summary: bool) -> bool {
    !(is_summary || (lang == "zh" && rel_str == "mu-lu-s.md"))
}

/// 把 `](@/<target>.md#anchor)` 里目标页不存在的锚点回退为站内 URL（保留旧行为）。
/// 返回回退条数；围栏代码块与行内代码内不改。
fn rewrite_anchor_links_in_text(
    text: &str,
    anchors: &HashMap<String, HashSet<String>>,
) -> (String, usize) {
    if !text.contains("@/") {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut fallbacks = 0usize;
    let mut in_fence = false;
    let mut fence_marker = String::new();
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            if !in_fence {
                in_fence = true;
                fence_marker = marker.to_string();
            } else if marker == fence_marker {
                in_fence = false;
            }
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        // 行内代码段不处理；仅偶数段（反引号外）参与改写。
        let mut replaced = String::with_capacity(line.len());
        for (idx, segment) in line.split('`').enumerate() {
            if idx > 0 {
                replaced.push('`');
            }
            if idx % 2 == 0 {
                let (rewritten, count) = rewrite_inline_anchor_targets(segment, anchors);
                replaced.push_str(&rewritten);
                fallbacks = fallbacks.saturating_add(count);
            } else {
                replaced.push_str(segment);
            }
        }
        // 参考式定义 `[id]: @/target.md#anchor`（脚注 `[^id]:` 跳过）。
        let (rewritten, count) = rewrite_reference_anchor_line(&replaced, anchors);
        fallbacks = fallbacks.saturating_add(count);
        out.push_str(&rewritten);
    }
    (out, fallbacks)
}

fn rewrite_inline_anchor_targets(
    segment: &str,
    anchors: &HashMap<String, HashSet<String>>,
) -> (String, usize) {
    if !segment.contains("](@/") {
        return (segment.to_string(), 0);
    }
    let mut replaced = String::with_capacity(segment.len());
    let mut fallbacks = 0usize;
    let mut rest = segment;
    while let Some(pos) = rest.find("](@/") {
        replaced.push_str(&rest[..pos.saturating_add(2)]);
        let after = &rest[pos.saturating_add(4)..];
        let Some(close) = after.find(')') else {
            replaced.push_str("](@/");
            replaced.push_str(after);
            rest = "";
            break;
        };
        let target = &after[..close];
        let (token, tail) = match target.find(char::is_whitespace) {
            Some(index) => (&target[..index], &target[index..]),
            None => (target, ""),
        };
        let (path_part, anchor) = match token.split_once('#') {
            Some((path, anchor)) => (path, Some(anchor)),
            None => (token, None),
        };
        let valid = match anchor {
            None => true,
            Some(anchor) => anchors
                .get(path_part)
                .is_some_and(|set| set.contains(anchor)),
        };
        if valid {
            replaced.push_str("@/");
            replaced.push_str(target);
        } else if let Some(url) = staged_url(path_part) {
            replaced.push_str(&url);
            if let Some(anchor) = anchor {
                replaced.push('#');
                replaced.push_str(anchor);
            }
            replaced.push_str(tail);
            fallbacks = fallbacks.saturating_add(1);
        } else {
            replaced.push_str(target);
        }
        replaced.push(')');
        rest = &after[close.saturating_add(1)..];
    }
    replaced.push_str(rest);
    (replaced, fallbacks)
}

/// 参考式定义 `[id]: @/target.md#anchor`：锚点不存在时改为站内 URL；脚注定义跳过。
fn rewrite_reference_anchor_line(
    line: &str,
    anchors: &HashMap<String, HashSet<String>>,
) -> (String, usize) {
    let trimmed_start = line.len().saturating_sub(line.trim_start().len());
    let body = &line[trimmed_start..];
    if !body.starts_with('[') {
        return (line.to_string(), 0);
    }
    let Some(close) = body.find("]:") else {
        return (line.to_string(), 0);
    };
    let label = &body[1..close];
    if label.is_empty() || label.contains(']') || label.starts_with('^') {
        return (line.to_string(), 0);
    }
    let after_idx = close.saturating_add(2);
    let after = &body[after_idx..];
    let ws = after.len().saturating_sub(after.trim_start().len());
    let rest = &after[ws..];
    let Some(after_at) = rest.strip_prefix("@/") else {
        return (line.to_string(), 0);
    };
    let token_end = after_at.find(char::is_whitespace).unwrap_or(after_at.len());
    let token = &after_at[..token_end];
    let tail = &after_at[token_end..];
    let Some((path_part, anchor)) = token.split_once('#') else {
        return (line.to_string(), 0);
    };
    if anchors
        .get(path_part)
        .is_some_and(|set| set.contains(anchor))
    {
        return (line.to_string(), 0);
    }
    let Some(url) = staged_url(path_part) else {
        return (line.to_string(), 0);
    };
    let prefix_len = trimmed_start.saturating_add(after_idx).saturating_add(ws);
    let rewritten = format!("{}{}#{}{}", &line[..prefix_len], url, anchor, tail);
    (rewritten, 1)
}

fn sanitize_anchor_links(out: &Path) -> Result<usize, String> {
    let anchors = collect_anchor_sets(out)?;
    let mut files = Vec::new();
    collect_staged_md_files(out, &mut files)?;
    let mut fallbacks = 0usize;
    for file in files {
        let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let (rewritten, count) = rewrite_anchor_links_in_text(&text, &anchors);
        if count > 0 {
            fs::write(&file, rewritten).map_err(|e| e.to_string())?;
            fallbacks = fallbacks.saturating_add(count);
        }
    }
    Ok(fallbacks)
}

fn staged_name(rel: &Path, lang: &str) -> (PathBuf, bool) {
    let name = rel.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let is_readme = name == "README.md" || name == "index.md";
    let parent = rel.parent().unwrap_or(Path::new(""));
    let file = if is_readme {
        PathBuf::from("_index.md")
    } else {
        let stem = rel
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("untitled");
        PathBuf::from(format!("{}.md", slug_component(stem)))
    };
    let file = if lang == "en" {
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("_index");
        PathBuf::from(format!("{stem}.en.md"))
    } else {
        file
    };
    (parent.join(file), is_readme)
}

#[allow(
    clippy::too_many_arguments,
    reason = "站点构建上下文参数较多，打包结构体需同步改动大量私有调用点"
)]
fn stage_lang(
    docs: &Path,
    out: &Path,
    lang: &str,
    summary: &Summary,
    versions: &HashMap<String, Version>,
    git_times: &HashMap<String, String>,
    dirs: &mut BTreeSet<(String, String)>,
    index_dirs: &mut BTreeSet<(String, String)>,
    stats: &mut Stats,
    build: &BuildConfig,
    authors: &mut AuthorIndex,
    pages: &PageMap,
) -> Result<(), String> {
    let root = docs.join(lang);
    if !root.is_dir() {
        return Ok(());
    }
    walk_dir(
        &root, &root, docs, out, lang, summary, versions, git_times, dirs, index_dirs, stats,
        build, authors, pages,
    )
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "递归遍历需携带全部构建上下文，且写 front matter 的各字段顺序不可打乱"
)]
fn walk_dir(
    dir: &Path,
    root: &Path,
    docs: &Path,
    out: &Path,
    lang: &str,
    summary: &Summary,
    versions: &HashMap<String, Version>,
    git_times: &HashMap<String, String>,
    dirs: &mut BTreeSet<(String, String)>,
    index_dirs: &mut BTreeSet<(String, String)>,
    stats: &mut Stats,
    build: &BuildConfig,
    authors: &mut AuthorIndex,
    pages: &PageMap,
) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);

    for entry in entries {
        let path = entry.path();
        let entry_name = entry.file_name().to_string_lossy().to_string();
        // 反斜杠在 Linux 上是合法文件名字符，但会被下方 replace('\\', "/") 变成
        // 路径分隔符，使 `..\..\x` 以普通目录名绕过 contains("..") 检查；控制字符
        // 则可能污染 front matter。两者都拒绝。
        if entry_name.contains('\\') || entry_name.chars().any(char::is_control) {
            return Err(format!(
                "{}: 文件名含反斜杠或控制字符，拒绝处理（跨平台路径歧义）",
                path.display()
            ));
        }
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            return Err(format!("{} 是符号链接，拒绝处理", path.display()));
        }
        if ft.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "assets" {
                continue;
            }
            walk_dir(
                &path, root, docs, out, lang, summary, versions, git_times, dirs, index_dirs,
                stats, build, authors, pages,
            )?;
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let rel = match path.strip_prefix(root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let is_summary = name == "SUMMARY.md" && lang == "zh";
        if name.starts_with("SUMMARY") && !is_summary {
            continue;
        }
        // 语言根目录的 README 由 write_homepage 统一处理，避免重复覆盖 _index；根 index.md 同理跳过
        if dir == root && (name == "README.md" || name == "index.md") {
            continue;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let full_rel = format!("{lang}/{rel_str}");
        let dir_rel = rel
            .parent()
            .map_or_default(|p| p.to_string_lossy().replace('\\', "/"));

        let (staged_rel, is_readme) = staged_name(&rel, lang);
        if is_readme {
            index_dirs.insert((dir_rel.clone(), lang.to_string()));
        } else if !dir_rel.is_empty() {
            dirs.insert((dir_rel.clone(), lang.to_string()));
        }

        let raw = read_text_checked(&path, &full_rel)?;
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        stats.bytes_in = stats
            .bytes_in
            .saturating_add(u64::try_from(raw.len()).unwrap_or(u64::MAX));
        let (fm_title, body) = split_front_matter(raw);
        // 骨架判定必须看剥 H1 之前的原始正文（见 body_is_stub 的注释）。
        let original_body = body;

        let summary_title = summary.title.get(&normalize_path(&full_rel)).cloned();
        let raw_title = fm_title
            .filter(|t| !t.trim().is_empty())
            .or_else(|| summary_title.clone())
            .unwrap_or_else(|| first_h1(body).unwrap_or_else(|| stem(&path)));
        let title = if is_summary {
            let configured = build.summary_title(lang);
            if configured.is_empty() {
                raw_title.clone()
            } else {
                configured
            }
        } else {
            localize_title(&clean_title(&raw_title), lang, build)
        };

        let weight = summary.weight.get(&normalize_path(&full_rel)).copied();
        let ver = versions.get(&normalize_path(&full_rel)).cloned();
        let updated = git_times.get(&normalize_path(&full_rel)).cloned();

        let mut ids = HashMap::new();
        // en 页继承上游 SEP 的标题 id：`en/<letter>/<slug>.md` 对应
        // `html/<slug>/index.html`，补充件 `<slug>.<base>.md` 对应 `<base>.html`。
        // zh 页不继承（中文标题另有体例，且正文锚点由自身标题生成）。
        let mut upstream = if lang == "en" && !is_readme {
            let file = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let stem_name = file.strip_suffix(".md").unwrap_or(file);
            let (slug, base) = match stem_name.split_once('.') {
                Some((s, b)) => (s, b),
                None => (stem_name, "index"),
            };
            upstream_anchors(docs, slug, base)
        } else {
            UpstreamAnchors::default()
        };
        let body = strip_leading_h1(body, &raw_title);
        let stub = !is_readme && body_is_stub(original_body);
        let entry_authors: &[String] = ver.as_ref().map_or(&[], |v| v.authors.as_slice());
        let body = strip_leading_meta(body, entry_authors, lang);
        let body = clean_annotated_headings(body, lang);
        let body = transform_references(&body, lang, build);
        let (body_out, counts) = {
            let empty_pages = PageMap::new();
            let link_pages = if is_backlink_source(lang, &rel_str, is_summary) {
                pages
            } else {
                &empty_pages
            };
            transform(&body, &full_rel, docs, &mut ids, &mut upstream, link_pages)
        };

        // 作者索引（T-15）：只收 zh 词条页（非 README），作者取自 extra.authors。
        if lang == "zh"
            && !is_readme
            && !entry_authors.is_empty()
            && let Some(url) = url_for(&format!("{lang}/{rel_str}"))
        {
            for author in entry_authors {
                authors.record(author, &title, &url);
            }
        }
        let sort_by = if lang == "zh" { "weight" } else { "title" };
        // Feed 日期（specs/086 T-13）：优先实质修订日，其次首次发布日；只有非骨架词条
        // 才写 `date`（Zola 只把有 date 的页面放进 feed）。`include_in_feeds = false`
        // 显式排除骨架词条、目录页与无版本元数据的辅助页。
        let feed_date = if stub {
            None
        } else {
            ver.as_ref().and_then(|v| {
                let revised = iso_date(&v.substantive_revision);
                if revised.is_empty() {
                    let published = iso_date(&v.first_published);
                    if published.is_empty() {
                        None
                    } else {
                        Some(published)
                    }
                } else {
                    Some(revised)
                }
            })
        };
        let mut s = String::with_capacity(body_out.len().saturating_add(420));
        s.push_str("+++\n");
        let _ = writeln!(s, "title = {}", toml_string(&title));
        if is_summary {
            // 原生 hidden（T-10 双读）：SUMMARY 目录页不进分区列表／侧栏／sitemap／search。
            s.push_str("hidden = true\n");
        }
        if is_readme {
            let _ = writeln!(s, "template = \"section.html\"\nsort_by = \"{sort_by}\"");
            // 卷首页各自产出 Atom feed（T-13）；全站条数由 zola.toml 的 feed_limit 限流。
            s.push_str("generate_feeds = true\n");
            if lang == "zh" && !dir_rel.is_empty() {
                s.push_str(&zh_dir_alias_line(&dir_rel).map_err(|e| format!("{full_rel}: {e}"))?);
            }
        } else {
            s.push_str("template = \"page.html\"\n");
            if let Some(p) = url_for(&format!("{lang}/{rel_str}")) {
                let p = p.trim_matches('/').to_string();
                let _ = writeln!(s, "path = {}", toml_string(&p));
            }
            if lang == "zh" {
                let w = weight.unwrap_or(1_000_000);
                let _ = writeln!(s, "weight = {w}");
                if let Some(p) = url_for(&format!("{lang}/{rel_str}")) {
                    let alias = format!("/zh{p}");
                    let _ = writeln!(s, "aliases = [{}]", toml_string(&alias));
                }
            }
        }
        if !is_readme {
            if let Some(d) = &feed_date {
                let _ = writeln!(s, "date = {d}");
            }
            if is_summary || stub || ver.is_none() {
                s.push_str("include_in_feeds = false\n");
            }
        }
        if !is_readme && let Some(t) = &updated {
            let _ = writeln!(s, "updated = {}", toml_string(t));
            stats.updated = stats.updated.saturating_add(1);
        }
        s.push_str("\n[extra]\n");
        let _ = writeln!(s, "lang = {}", toml_string(lang));
        let _ = writeln!(s, "source = {}", toml_string(&full_rel));
        // 登记表类页面（人名表／术语表／作者列表）用宽版布局（layout = "wide"）：
        // 不显示左侧目录（2026-12-27 裁定 2.4：它们没有章节结构，侧栏只占宽度、
        // 不给导航），正文列与首页同宽 80vw（2026-12-29 裁定）；`sidebar = false`
        // 保留作为旧主题的兼容回退（旧主题不认 wide 时会忽略它并仍关侧栏）。
        // 判定用去掉 `.md` 的路径（如 `shu-yu-biao`）而不是标题，标题会随译法
        // 变动，页面身份不该跟着变。
        if lang == "zh" {
            let page_key = rel_str.strip_suffix(".md").unwrap_or(&rel_str);
            if WIDE_PAGES.contains(&page_key) {
                s.push_str("layout = \"wide\"\n");
                s.push_str("sidebar = false\n");
            }
        }
        // 占位骨架：按内容仓 `rules/01` 的约定，未翻译词条只有一行 H1（连空行都没有）。
        // 这类页面在站上对读者是空的，且会让 1800+ 条薄页进入 sitemap；主题据 `stub`
        // 输出 `noindex, follow`（head.html），保留链接传递但不索引。
        if !is_readme && stub {
            s.push_str("stub = true\n");
        }
        if let Some(v) = &ver {
            if !v.authors.is_empty() {
                let list = v
                    .authors
                    .iter()
                    .map(|a| toml_string(&display_author(a)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = writeln!(s, "authors = [{list}]");
            }
            if !v.source_url.is_empty() || !v.sha256.is_empty() {
                s.push_str("\n[extra.version]\n");
                let _ = writeln!(s, "source_url = {}", toml_string(&v.source_url));
                // edition 是版本名（Winter 2025），不是日期，只做展示本地化。
                let _ = writeln!(
                    s,
                    "edition = {}",
                    toml_string(&localize_date(&v.edition, lang, build))
                );
                // 日期双写：展示文本（本地化）＋ 机器字段（ISO 8601）。
                // 主题的 JSON-LD 与 citation meta 只读 `*_iso`（见 presets/sep-cn/page-meta.html）。
                let _ = writeln!(
                    s,
                    "first_published = {}",
                    toml_string(&localize_date(&v.first_published, lang, build))
                );
                if !iso_date(&v.first_published).is_empty() {
                    let _ = writeln!(
                        s,
                        "first_published_iso = {}",
                        toml_string(&iso_date(&v.first_published))
                    );
                }
                let _ = writeln!(
                    s,
                    "substantive_revision = {}",
                    toml_string(&localize_date(&v.substantive_revision, lang, build))
                );
                if !iso_date(&v.substantive_revision).is_empty() {
                    let _ = writeln!(
                        s,
                        "substantive_revision_iso = {}",
                        toml_string(&iso_date(&v.substantive_revision))
                    );
                }
                let _ = writeln!(s, "sha256 = {}", toml_string(&v.sha256));
            }
        }
        s.push_str("+++\n\n");
        s.push_str(&body_out);
        if !body_out.ends_with('\n') {
            s.push('\n');
        }

        let dest = out.join(&staged_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, s).map_err(|e| format!("{full_rel}: {e}"))?;
        if !is_readme {
            stats.pages = stats.pages.saturating_add(1);
        }
        stats.md_links = stats.md_links.saturating_add(counts.md_links);
        stats.rewritten = stats.rewritten.saturating_add(counts.rewritten);
        stats.unresolved = stats.unresolved.saturating_add(counts.unresolved);
        stats.sup = stats.sup.saturating_add(counts.sup);
        stats.sub = stats.sub.saturating_add(counts.sub);
        stats.ids = stats.ids.saturating_add(counts.ids);
    }
    Ok(())
}

/// 生成逐卷 TOC（SUMMARY 顺序与分类目录两套）。
///
/// 输入是刚写出的 content/，所以页面集合与产物一致；未列入任一目录的页面
/// 由 toc.rs 收进卷末「未列入目录的页面」分组，不会从侧栏消失。
fn write_toc_files(docs: &Path, out: &Path, static_dir: &Path) -> Result<(), String> {
    let summary_path = docs.join("zh").join("SUMMARY.md");
    let summary_markdown = read_text_checked(&summary_path, "SUMMARY").ok();
    let catalog_path = docs.join("zh").join("mu-lu-s.md");
    let catalog_markdown = read_text_checked(&catalog_path, "mu-lu-s").unwrap_or_default();
    let mut aliases = toc::AliasIndex::from_catalog(&docs.join("baseline").join("catalog.json"))?;
    // 逐条裁定表（200 条 see→slug）：catalog 与页面标题都判不出的历史别名。
    let rulings = aliases.load_rulings(&docs.join("baseline").join("alias-rulings.json"))?;
    println!("alias_rulings={rulings}");

    let (zh, zh_roots) = toc_build::collect_pages(out, "zh")?;
    toc_build::write_all(
        toc_build::TocDirs {
            content: out,
            data: static_dir,
        },
        "zh",
        &zh,
        &zh_roots,
        summary_markdown.as_deref(),
        &catalog_markdown,
        &aliases,
    )?;
    // 分类目录页跨全部卷，按卷目录没有它的位置：按正文 H1 分类生成它自己的
    // per-doc 目录（锚点直达页内各分类）。读 Markdown 在 content/，写数据在 static/。
    toc_build::write_catalog_page_toc(out, static_dir, "zh", "mu-lu-s")?;
    let (en, en_roots) = toc_build::collect_pages(out, "en")?;
    toc_build::write_all(
        toc_build::TocDirs {
            content: out,
            data: static_dir,
        },
        "en",
        &en,
        &en_roots,
        summary_markdown.as_deref(),
        &catalog_markdown,
        &aliases,
    )?;
    Ok(())
}

fn write_sections(
    out: &Path,
    dirs: &BTreeSet<(String, String)>,
    index_dirs: &BTreeSet<(String, String)>,
    summary: &Summary,
) -> Result<(), String> {
    for (dir, lang) in dirs {
        if index_dirs.contains(&(dir.clone(), lang.clone())) {
            continue;
        }
        let last = dir.rsplit('/').next().unwrap_or(dir);
        let Some(dir_path) = safe_output_dir(dir) else {
            return Err(format!("不安全的 section 目录: {dir}"));
        };
        let mut title = last.to_string();
        if last.len() == 1 && last.chars().all(|c| c.is_ascii_alphabetic()) {
            title = last.to_uppercase();
        } else if let Some(g) = summary.group_title.get(last) {
            title.clone_from(g);
        }
        let sort_by = if lang == "zh" { "weight" } else { "title" };
        let file = if lang == "zh" {
            "_index.md"
        } else {
            "_index.en.md"
        };
        // 合成卷分区同样产出 Atom feed（T-13）：没有 README 的字母卷目录由这里补 _index。
        let mut body = format!(
            "+++\ntitle = {}\ntemplate = \"section.html\"\nsort_by = \"{sort_by}\"\ngenerate_feeds = true\n",
            toml_string(&title)
        );
        if lang == "zh" {
            let alias = format!("/zh/{dir}/");
            let _ = writeln!(body, "aliases = [{}]", toml_string(&alias));
        }
        body.push_str("+++\n");
        let dest = out.join(&dir_path).join(file);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, body).map_err(|e| e.to_string())?;
    }
    Ok(())
}

const PUBLIC_ALLOWLIST: &[&str] = &["favicon.ico", "logo.svg", "og-cover.png"];
/// `docs/public/` 下允许的目录：SEP 词条引用的符号图（`../../symbols/…`）。
/// 中文页在根深度解析到 `/symbols/`，英文页在 `/en/<letter>/<slug>/` 解析到
/// `/en/symbols/`，因此同一份目录复制到两处。
const PUBLIC_DIRS: &[&str] = &["symbols"];

/// 用宽版布局的登记表页（相对 `zh/` 的无扩展名路径）。
///
/// 这三页的共同点：**没有章节结构**，正文是几千行两列／六列的登记表。
/// 侧栏那一列（原版目录的 A–Z 分组、分类目录的哲学分类）对它们毫无导航价值，
/// 只占掉 17rem 宽度；关掉之后表格能拿到完整版心（2026-12-27 裁定 2.4）。
/// 2026-12-29 追加：三页再加 `layout = "wide"`，正文列与首页同宽 80vw、无右栏
/// 大纲（同上文「登记表没有章节结构」；窄列 43rem 会把六列表格挤成逐字换行）。
/// 判定用路径而非标题：标题随译法变，页面身份不该跟着变。
const WIDE_PAGES: &[&str] = &["ren-ming-biao", "shu-yu-biao"];

fn copy_public(docs: &Path, static_dir: &Path) -> Result<(), String> {
    let public = docs.join("public");
    if !dir_if_present(&public, "docs/public")? {
        return Ok(());
    }
    fs::create_dir_all(static_dir).map_err(|e| e.to_string())?;
    let mut entries: Vec<_> = fs::read_dir(&public)
        .map_err(|e| format!("读 {} 失败: {e}", public.display()))?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            return Err(format!("{} 是符号链接，拒绝处理", path.display()));
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if ft.is_dir() && PUBLIC_DIRS.contains(&name.as_str()) {
            for dest in [static_dir.join(&name), static_dir.join("en").join(&name)] {
                fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                copy_dir(&path, &dest)?;
            }
            continue;
        }
        if !PUBLIC_ALLOWLIST.contains(&name.as_str()) {
            return Err(format!(
                "docs/public/{name} 不在允许清单（{} / 目录 {}）内；站点静态命名空间只允许站点图标、分享图与符号图",
                PUBLIC_ALLOWLIST.join(", "),
                PUBLIC_DIRS.join(", ")
            ));
        }
        if !ft.is_file() {
            return Err(format!("docs/public/{name} 不是普通文件"));
        }
        let dest = static_dir.join(&name);
        if fs::hard_link(&path, &dest).is_err() {
            fs::copy(&path, &dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn copy_assets(docs: &Path, static_dir: &Path) -> Result<(), String> {
    // 站点自有静态物只允许白名单，避免书稿仓覆盖主题的 js/css/fonts/mathjax。
    copy_public(docs, static_dir)?;
    // 共享图片：仓库根 assets → /assets/...
    let shared = docs.join("assets");
    if dir_if_present(&shared, "docs/assets")? {
        let dst = static_dir.join("assets");
        fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
        copy_dir(&shared, &dst)?;
    }
    // 词条图片：zh → /assets/...，en → /en/assets/...
    for lang in ["zh", "en"] {
        let src = docs.join(lang).join("assets");
        if dir_if_present(&src, &format!("docs/{lang}/assets"))? {
            let dst = if lang == "zh" {
                static_dir.join("assets")
            } else {
                static_dir.join("en").join("assets")
            };
            fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
            copy_dir(&src, &dst)?;
        }
    }
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(src)
        .map_err(|e| e.to_string())?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let s = entry.path();
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.contains('\\') || name_text.chars().any(char::is_control) {
            return Err(format!(
                "{}: 文件名含反斜杠或控制字符，拒绝处理",
                s.display()
            ));
        }
        let d = dst.join(&name);
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            return Err(format!("{} 是符号链接，拒绝处理", s.display()));
        }
        if ft.is_dir() {
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            copy_dir(&s, &d)?;
        } else {
            // 硬链接失败则复制
            if fs::hard_link(&s, &d).is_err() {
                fs::copy(&s, &d).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn split_front_matter(raw: &str) -> (Option<String>, &str) {
    if !raw.starts_with("---") {
        return (None, raw);
    }
    if let Some(pos) = raw[3..].find("\n---") {
        let fm_end = pos.saturating_add(3);
        let fm = &raw[3..fm_end];
        let after = &raw[fm_end.saturating_add(4)..];
        let after = after.strip_prefix('\n').unwrap_or(after);
        let title = fm.lines().find_map(|line| {
            let line = line.trim();
            line.strip_prefix("title:")
                .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string())
        });
        (title, after)
    } else {
        (None, raw)
    }
}

/// 去掉标题末尾的作者括注（ASCII 括号），如 "溯因 Abduction (Igor Douven)"。
/// 全角括号保留：它标记 supplement 页面类型（如 "…（supplement）"）。
/// 末尾全角括注本地化：`（supplement）` → zh `（补充材料）` / en `(Supplement)`。
fn localize_title(title: &str, lang: &str, build: &BuildConfig) -> String {
    if !title.ends_with('）') {
        return title.to_string();
    }
    let Some(open) = title.rfind('（') else {
        return title.to_string();
    };
    let inner =
        &title[open.saturating_add('（'.len_utf8())..title.len().saturating_sub('）'.len_utf8())];
    if !inner.trim().eq_ignore_ascii_case("supplement") {
        return title.to_string();
    }
    let suffix = build.supplument_suffix(lang);
    if suffix.is_empty() {
        return title.to_string();
    }
    let head = &title[..open];
    format!("{head}{suffix}")
}

fn clean_title(title: &str) -> String {
    let t = title.trim();
    if !t.ends_with(')') {
        return t.to_string();
    }
    let Some(open) = t.rfind('(') else {
        return t.to_string();
    };
    let before = t[..open].trim_end();
    let inner = &t[open.saturating_add(1)..t.len().saturating_sub(1)];
    let authorish = inner.contains('、') || inner.contains(", ");
    if before.is_empty() || inner.contains('(') || (!authorish && inner.len() > 120) {
        return t.to_string();
    }
    if inner.contains('。') || inner.contains('？') || inner.contains('！') || inner.contains('；')
    {
        return t.to_string();
    }
    before.to_string()
}

fn first_h1(body: &str) -> Option<String> {
    body.lines().find_map(|line| {
        line.strip_prefix("# ")
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
    })
}

/// 是否为「仅标题骨架」：除首个 H1 外没有任何正文行。
///
/// 内容仓 `rules/01` 规定未翻译词条就是只有一行 H1 的骨架（`zh/a/abduction.md`
/// 全文 33 字节）。这类页面在站上对读者是空的；主题据 `[extra].stub` 输出
/// `noindex, follow`，保留链接传递但不让 1800+ 条薄页进入索引。
///
/// 判据只看**原始正文**（剥 H1 与元信息之前）的实质行数：恰好一行 H1 即骨架。
/// 比按文件大小猜更稳（一份完整词条也可能很短），也不会被转换阶段补出的锚点或
/// 实体误导——那一步发生在剥 H1 之后。
fn body_is_stub(body: &str) -> bool {
    let mut substantive = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("<!--") && line.ends_with("-->") {
            continue;
        }
        substantive.push(line);
    }
    substantive.len() == 1
        && substantive
            .first()
            .is_some_and(|line| line.starts_with("# "))
}

/// 标题比较键：去掉显式锚点 `{#id}` 与反斜杠转义。
///
/// SUMMARY 的标题会把方括号写成 `\[`，正文 H1 写的是 `[`；不归一化就会把
/// 同一标题判成两回事。反斜杠在标题里没有语义，统一剥掉。
fn comparable_heading(text: &str) -> String {
    let mut text = text.trim();
    if text.ends_with('}')
        && let Some(pos) = text.rfind("{#")
    {
        text = text[..pos].trim_end();
    }
    text.chars().filter(|c| *c != '\\').collect()
}

/// 去掉与页面标题重复的正文首个一级标题。题名由 front matter 与题区统一渲染，
/// 正文 H1 只重复标题并污染 Pagefind 摘要；首页 H1 走 `write_homepage，不经过这里`。
///
/// 只在首个 H1 **就是页面标题**时剥除。标题来自 SUMMARY 而正文首个 H1 是真实
/// 章节时（分类目录页：标题“分类目录”，正文 `# 前言`）必须保留，否则丢章节
/// 标题与它的页内锚点。
fn strip_leading_h1<'a>(body: &'a str, title: &str) -> &'a str {
    let expected = comparable_heading(title);
    if expected.is_empty() {
        return body;
    }
    let mut offset = 0usize;
    for line in body.split_inclusive('\n') {
        if line.trim().is_empty() {
            offset = offset.saturating_add(line.len());
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ")
            && comparable_heading(rest) == expected
        {
            return &body[offset.saturating_add(line.len())..];
        }
        break;
    }
    body
}

/// 去掉正文开头重复的版本行与作者行：题区已按 baseline 统一渲染，正文再留一份
/// 会让英文页出现两条“首发/修订”，并带粗体或斜体。只处理开头连续行，最多 3 行；
/// 匹配不到就原样返回。英文补充材料页的转换说明块也一并去掉。
fn strip_leading_meta<'a>(body: &'a str, authors: &[String], lang: &str) -> &'a str {
    let author_line = if authors.is_empty() {
        None
    } else {
        Some(format!("*{}*", authors.join(", ")))
    };
    let mut offset = 0usize;
    let mut removed = 0usize;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            offset = offset.saturating_add(line.len());
            continue;
        }
        if removed >= 3 {
            break;
        }
        // 中文首发行有两种形态：引用块 `> *首次发表于…*` 与裸斜体 `*首次发表于…*`
        // （habermas 属后者，此前漏剥，正文与题区重复）。
        let is_pubinfo = (trimmed.starts_with("**First published ") && trimmed.ends_with("**"))
            || ((trimmed.starts_with("> *") || trimmed.starts_with('*'))
                && (trimmed.contains("首次发表于") || trimmed.contains("首次發表"))
                && trimmed.ends_with('*'));
        let is_author = author_line.as_deref().is_some_and(|a| trimmed == a);
        let is_supp_note =
            lang == "en" && trimmed.starts_with("> （《") && trimmed.contains("词条补充材料");
        if is_pubinfo || is_author || is_supp_note {
            removed = removed.saturating_add(1);
            offset = offset.saturating_add(line.len());
            continue;
        }
        break;
    }
    &body[offset..]
}

/// 去掉转换器给节标题加的中文对位注：英文 `Notes（原文脚注）` → `Notes`；
/// `References（引用注释）` 由 `transform_references` 处理。
fn clean_annotated_headings(body: &str, lang: &str) -> String {
    let pairs: &[(&str, &str)] = if lang == "en" {
        &[
            ("Notes（原文脚注，引自主文）", "Notes"),
            ("Notes（原文脚注）", "Notes"),
        ]
    } else {
        &[
            ("注释（原文脚注，引自主文）", "注释"),
            ("注释（原文脚注）", "注释"),
        ]
    };
    let mut out = String::with_capacity(body.len());
    let mut in_fence = false;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            out.push_str(line);
            continue;
        }
        if !in_fence && trimmed.starts_with('#') {
            let mut cleaned = line.to_string();
            for (from, to) in pairs {
                cleaned = cleaned.replace(from, to);
            }
            out.push_str(&cleaned);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// 识别文献节标题：英文 `## References（引用注释）` → `## References`，
/// 中文 `## 参考文献（引用注释）` → `## 参考文献`；已裸标题也返回。
fn reference_heading(line: &str, lang: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let space = trimmed.find(' ')?;
    let hashes = &trimmed[..space];
    if hashes.len() < 2 || !hashes.chars().all(|c| c == '#') {
        return None;
    }
    let text = trimmed[space..].trim();
    if lang == "en" {
        let bare = text
            .strip_suffix("（引用注释）")
            .or_else(|| text.strip_suffix("(引用注释)"))
            .unwrap_or(text);
        if bare.trim() == "References" {
            return Some((hashes.to_string(), "References".to_string()));
        }
    } else {
        let bare = text.strip_suffix("（引用注释）").unwrap_or(text);
        if bare.trim() == "参考文献" {
            return Some((hashes.to_string(), "参考文献".to_string()));
        }
    }
    None
}

/// 解析文末文献定义 `[^key]: 条目`；真正的脚注（`note-*`）不在此列。
fn bibliography_def(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("[^")?;
    let end = rest.find("]:")?;
    let key = rest[..end].trim();
    if key.is_empty() || key.to_ascii_lowercase().starts_with("note-") {
        return None;
    }
    let text = rest[end.saturating_add(2)..].trim();
    // 个别条目转换时带了多余的 ">"，直接放进列表会被当成引用块
    let text = text.strip_prefix('>').unwrap_or(text).trim_start();
    Some((key.to_string(), text.to_string()))
}

/// 任意脚注定义行 `[^key]: …`（含 `note-*` 与文献键）的键。
fn footnote_def_key(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("[^")?;
    let end = rest.find("]:")?;
    let key = rest[..end].trim();
    if key.is_empty() { None } else { Some(key) }
}

/// 收集一行文本里引用的脚注键（`[^key]`），按定义表过滤并去重入队。
fn collect_footnote_refs(
    line: &str,
    defs: &HashSet<String>,
    reachable: &mut HashSet<String>,
    queue: &mut Vec<String>,
) {
    let mut rest = line;
    while let Some(pos) = rest.find("[^") {
        rest = &rest[pos.saturating_add(2)..];
        if let Some(end) = rest.find(']') {
            let key = &rest[..end];
            if defs.contains(key) && reachable.insert(key.to_string()) {
                queue.push(key.to_string());
            }
            rest = &rest[end.saturating_add(1)..];
        } else {
            break;
        }
    }
}

/// 删掉正文里的文献标记 `[^key]`；`[^note-*]` 与代码块保持原样。
fn strip_bib_markers(line: &str, keys: &HashSet<String>) -> String {
    if !line.contains("[^") {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while let Some(pos) = line[i..].find("[^") {
        let abs = i.saturating_add(pos);
        out.push_str(&line[i..abs]);
        let rest = &line[abs.saturating_add(2)..];
        if let Some(end) = rest.find(']') {
            let key = &rest[..end];
            if keys.contains(key) {
                i = abs.saturating_add(2).saturating_add(end).saturating_add(1);
                continue;
            }
        }
        out.push_str("[^");
        i = abs.saturating_add(2);
    }
    out.push_str(&line[i..]);
    out
}

/// 把 yuanwen 工作稿的“引用注释”形态转成阅读形态：
/// 标题回到 References／参考文献，去掉转换说明，文献条目从文末脚注定义移到标题下。
/// 英文保留文内 `[^key]` 标记与定义，交给 littlefoot 做气泡与“返回正文”；
/// 中文沿用文献回列形态，标记移除（作者-年份仍在正文）。真正的脚注保持脚注。
#[allow(
    clippy::too_many_lines,
    reason = "文献定义收集、可达性裁剪、列表重排需按同一套键集合顺序处理"
)]
fn transform_references(body: &str, lang: &str, build: &BuildConfig) -> String {
    // 英文的参考文献同时是脚注源：列表给 References 节，定义给气泡。
    // 中文译文暂不提供气泡，维持 2026-12-06 的文献回列。
    let keep_markers = lang == "en";
    let mut has_heading = false;
    let mut in_fence = false;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && reference_heading(line, lang).is_some() {
            has_heading = true;
            break;
        }
    }
    if !has_heading {
        return body.to_string();
    }

    let mut biblio: Vec<(String, String)> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            kept.push(line.to_string());
            continue;
        }
        if !in_fence && let Some((key, text)) = bibliography_def(line) {
            biblio.push((key, text));
            // 英文定义原样留在文末，让 Zola 渲染脚注；中文随列表搬走。
            if keep_markers {
                kept.push(line.to_string());
            }
            continue;
        }
        kept.push(line.to_string());
    }
    let keys: HashSet<String> = biblio.iter().map(|(k, _)| k.clone()).collect();
    // Zola 会为“只出现在未被引用的脚注定义里”的引用生成指向不存在 id 的回链：
    // 未引用的 `[^note-rs-5]` 里的 `[^rosenthal-1975]` 会产出
    // `#fr-rosenthal-1975-1`，而该定义本身不渲染。未引用的定义本来就不会出现在
    // 渲染结果里，这里按引用可达性裁剪掉，避免产物留下死锚点。
    let defs: HashSet<String> = kept
        .iter()
        .filter_map(|line| footnote_def_key(line).map(str::to_string))
        .collect();
    let mut reachable: HashSet<String> = HashSet::new();
    let mut queue: Vec<String> = Vec::new();
    for line in &kept {
        // 文献定义行会被搬到 References 列表（可见内容），其正文里的 `[^note-N]`
        // 是真实引用；只扫定义正文，不把文献键自身标成可达（未引用的文献定义仍按
        // 原规则裁掉，避免 Zola 生成悬空回链）。
        if let Some((_, text)) = bibliography_def(line) {
            collect_footnote_refs(&text, &defs, &mut reachable, &mut queue);
        } else if footnote_def_key(line).is_none() {
            collect_footnote_refs(line, &defs, &mut reachable, &mut queue);
        }
    }
    while let Some(key) = queue.pop() {
        if let Some(line) = kept
            .iter()
            .find(|line| footnote_def_key(line) == Some(key.as_str()))
        {
            collect_footnote_refs(line, &defs, &mut reachable, &mut queue);
        }
    }
    kept.retain(|line| match footnote_def_key(line) {
        Some(key) => reachable.contains(key),
        None => true,
    });
    // 英文列表回链只给正文真正引用过的条目，避免 `#fr-<key>-1` 死锚点。
    let mut cited: HashSet<String> = HashSet::new();
    if keep_markers {
        for line in &kept {
            if bibliography_def(line).is_some() {
                continue;
            }
            let mut rest = line.as_str();
            while let Some(pos) = rest.find("[^") {
                rest = &rest[pos.saturating_add(2)..];
                if let Some(end) = rest.find(']') {
                    let k = &rest[..end];
                    if keys.contains(k) {
                        cited.insert(k.to_string());
                    }
                    rest = &rest[end.saturating_add(1)..];
                } else {
                    break;
                }
            }
        }
    }

    let mut out = String::with_capacity(body.len().saturating_add(biblio.len().saturating_mul(16)));
    let mut in_fence = false;
    for line in kept {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            out.push_str(&line);
            continue;
        }
        if !in_fence {
            if !build.reference_note_marker.is_empty()
                && trimmed.starts_with('>')
                && trimmed.contains(&build.reference_note_marker)
            {
                continue;
            }
            if let Some((hashes, title)) = reference_heading(&line, lang) {
                let _ = write!(out, "{hashes} {title}\n\n");
                if !biblio.is_empty() {
                    out.push_str("<div class=\"sep-bibliography-marker\"></div>\n\n");
                    for (key, text) in &biblio {
                        if !text.is_empty() {
                            out.push_str("- ");
                            out.push_str(text);
                            // 引用锚点由 Zola 渲染脚注时生成，Markdown 里写死会被
                            // link_checker 判缺失；带 data-key 交给主题脚本运行时解析。
                            if keep_markers && cited.contains(key) {
                                let attr = key
                                    .replace('&', "&amp;")
                                    .replace('"', "&quot;")
                                    .replace('<', "&lt;");
                                let _ = write!(
                                    out,
                                    " <a class=\"sep-bib-backref\" data-key=\"{attr}\" href=\"#\">↩</a>"
                                );
                            }
                            out.push('\n');
                        }
                    }
                    out.push('\n');
                }
                continue;
            }
        }
        if !in_fence && !keep_markers && !keys.is_empty() {
            out.push_str(&strip_bib_markers(&line, &keys));
        } else {
            out.push_str(&line);
        }
    }
    out
}

#[cfg(test)]
mod tilde_escape_tests {
    use super::{Counts, escape_prose_tildes, transform_segment};
    use std::borrow::Cow;
    use std::path::Path;

    fn counts() -> Counts {
        Counts {
            md_links: 0,
            rewritten: 0,
            unresolved: 0,
            sup: 0,
            sub: 0,
            ids: 0,
        }
    }

    #[test]
    fn escapes_bare_tilde_but_keeps_urls_tags_and_escapes() {
        assert_eq!(escape_prose_tildes("P(~E)"), "P(&#126;E)");
        assert_eq!(
            escape_prose_tildes("P<sub>~</sub>**"),
            "P<sub>&#126;</sub>**"
        );
        assert_eq!(
            escape_prose_tildes("[d](http://www.pitt.edu/~jdnorton/x)"),
            "[d](http://www.pitt.edu/~jdnorton/x)"
        );
        assert_eq!(
            escape_prose_tildes("<a href=\"http://x/~u\">~x</a>"),
            "<a href=\"http://x/~u\">&#126;x</a>"
        );
        assert_eq!(escape_prose_tildes("\\~p"), "\\~p");
        assert_eq!(
            escape_prose_tildes("x < 5 and y ~ z"),
            "x < 5 and y &#126; z"
        );
        assert!(matches!(escape_prose_tildes("no tilde"), Cow::Borrowed(_)));
    }

    #[test]
    fn transform_escapes_prose_but_keeps_link_targets() {
        let mut c = counts();
        let src = "**P**(~*E*)**P<sub>~</sub>** and [d](http://x/~u)";
        let out = transform_segment(src, "en/b/bayes-theorem.md", Path::new("repo"), &mut c);
        assert_eq!(
            out,
            "**P**(&#126;*E*)**P<sub>&#126;</sub>** and [d](http://x/~u)"
        );
        assert_eq!(c.rewritten, 0);
    }

    #[test]
    fn table_row_less_than_does_not_swallow_tilde() {
        let mut c = counts();
        // 表格行里的 “<” 不是 HTML 标签；旧实现把它当标签开头，行内后续 `~` 全部漏转义。
        let src = "> | 1 < ***LR***(*H*, *H*\\*; *E*) < ***LR***(~*H*, ~*H*\\*; *E*) |";
        let out = transform_segment(
            src,
            "en/b/bayes-theorem.supplement.md",
            Path::new("repo"),
            &mut c,
        );
        assert!(out.contains("(&#126;*H*"), "{out}");
        assert!(!out.contains('~'), "{out}");
    }
}

#[cfg(test)]
mod link_fallback_tests {
    use super::{
        Counts, PageMap, build_page_map, collect_anchor_sets, is_backlink_source,
        rewrite_anchor_links_in_text, staged_url, transform_segment_with_pages,
        unwrap_dead_html_links,
    };
    use std::collections::{HashMap, HashSet};
    use std::path::Path;

    fn counts() -> Counts {
        Counts {
            md_links: 0,
            rewritten: 0,
            unresolved: 0,
            sup: 0,
            sub: 0,
            ids: 0,
        }
    }

    #[test]
    fn missing_md_link_falls_back_to_label() {
        let mut c = counts();
        let out = super::transform_segment(
            "[https://plato.stanford.edu/archives/fall2008/entries/causation-process/](../c/causation-process.md)",
            "en/a/adaptationism.md",
            Path::new("repo"),
            &mut c,
        );
        assert_eq!(
            out,
            "https://plato.stanford.edu/archives/fall2008/entries/causation-process/"
        );
        assert_eq!(c.unresolved, 1);
    }

    #[test]
    fn unresolved_relative_target_unwraps_to_label() {
        let mut c = counts();
        let out = super::transform_segment(
            "[the *x*: *Fx*](*Gx*)",
            "en/d/descriptions.md",
            Path::new("repo"),
            &mut c,
        );
        assert_eq!(out, "the *x*: *Fx*");
        assert_eq!(c.unresolved, 1);
    }

    #[test]
    fn absolute_and_external_targets_stay_untouched() {
        let mut c = counts();
        let src = "[a](https://example.com/x) [b](/abs/path) [c](#anchor)";
        let out = super::transform_segment(src, "en/d/descriptions.md", Path::new("repo"), &mut c);
        assert_eq!(out, src);
        assert_eq!(c.unresolved, 0);
    }

    #[test]
    fn missing_md_link_keeps_escaped_label_brackets() {
        let mut c = counts();
        let out = super::transform_segment(
            "[a \\[b\\]](../x/missing.md)",
            "en/a/x.md",
            Path::new("repo"),
            &mut c,
        );
        assert_eq!(out, "a \\[b\\]");
    }

    #[test]
    fn dead_html_anchor_unwraps_to_text() {
        let line = r#"<sup>[<a href="notes.html#note-1" id="ref-1">1</a>]</sup>"#;
        let out = unwrap_dead_html_links(line, "en/b/buddhism-tiantai.md", Path::new("repo"))
            .expect("dead html link should be unwrapped");
        assert_eq!(out, "<sup>[1]</sup>");
    }

    #[test]
    fn dead_html_anchor_unwraps_and_image_survives() {
        let line = r#"<a href="notes.html#note-1">1</a> and <img src="../assets/x.png">"#;
        let out = unwrap_dead_html_links(line, "en/b/x.md", Path::new("repo"));
        assert!(out.is_some());
        // 只拆死链 <a>，图片保持原样。
        assert_eq!(out.unwrap(), r#"1 and <img src="../assets/x.png">"#);
    }

    #[test]
    fn existing_md_target_rewrites_to_site_url() {
        let dir = std::env::temp_dir().join(format!("sep-md-link-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("en/c")).unwrap();
        std::fs::write(dir.join("en/c/causation-process.md"), "x").unwrap();
        let mut c = counts();
        let out = super::transform_segment(
            "[Causation](../c/causation-process.md)",
            "en/a/x.md",
            &dir,
            &mut c,
        );
        assert_eq!(out, "[Causation](/en/c/causation-process/)");
        assert_eq!(c.rewritten, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn internal_page_targets_rewrite_to_at_paths() {
        let mut pages = PageMap::new();
        pages.insert("/en/c/foo/".to_string(), "c/foo.en.md".to_string());
        pages.insert("/a/bar/".to_string(), "a/bar.md".to_string());
        let mut c = counts();
        let src = "[X](/en/c/foo/#sec) [Y](/a/bar/) [Z](/missing/) [ext](https://example.com/x) ![img](/en/assets/x.png)";
        let out =
            transform_segment_with_pages(src, "zh/a/page.md", Path::new("repo"), &mut c, &pages);
        assert_eq!(
            out,
            "[X](@/c/foo.en.md#sec) [Y](@/a/bar.md) [Z](/missing/) [ext](https://example.com/x) ![img](/en/assets/x.png)"
        );
        assert_eq!(c.rewritten, 2);
    }

    #[test]
    fn relative_md_link_maps_to_at_path_via_pages() {
        let dir = std::env::temp_dir().join(format!("sep-md-map-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("en/c")).unwrap();
        std::fs::write(dir.join("en/c/foo.md"), "x").unwrap();
        let mut pages = PageMap::new();
        pages.insert("/en/c/foo/".to_string(), "c/foo.en.md".to_string());
        let mut c = counts();
        let out =
            transform_segment_with_pages("[Foo](../c/foo.md#s)", "en/a/x.md", &dir, &mut c, &pages);
        assert_eq!(out, "[Foo](@/c/foo.en.md#s)");
        assert_eq!(c.md_links, 1);
        assert_eq!(c.rewritten, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_map_covers_pages_sections_and_both_languages() {
        let docs = std::env::temp_dir().join(format!("sep-page-map-{}", std::process::id()));
        std::fs::create_dir_all(docs.join("zh/a")).unwrap();
        std::fs::create_dir_all(docs.join("en/a")).unwrap();
        std::fs::write(docs.join("zh/SUMMARY.md"), "x").unwrap();
        std::fs::write(docs.join("zh/a/README.md"), "x").unwrap();
        std::fs::write(docs.join("zh/a/foo.md"), "x").unwrap();
        std::fs::write(docs.join("en/a/README.md"), "x").unwrap();
        std::fs::write(docs.join("en/a/foo.md"), "x").unwrap();
        let map = build_page_map(&docs).expect("建映射");
        assert_eq!(map.get("/a/foo/").map(String::as_str), Some("a/foo.md"));
        assert_eq!(
            map.get("/en/a/foo/").map(String::as_str),
            Some("a/foo.en.md")
        );
        assert_eq!(map.get("/a/").map(String::as_str), Some("a/_index.md"));
        assert_eq!(
            map.get("/en/a/").map(String::as_str),
            Some("a/_index.en.md")
        );
        assert!(!map.contains_key("/zh/a/foo/"));
        let _ = std::fs::remove_dir_all(&docs);
    }

    #[test]
    fn invalid_anchor_links_fall_back_to_site_urls() {
        let mut anchors: HashMap<String, HashSet<String>> = HashMap::new();
        anchors.insert(
            "a/foo.en.md".to_string(),
            ["Good".to_string()].into_iter().collect(),
        );
        let src = "[A](@/a/foo.en.md#Good) [B](@/a/foo.en.md#Bad) [C](@/a/foo.en.md)\n```\n[D](@/a/foo.en.md#Bad)\n```\n";
        let (out, count) = rewrite_anchor_links_in_text(src, &anchors);
        assert_eq!(
            out,
            "[A](@/a/foo.en.md#Good) [B](/en/a/foo/#Bad) [C](@/a/foo.en.md)\n```\n[D](@/a/foo.en.md#Bad)\n```\n"
        );
        assert_eq!(count, 1);
    }

    #[test]
    fn staged_url_matches_page_and_section_urls() {
        assert_eq!(staged_url("a/foo.md").as_deref(), Some("/a/foo/"));
        assert_eq!(staged_url("a/foo.en.md").as_deref(), Some("/en/a/foo/"));
        assert_eq!(staged_url("a/_index.md").as_deref(), Some("/a/"));
        assert_eq!(staged_url("a/_index.en.md").as_deref(), Some("/en/a/"));
        assert_eq!(staged_url("My Dir/foo.md").as_deref(), Some("/my-dir/foo/"));
    }

    #[test]
    fn reference_definition_invalid_anchor_falls_back() {
        let mut anchors: HashMap<String, HashSet<String>> = HashMap::new();
        anchors.insert(
            "a/foo.en.md".to_string(),
            ["Good".to_string()].into_iter().collect(),
        );
        let src =
            "[ref]: @/a/foo.en.md#Bad \"Title\"\n[ok]: @/a/foo.en.md#Good\n[^note]: /a/foo/\n";
        let (out, count) = rewrite_anchor_links_in_text(src, &anchors);
        assert_eq!(
            out,
            "[ref]: /en/a/foo/#Bad \"Title\"\n[ok]: @/a/foo.en.md#Good\n[^note]: /a/foo/\n"
        );
        assert_eq!(count, 1);
    }

    #[test]
    fn inline_code_is_not_rewritten_by_anchor_sanitizer() {
        let mut anchors: HashMap<String, HashSet<String>> = HashMap::new();
        anchors.insert("a/foo.en.md".to_string(), HashSet::new());
        let src = "`[x](@/a/foo.en.md#Bad)` [y](@/a/foo.en.md#Bad)\n";
        let (out, count) = rewrite_anchor_links_in_text(src, &anchors);
        assert_eq!(out, "`[x](@/a/foo.en.md#Bad)` [y](/en/a/foo/#Bad)\n");
        assert_eq!(count, 1);
    }

    #[test]
    fn footnote_definition_is_not_treated_as_reference_link() {
        let mut c = counts();
        let pages = PageMap::new();
        let out = super::rewrite_reference(
            "[^note-1]: /a/foo/\n",
            "en/a/x.md",
            Path::new("repo"),
            &mut c,
            &pages,
        );
        assert!(out.is_none());
        assert_eq!(c.rewritten, 0);
    }

    #[test]
    fn navigation_pages_do_not_emit_backlinks() {
        assert!(!is_backlink_source("zh", "SUMMARY.md", true));
        assert!(!is_backlink_source("zh", "mu-lu-s.md", false));
        assert!(is_backlink_source("en", "mu-lu-s.md", false));
        assert!(is_backlink_source("zh", "a/foo.md", false));
    }

    #[test]
    fn anchor_sets_ignore_code_and_section_html_ids() {
        let dir = std::env::temp_dir().join(format!("sep-anchors-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(
            dir.join("a/page.md"),
            "## Heading {#Head}\n<a id=\"raw\"></a> `{#Code}`\n```\n{#Fenced}\n```\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("a/_index.md"),
            "## Section {#SecHead}\n<a id=\"sec-raw\"></a>\n",
        )
        .unwrap();
        let sets = collect_anchor_sets(&dir).expect("采集锚点");
        let page = &sets["a/page.md"];
        assert!(page.contains("Head"));
        assert!(page.contains("raw"));
        assert!(!page.contains("Code"));
        assert!(!page.contains("Fenced"));
        let section = &sets["a/_index.md"];
        assert!(section.contains("SecHead"));
        assert!(!section.contains("sec-raw"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod math_mode_tests {
    use super::{Counts, replace_unicode_macros, transform_segment, wrap_math};
    use std::path::Path;

    fn counts() -> Counts {
        Counts {
            md_links: 0,
            rewritten: 0,
            unresolved: 0,
            sup: 0,
            sub: 0,
            ids: 0,
        }
    }

    #[test]
    fn math_zones_keep_tex_sup_sub() {
        let mut c = counts();
        let out = transform_segment(
            r"球体的 ${^{1}\unicode{x2044}_{2}}$ 与 $x^{2}$，化学式 H_{2}O",
            "",
            Path::new(""),
            &mut c,
        );
        assert!(out.contains(r"${^{1}\unicode{x2044}_{2}}$"), "{out}");
        assert!(out.contains(r"$x^{2}$"), "{out}");
        assert!(out.contains("H<sub>2</sub>O"), "{out}");
        assert_eq!(c.sub, 1);
    }

    #[test]
    fn math_with_abstraction_brackets_stays_math() {
        let mut c = counts();
        let src = r"$[\lambda x\,[\lambda y\,X](g)](f)$";
        let out = transform_segment(src, "en/l/logic-intensional.md", Path::new("repo"), &mut c);
        assert_eq!(out, src);
        assert_eq!(c.md_links, 0);
    }

    #[test]
    fn escaped_dollar_is_not_math() {
        let mut c = counts();
        let out = transform_segment(r"价格 \$5 与 a^{2}", "", Path::new(""), &mut c);
        assert!(out.contains(r"\$5"), "{out}");
        assert!(out.contains("a<sup>2</sup>"), "{out}");
        assert_eq!(c.sup, 1);
    }

    #[test]
    fn display_math_keeps_tex() {
        let mut c = counts();
        let out = transform_segment(
            r"$$ \mathbf{R}_{n+1:L} = \sum_{k} x^{2} $$",
            "",
            Path::new(""),
            &mut c,
        );
        assert_eq!(out, r"$$ \mathbf{R}_{n+1:L} = \sum_{k} x^{2} $$");
        assert_eq!(c.sup + c.sub, 0);
    }

    #[test]
    fn wrap_math_handles_inline_display_and_escapes() {
        let out = wrap_math("球体 $x^{2}$ 与 $$\\frac{1}{2}$$ 及 $x_{1}$ 与 $a < b$");
        // 不含 Markdown 敏感字符的 $ 公式原样保留，交给 MathJax 的 $ 兜底。
        assert!(out.contains("$x^{2}$"), "{out}");
        // 含反斜杠的 $$ 公式实体化后包裹，Markdown 不再吞 TeX 命令。
        assert!(out.contains("sep-math sep-math-display"), "{out}");
        assert!(out.contains("&#92;frac{1}{2}"), "{out}");
        // 含 `_`／`<` 的公式实体化后包裹，Markdown 不再拆强调。
        assert!(
            out.contains("<span class=\"sep-math\">$x&#95;{1}$</span>"),
            "{out}"
        );
        assert!(
            out.contains("<span class=\"sep-math\">$a &lt; b$</span>"),
            "{out}"
        );
    }

    #[test]
    fn wrap_math_skips_code() {
        let out = wrap_math("`$x$`\n\n```\n$y$\n```\n");
        assert!(!out.contains("<span"), "{out}");
    }

    #[test]
    fn replaces_unicode_macros() {
        let out = replace_unicode_macros(r"$\unicode{x2044}$ 与 \unicode{xZZZZ}");
        assert!(out.contains("$\u{2044}$"), "{out}");
        assert!(out.contains(r"\unicode{xZZZZ}"), "{out}");
    }

    #[test]
    fn dollar_in_image_alt_does_not_eat_link() {
        // 目标解析要有真实文件，否则回退成纯文本——用临时仓库而非 ../docs，
        // 让本测试不依赖调用方 cwd（quality 工作流不检出 docs 子模块）。
        let dir = std::env::temp_dir().join(format!("sep-img-alt-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("en/assets/decision-theory-descriptive")).unwrap();
        std::fs::write(
            dir.join("en/assets/decision-theory-descriptive/fig2a.svg"),
            "<svg/>",
        )
        .unwrap();
        let mut c = counts();
        let out = transform_segment(
            "![circle with P1 with a line labeled '1' to the right pointing to '$1M'](../assets/decision-theory-descriptive/fig2a.svg)",
            "en/d/decision-theory-descriptive.md",
            &dir,
            &mut c,
        );
        // alt 里的单个 $ 不应把后续 `](…)` 吞进公式；目标应被重写为站点路径。
        assert!(
            out.contains("](/en/assets/decision-theory-descriptive/fig2a.svg)"),
            "{out}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod upstream_anchor_tests {
    use super::{UpstreamAnchors, anchor_key, heading_with_id, upstream_anchors};
    use std::collections::HashMap;
    use std::path::Path;

    // 上游 `id="KolmCompRand"` 的标题，按文字键被 en 侧同名标题消费。
    #[test]
    fn inherits_upstream_id_by_heading_text() {
        let dir = std::env::temp_dir().join(format!("sep-up-anchor-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("html/chance-randomness")).unwrap();
        std::fs::write(
            dir.join("html/chance-randomness/index.html"),
            r#"<html><body>
<h2 id="Rand">2. Randomness</h2>
<h3 id="ProdRand">2.2. Products of Random Sequences</h3>
<h4 id="KolmCompRand">2.2.1 Kolmogorov Complexity &amp; Randomness</h4>
<h2><a name="2">2. The Finitary Point of View</a></h2>
</body></html>"#,
        )
        .unwrap();
        let mut up = upstream_anchors(&dir, "chance-randomness", "index");
        let mut ids = HashMap::new();
        // en 侧标题带 Markdown 标记，文字键仍应命中。
        let got = heading_with_id(
            "#### 2.2.1 Kolmogorov Complexity & Randomness",
            &mut ids,
            &mut up,
        )
        .unwrap();
        assert!(got.contains("{#KolmCompRand}"), "{got}");
        // 旧式 `<a name>` 也算上游锚点。
        let got = heading_with_id("## 2. The Finitary Point of View", &mut ids, &mut up).unwrap();
        assert!(got.contains("{#2}"), "{got}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 上游没有的标题回退到按文字生成的 slug，且不与已消费的上游 id 冲突。
    #[test]
    fn falls_back_to_slug_when_upstream_lacks_heading() {
        let mut up = UpstreamAnchors::default();
        let mut ids = HashMap::new();
        let got = heading_with_id("## 9. A Heading Only In en", &mut ids, &mut up).unwrap();
        assert!(got.contains("{#9-a-heading-only-in-en}"), "{got}");
    }

    // 缺上游件（quality 工作流不检出内容仓）时不得 panic，全部回退。
    #[test]
    fn missing_upstream_file_degrades_to_slug() {
        let mut up = upstream_anchors(Path::new("definitely-not-here"), "x", "index");
        let mut ids = HashMap::new();
        let got = heading_with_id("## Something", &mut ids, &mut up).unwrap();
        assert!(got.contains("{#something}"), "{got}");
    }

    #[test]
    fn anchor_key_strips_markup_and_entities() {
        assert_eq!(
            anchor_key("2.2.1 Kolmogorov Complexity &amp; Randomness"),
            anchor_key("2.2.1 *Kolmogorov Complexity* &amp; Randomness")
        );
        assert_eq!(anchor_key(r"\(x\) Theory"), "xtheory");
    }

    #[test]
    fn matches_math_bibliography_and_block_anchors() {
        let dir = std::env::temp_dir().join(format!(
            "sep-up-anchor-loosen-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("html/loose")).unwrap();
        std::fs::write(
            dir.join("html/loose/index.html"),
            r#"<html><body>
<h2 id="BeyoAritSubsBZ2">5. Beyond Arithmetic: Subsystems of \(\bZ_2\)</h2>
<h2 id="Bib">Bibliography</h2>
<p id="PropPhilIssu">
Some have suggested that philosophers need not be interested in property in these ways.
</p>
<div class="indent" id="postthm">
<p><strong>Proposition 3.4</strong> (Post 1944): \(A\) is computable if and only if \(A\) and \(\overline{A}\) are both computably enumerable.</p>
</div>
</body></html>"#,
        )
        .unwrap();
        let mut up = upstream_anchors(&dir, "loose", "index");
        let mut ids = HashMap::new();
        let got = heading_with_id(
            "## 5. Beyond Arithmetic: Subsystems of $\\mathbf{Z}_2$",
            &mut ids,
            &mut up,
        )
        .unwrap();
        assert!(got.contains("{#BeyoAritSubsBZ2}"), "{got}");
        let got = heading_with_id("## References（引用注释）", &mut ids, &mut up).unwrap();
        assert!(got.contains("{#Bib}"), "{got}");
        assert_eq!(
            up.take_block(
                "Some have suggested that philosophers need not be interested in property in these ways. John Rawls argued"
            )
            .as_deref(),
            Some("PropPhilIssu")
        );
        assert_eq!(
            up.take_block(
                "**Proposition 3.4** (Post 1944)[^post-1944]: $A$ is computable if and only if $A$ and $\\overline{A}$ are both computably enumerable."
            )
            .as_deref(),
            Some("postthm")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod strip_h1_tests {
    use super::strip_leading_h1;
    #[test]
    fn strips_only_column_zero_leading_h1() {
        assert_eq!(strip_leading_h1("# Title\n\nBody\n", "Title"), "\nBody\n");
        assert_eq!(strip_leading_h1("\n# Title\nBody\n", "Title"), "Body\n");
        assert_eq!(
            strip_leading_h1("    # code\nBody\n", "Title"),
            "    # code\nBody\n"
        );
        assert_eq!(
            strip_leading_h1("Intro\n# Later\n", "Title"),
            "Intro\n# Later\n"
        );
        assert_eq!(strip_leading_h1("# Title", "Title"), "");
        assert_eq!(strip_leading_h1("", "Title"), "");
    }

    #[test]
    fn keeps_leading_h1_that_differs_from_summary_title() {
        // 分类目录页：标题来自 SUMMARY（分类目录），正文首个 H1 是“前言”。
        assert_eq!(
            strip_leading_h1("# 前言\n\n* [日志](x.md)\n", "分类目录"),
            "# 前言\n\n* [日志](x.md)\n"
        );
    }

    #[test]
    fn compares_after_unescaping_and_ignoring_anchor_ids() {
        assert_eq!(
            strip_leading_h1(
                "# 库萨的尼古拉 [Nicolas of Cusa]\nBody\n",
                r"库萨的尼古拉 \[Nicolas of Cusa\]"
            ),
            "Body\n"
        );
        assert_eq!(strip_leading_h1("# 前言 {#前言}\nBody\n", "前言"), "Body\n");
    }
}

#[cfg(test)]
mod entry_meta_tests {
    use super::{
        BuildConfig, clean_annotated_headings, parse_build_config, strip_leading_meta,
        transform_references,
    };

    fn build_with_marker() -> BuildConfig {
        BuildConfig {
            reference_note_marker: "原文参考文献已转为脚注引用".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn cleans_converter_annotations_on_english_headings() {
        let body = "## Notes（原文脚注）\n\n## Notes（原文脚注，引自主文）\n\n## 正名 (*zhengming* 正名)\n";
        let out = clean_annotated_headings(body, "en");
        assert!(out.contains("## Notes\n"));
        assert!(!out.contains("原文脚注"));
        assert!(out.contains("## 正名 (*zhengming* 正名)"));
    }

    #[test]
    fn strips_en_pubinfo_and_author() {
        let authors = vec!["Douven, Igor".to_string()];
        let body = "**First published Wed Mar 9, 2011; substantive revision Wed Jun 18, 2025**\n\n*Douven, Igor*\n\nBody\n";
        assert_eq!(strip_leading_meta(body, &authors, "en"), "Body\n");
    }

    #[test]
    fn strips_zh_pubinfo_blockquote() {
        let body = "> *首次发表于 2023 年 1 月 11 日。*\n\n正文\n";
        assert_eq!(strip_leading_meta(body, &[], "zh"), "正文\n");
    }

    #[test]
    fn strips_zh_pubinfo_bare_italic() {
        let body = "*首次发表于 2023 年 9 月 15 日。*\n\n正文\n";
        assert_eq!(strip_leading_meta(body, &[], "zh"), "正文\n");
    }

    #[test]
    fn moves_bibliography_under_references_and_keeps_en_footnotes() {
        let body = "Intro (Kosso 1992)[^kosso-1992] and note.[^note-1]\n\n## References（引用注释）\n\n> 原文参考文献已转为脚注引用：文内“作者-年份”引用组后附 [^key] 标记，完整条目见本文末脚注定义。\n\n## Academic Tools\n\n...\n\n[^kosso-1992]: Kosso, P., 1992. *Reading the Book of Nature*.\n\n[^note-1]: A real note.\n";
        let build = build_with_marker();
        let out = transform_references(body, "en", &build);
        assert!(out.contains("## References\n"));
        assert!(out.contains("<div class=\"sep-bibliography-marker\"></div>"));
        assert!(out.contains("- Kosso, P., 1992. *Reading the Book of Nature*. <a class=\"sep-bib-backref\" data-key=\"kosso-1992\" href=\"#\">↩</a>"));
        // 英文保留文献标记与定义，供 littlefoot 气泡与“返回正文”使用。
        assert!(out.contains("Intro (Kosso 1992)[^kosso-1992] and note.[^note-1]"));
        assert!(out.contains("[^kosso-1992]: Kosso, P., 1992. *Reading the Book of Nature*."));
        assert!(out.contains("[^note-1]: A real note."));
        assert!(!out.contains("原文参考文献已转为脚注引用"));
    }

    #[test]
    fn zh_bibliography_still_moves_out_of_footnotes() {
        let body = "正文（科索 1992）[^kosso-1992] 与注。[^note-1]\n\n## 参考文献（引用注释）\n\n## 学术工具\n\n[^kosso-1992]: 科索，1992。\n\n[^note-1]: 真正的注。\n";
        let out = transform_references(body, "zh", &BuildConfig::default());
        assert!(out.contains("## 参考文献\n"));
        assert!(out.contains("- 科索，1992。"));
        assert!(out.contains("正文（科索 1992） 与注。[^note-1]"));
        assert!(!out.contains("[^kosso-1992]"));
        assert!(out.contains("[^note-1]: 真正的注。"));
    }

    #[test]
    fn escaped_dollar_before_math_does_not_open_display_math() {
        // `\$$1$M` 是字面美元 + 行内公式；不能把 `\$$` 当成 `$$` 开标记跨行吞掉
        // 后续正文（曾导致 `*Figure 3*` 与 `[^note-4]` 被转义成实体，脚注锚点丢失）。
        let line = "cost \\$$1$M and $x_1$.[^note-4]\n";
        let out = super::wrap_math(line);
        assert!(out.contains("[^note-4]"), "{out}");
        assert!(!out.contains("&#91;"), "{out}");
        assert!(
            out.contains("<span class=\"sep-math\">$x&#95;1$</span>"),
            "{out}"
        );
    }

    #[test]
    fn drops_unreferenced_footnotes_that_hold_bibliography_citations() {
        let body = "Intro.[^note-1]\n\n## References（引用注释）\n\n[^note-1]: Real note.\n\n[^note-2]: Unreferenced note cites (Author 2000)[^author-2000].\n\n[^author-2000]: Author, 2000.\n";
        let out = transform_references(body, "en", &build_with_marker());
        assert!(out.contains("[^note-1]: Real note."));
        assert!(!out.contains("[^note-2]:"));
        // 只被未引用脚注引用的文献定义也被裁掉，Zola 不再生成悬空回链。
        assert!(!out.contains("[^author-2000]:"));
        // 参考文献列表仍然保留该条目。
        assert!(out.contains("- Author, 2000."));
    }

    #[test]
    fn leaves_body_without_references_heading_untouched() {
        let body = "Intro[^a]\n\n[^a]: A.\n";
        assert_eq!(
            transform_references(body, "en", &BuildConfig::default()),
            body
        );
    }

    #[test]
    fn build_config_parses_inline_localized_tables_and_rejects_unknown_keys() {
        let text = "\
[brand]
zh = \"站名\"

[build]
summary_title = { zh = \"原版目录\", en = \"Original catalog\" }
supplement_suffix = { zh = \"（补充材料）\", en = \" (Supplement)\" }
date_formats = { zh = \"{year}年{month}月{day}日\" }
reference_note_marker = \"旧注记\"
";
        let cfg = parse_build_config(text).expect("解析 [build]");
        assert_eq!(cfg.summary_title("zh"), "原版目录");
        assert_eq!(cfg.summary_title("en"), "Original catalog");
        assert_eq!(cfg.supplument_suffix("en"), " (Supplement)");
        assert_eq!(cfg.date_format("zh"), "{year}年{month}月{day}日");
        assert_eq!(cfg.reference_note_marker, "旧注记");
        let bad = "[build]\nunknown_key = \"x\"\n";
        assert!(parse_build_config(bad).is_err());
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled")
        .to_string()
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// URL 片段：小写，保留 a-z0-9、连字符与下划线；其余折叠成单个连字符。
fn slug_component(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if ch == '-' || ch == '_' {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("untitled");
    }
    out
}

/// 标题锚点：接近旧站的 slugify——保留中日韩字符，空格转连字符。
fn heading_slug(s: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            for c in ch.to_lowercase() {
                out.push(c);
            }
        } else if ch.is_whitespace() {
            pending_dash = true;
        } else if ch == '-' || ch == '_' {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch);
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// 去掉标题里的行内标记，供 slug 使用。
fn plain_heading(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while let Some(&ch) = chars.get(i) {
        match ch {
            '[' => {
                if chars
                    .get(i.saturating_add(1))
                    .is_some_and(|next| *next == '^')
                {
                    i = i.saturating_add(2);
                    while chars.get(i).is_some_and(|c| *c != ']') {
                        i = i.saturating_add(1);
                    }
                    i = i.saturating_add(1);
                } else {
                    i = i.saturating_add(1);
                }
            }
            ']' => {
                i = i.saturating_add(1);
                if chars.get(i).is_some_and(|c| *c == '(') {
                    i = i.saturating_add(1);
                    while chars.get(i).is_some_and(|c| *c != ')') {
                        i = i.saturating_add(1);
                    }
                    i = i.saturating_add(1);
                }
            }
            '`' | '*' | '_' | '~' => {
                i = i.saturating_add(1);
            }
            '<' => {
                i = i.saturating_add(1);
                while chars.get(i).is_some_and(|c| *c != '>') {
                    i = i.saturating_add(1);
                }
                i = i.saturating_add(1);
            }
            c => {
                out.push(c);
                i = i.saturating_add(1);
            }
        }
    }
    out
}

fn heading_with_id(
    line: &str,
    ids: &mut HashMap<String, usize>,
    upstream: &mut UpstreamAnchors,
) -> Option<String> {
    let trimmed_end = line.trim_end_matches('\n');
    let has_newline = trimmed_end.len() != line.len();
    let body = trimmed_end.trim_end();
    let hashes = body.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &body[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim_start();
    if text.is_empty() {
        return None;
    }
    if text.ends_with('}') && text.rfind("{#").is_some() {
        return None;
    }
    let plain = plain_heading(text);
    // 上游 SEP 的 HTML 标题自带短 id（`id="KolmCompRand"`，或旧式
    // `<h2><a name="2">`）。正文里的跨页链接按这些 id 写死，而按标题文字
    // 生成的 slug 与之不同——不继承即断锚（web 上 17 处死锚，2026-12-08）。
    // 对齐按标题文字键（剥标签/实体、只留 ASCII 字母数字小写）顺序游标进行；
    // 数学命令/本地化标题等键差走 loose 键兜底。
    let id = if let Some(id) = upstream.take(&plain) {
        id
    } else if let Some(id) = upstream.take_loose(&plain) {
        id
    } else {
        let base = heading_slug(&plain);
        let base = if base.is_empty() {
            "section".to_string()
        } else {
            base
        };
        let count = ids.entry(base.clone()).or_insert(0);
        let id = if *count == 0 {
            base.clone()
        } else {
            format!("{base}-{count}")
        };
        *count = count.saturating_add(1);
        id
    };
    let mut result = format!("{} {}", "#".repeat(hashes), text);
    let _ = write!(result, " {{#{id}}}");
    if has_newline {
        result.push('\n');
    }
    Some(result)
}

/// 上游 HTML 标题锚点的按序游标。
///
/// 每页一份：`(标题文字键, 上游 id)` 列表按 HTML 出现顺序排列；`transform`
/// 逐行喂入 Markdown 标题，按标题文字键匹配并消费，匹配不上就回退到按文字
/// 生成的 slug。这样跨页链接里的旧锚点（`#VariCons`、`#2`）能落到对得上
/// 的标题上，而不必改写 `en/` 镜像或冻结的 `html/`。
struct HeadingAnchor {
    key: String,
    loose: String,
    id: String,
}

#[derive(Default)]
struct UpstreamAnchors {
    items: Vec<HeadingAnchor>,
    /// 非标题块锚点：`(正文键前缀, 上游 id)`，如 `<p id="PropPhilIssu">`、
    /// `<div class="indent" id="postthm">`。
    blocks: Vec<(String, String)>,
    cursor: usize,
}

impl UpstreamAnchors {
    fn take(&mut self, plain: &str) -> Option<String> {
        let key = anchor_key(plain);
        if key.is_empty() {
            return None;
        }
        let found = (self.cursor..self.items.len())
            .find(|&i| self.items.get(i).is_some_and(|item| item.key == key))?;
        let id = self.items.get(found)?.id.clone();
        self.cursor = found.saturating_add(1);
        Some(id)
    }

    /// 宽松兜底：剥离 TeX 命令名（`\(\bZ_2\)` ↔ `$\mathbf{Z}_2$`），并容忍
    /// 本地化的 References（引用注释）↔ 上游 Bibliography。
    fn take_loose(&mut self, plain: &str) -> Option<String> {
        let loose = loose_key(plain);
        if loose.is_empty() {
            return None;
        }
        let found = (self.cursor..self.items.len()).find(|&i| {
            self.items.get(i).is_some_and(|item| {
                let k = &item.loose;
                k == &loose
                    || (loose == "references" && k == "bibliography")
                    || (loose == "bibliography" && k == "references")
            })
        })?;
        let id = self.items.get(found)?.id.clone();
        self.cursor = found.saturating_add(1);
        Some(id)
    }

    fn take_block(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim_start();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("[^")
            || trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
        {
            return None;
        }
        let plain = plain_heading(trimmed);
        let key = loose_key(&plain);
        if key.is_empty() {
            return None;
        }
        let (prefix, id) = self
            .blocks
            .iter()
            .find(|(prefix, _)| !prefix.is_empty() && key.starts_with(prefix.as_str()))?;
        let id = id.clone();
        let _ = prefix;
        Some(id)
    }
}

/// 剥除 TeX 控制词（`\mathbf`、`\b`、`\overline` 等）后再做标题目录键归一。
fn loose_key(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut cleaned = String::with_capacity(s.len());
    let mut i = 0usize;
    while let Some(&ch) = chars.get(i) {
        if ch == '\\' {
            i = i.saturating_add(1);
            if chars.get(i).is_some_and(char::is_ascii_lowercase) {
                while chars.get(i).is_some_and(char::is_ascii_lowercase) {
                    i = i.saturating_add(1);
                }
            } else if let Some(&next) = chars.get(i) {
                // 转义标点（`\_`、`\{`）只丢反斜杠本身。
                cleaned.push(next);
                i = i.saturating_add(1);
            }
        } else {
            cleaned.push(ch);
            i = i.saturating_add(1);
        }
    }
    anchor_key(&cleaned)
}

/// 标题文字键：剥 HTML 标签与实体、只留 ASCII 字母数字、小写。
/// 上下游两侧同口径，容忍 en 侧的 `*斜体*`、`[^注]`、`$公式$` 等 Markdown 标记。
fn anchor_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while let Some(&ch) = bytes.get(i) {
        match ch {
            '<' => {
                while bytes.get(i).is_some_and(|c| *c != '>') {
                    i = i.saturating_add(1);
                }
                i = i.saturating_add(1);
            }
            '&' => {
                // 实体整体丢弃（`&rsquo;` 与 md 侧 `'` 都归一为无字符）
                let mut j = i.saturating_add(1);
                let mut n = 0usize;
                while bytes.get(j).is_some_and(|c| *c != ';') && n < 12 {
                    j = j.saturating_add(1);
                    n = n.saturating_add(1);
                }
                i = if bytes.get(j) == Some(&';') {
                    j.saturating_add(1)
                } else {
                    i.saturating_add(1)
                };
            }
            c if c.is_ascii_alphanumeric() => {
                out.push(c.to_ascii_lowercase());
                i = i.saturating_add(1);
            }
            _ => i = i.saturating_add(1),
        }
    }
    out
}

/// 读 `html/<slug>/<base>.html`，抽出标题锚点序列（`id=` 优先，旧式
/// `<a name=>` 次之）。文件不存在或不可读时返回空表——继承是增强而非必需，
/// 缺上游件不该让整次构建失败。
fn upstream_anchors(docs: &Path, slug: &str, base: &str) -> UpstreamAnchors {
    let path = docs.join("html").join(slug).join(format!("{base}.html"));
    let Ok(text) = fs::read_to_string(&path) else {
        return UpstreamAnchors::default();
    };
    let mut items = Vec::new();
    for chunk in text.split("<h").skip(1) {
        // chunk 以 `N...>` 开头（N 为 1–6）
        if !chunk
            .chars()
            .next()
            .is_some_and(|c| ('1'..='6').contains(&c))
        {
            continue;
        }
        let Some(gt) = chunk.find('>') else { continue };
        let attrs = &chunk[..gt];
        let rest = &chunk[gt.saturating_add(1)..];
        let Some(end) = rest.find("</h") else {
            continue;
        };
        let inner = &rest[..end];
        let id = attr_value(attrs, "id").or_else(|| inline_anchor_id(inner));
        if let Some(id) = id {
            let key = anchor_key(inner);
            if !key.is_empty() {
                items.push(HeadingAnchor {
                    key,
                    loose: loose_key(inner),
                    id,
                });
            }
        }
    }
    let blocks = extract_block_anchors(&text);
    UpstreamAnchors {
        items,
        blocks,
        cursor: 0,
    }
}

/// 抽取正文块级锚点（`<p id=…>`、`<div class="indent|figures" id=…>`），
/// 记录其正文键前缀；transform 命中对应 Markdown 行时注入 `<a id="…"></a>`。
fn extract_block_anchors(text: &str) -> Vec<(String, String)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for open in ["<p", "<div"] {
        let mut pos = 0;
        while let Some(rel) = text[pos..].find(open) {
            let start = pos.saturating_add(rel);
            let after = start.saturating_add(open.len());
            // 标签名后必须是空白或 '>'
            let Some(next) = bytes.get(after).copied() else {
                break;
            };
            if !(next.is_ascii_whitespace() || next == b'>') {
                pos = after;
                continue;
            }
            let Some(close_rel) = text[after..].find('>') else {
                break;
            };
            let tag_end = after.saturating_add(close_rel);
            let attrs = &text[after..tag_end];
            let id = attr_value(attrs, "id");
            let eligible = match (open, id.as_deref()) {
                ("<p", Some(_)) => true,
                ("<div", Some(_)) => {
                    let class = attr_value(attrs, "class").unwrap_or_default();
                    class
                        .split_whitespace()
                        .any(|c| c == "indent" || c == "figures")
                }
                _ => false,
            };
            if eligible && let Some(id) = id {
                let body_start = tag_end.saturating_add(1);
                let body_end = if open == "<p" {
                    text[body_start..]
                        .find("</p>")
                        .map_or(body_start, |e| body_start.saturating_add(e))
                } else {
                    text[body_start..]
                        .find("</p>")
                        .or_else(|| text[body_start..].find("</div>"))
                        .map_or(body_start, |e| body_start.saturating_add(e))
                };
                let inner = &text[body_start..body_end];
                let key = loose_key(&plain_heading(inner));
                if !key.is_empty() {
                    let prefix: String = key.chars().take(64).collect();
                    out.push((prefix, id));
                }
            }
            pos = tag_end.saturating_add(1);
        }
    }
    out
}

/// 从属性串取 `name="value"`。
fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = attrs.find(&needle)?.saturating_add(needle.len());
    let end = attrs[start..].find('"')?;
    let v = &attrs[start..start.saturating_add(end)];
    (!v.is_empty()).then(|| v.to_string())
}

/// 标题内包裹的 `<a name="X">` / `<a id="X">` / `<span id="X">`。
fn inline_anchor_id(inner: &str) -> Option<String> {
    let open = inner.find("<a ").or_else(|| inner.find("<span "))?;
    let close = inner[open..].find('>')?;
    let attrs = &inner[open..open.saturating_add(close)];
    attr_value(attrs, "id").or_else(|| attr_value(attrs, "name"))
}

/// 引用式定义 `[id]: target "title"` 的目标改写（图片与内链都可能用它）。
fn rewrite_reference(
    line: &str,
    full_rel: &str,
    repo: &Path,
    counts: &mut Counts,
    pages: &PageMap,
) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('[') {
        return None;
    }
    let close = trimmed.find("]:")?;
    let id = &trimmed[1..close];
    // `[^footnote]: ...` 是脚注定义，内容不是链接引用；不能把脚注正文首词当 URL 改写。
    if id.is_empty() || id.contains(']') || id.starts_with('^') {
        return None;
    }
    let after = &trimmed[close.saturating_add(2)..];
    let lead = after.len().saturating_sub(after.trim_start().len());
    let rest = after.trim_start();
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (target, tail) = rest.split_at(end);
    let new_target = if let Some(resolved) = resolve_target(target, full_rel, repo) {
        map_anchor_target(&resolved, pages).unwrap_or(resolved)
    } else {
        map_anchor_target(target, pages)?
    };
    counts.rewritten = counts.rewritten.saturating_add(1);
    let indent = &line[..line.len().saturating_sub(trimmed.len())];
    let mut out = String::with_capacity(line.len().saturating_add(32));
    out.push_str(indent);
    out.push_str(&trimmed[..close.saturating_add(2)]);
    out.push_str(&after[..lead]);
    out.push_str(&new_target);
    out.push_str(tail);
    Some(out)
}

/// SEP 原文用 `\unicode{xNNNN}` 表示特殊码位（如 U+2044 分数斜线）。
/// `MathJax` 单文件包不带 unicode 扩展，直接换成对应字符即可由 TeX 正常排版。
fn replace_unicode_macros(s: &str) -> String {
    const PREFIX: &str = "\\unicode{x";
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(p) = s[i..].find(PREFIX) {
        let abs = i.saturating_add(p);
        out.push_str(&s[i..abs]);
        let rest = &s[abs.saturating_add(PREFIX.len())..];
        if let Some(end) = rest.find('}')
            && let Ok(cp) = u32::from_str_radix(&rest[..end], 16)
            && let Some(ch) = char::from_u32(cp)
        {
            out.push(ch);
            i = abs
                .saturating_add(PREFIX.len())
                .saturating_add(end)
                .saturating_add(1);
            continue;
        }
        out.push_str(PREFIX);
        i = abs.saturating_add(PREFIX.len());
    }
    out.push_str(&s[i..]);
    out
}

fn escape_math(s: &str) -> String {
    let mut out = String::with_capacity(s.len().saturating_add(16));
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // 反斜杠必须实体化：Markdown 会把 \( \[ \\ 当转义吃掉，
            // 浏览器解码后 MathJax 才能读到真正的 TeX 定界符/命令。
            '\\' => out.push_str("&#92;"),
            '_' => out.push_str("&#95;"),
            '*' => out.push_str("&#42;"),
            '[' => out.push_str("&#91;"),
            ']' => out.push_str("&#93;"),
            '`' => out.push_str("&#96;"),
            '~' => out.push_str("&#126;"),
            '|' => out.push_str("&#124;"),
            c => out.push(c),
        }
    }
    out
}

fn needs_wrap(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '_' | '*' | '[' | ']' | '`' | '~' | '|' | '<' | '>' | '\\'
        )
    })
}

/// （开标记长度、闭标记、是否 display）。
fn math_open(rest: &str) -> Option<(usize, &'static str, bool)> {
    if rest.starts_with("$$") {
        return Some((2, "$$", true));
    }
    if rest.starts_with("\\(") {
        return Some((2, "\\)", false));
    }
    if rest.starts_with("\\[") {
        return Some((2, "\\]", true));
    }
    if let Some(stripped) = rest.strip_prefix('$') {
        let next = stripped.chars().next();
        if matches!(next, Some(c) if !c.is_whitespace()) {
            return Some((1, "$", false));
        }
    }
    None
}

fn math_find_close(hay: &str, close: &str, multiline: bool) -> Option<usize> {
    // 不跨段落边界：未闭合的 `\[` / `$$` 只能在本段内找闭合标记，否则会吞掉
    // 后续表格、列表与链接并把它们整体转义成实体（trinity 页 Academic Tools 判例）。
    let limit = if multiline {
        hay.find("\n\n")
            .or_else(|| hay.find("\n\r\n"))
            .unwrap_or(hay.len())
    } else {
        hay.find('\n').unwrap_or(hay.len())
    };
    let mut from = 0;
    while from < limit {
        let Some(p) = hay[from..limit].find(close) else {
            break;
        };
        let abs = from.saturating_add(p);
        if escaped_at(hay.as_bytes(), abs) {
            from = abs.saturating_add(1);
            continue;
        }
        return Some(abs);
    }
    None
}

/// 把需要隔离的数学区包进 raw HTML 容器：pulldown-cmark 会把公式里的
/// `_`、`*`、`[`、`\` 当强调、链接或转义，破坏 `MathJax` 的输入。公式内的
/// Markdown 敏感字符与反斜杠转成数字实体（浏览器解码后 `MathJax` 读到原字符）。
/// `\(...\)` / `\[...\]` 明确是 TeX 定界符，总是包装；`$...$` / `$$...$$`
/// 有货币歧义，只在含敏感字符时包装，其余留给运行期的 `$` 兜底。
/// 链接文字里的转义方括号（`[text \[x\]](url)`）不是公式，必须原样跳过；
/// fenced code 与行内代码不碰。
#[allow(
    clippy::too_many_lines,
    reason = "数学区扫描需在同一次线性遍历中维护围栏、行内代码与 TeX 定界符状态"
)]
fn wrap_math(body: &str) -> String {
    if !body.contains('$') && !body.contains("\\(") && !body.contains("\\[") {
        return body.to_string();
    }

    let mut out = String::with_capacity(body.len().saturating_add(512));
    let mut i = 0;
    let mut in_fence = false;
    let mut fence = String::new();
    let mut at_line_start = true;
    while i < body.len() {
        let rest = &body[i..];
        let trimmed = rest.trim_start_matches([' ', '\t']);
        if at_line_start && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            let marker = &trimmed[..3];
            if !in_fence {
                in_fence = true;
                fence = marker.to_string();
            } else if marker == fence {
                in_fence = false;
            }
        }
        if in_fence {
            let line_end = rest.find('\n').map_or(rest.len(), |p| p.saturating_add(1));
            out.push_str(&rest[..line_end]);
            i = i.saturating_add(line_end);
            at_line_start = true;
            continue;
        }
        if let Some(stripped) = rest.strip_prefix('`')
            && let Some(p) = stripped.find('`')
        {
            let end = p.saturating_add(2);
            out.push_str(&rest[..end]);
            i = i.saturating_add(end);
            at_line_start = false;
            continue;
        }
        // 被反斜杠转义的 `$` / `\(` / `\[` 不是公式起点（如 `\$$1$M` 里的 `\$`）；
        // 旧实现把 `\$$` 误当成 `$$` 开标记，跨行吞掉后续正文与 `[^note]` 引用。
        let Some(first) = rest.chars().next() else {
            break;
        };
        if (first == '$' || first == '\\') && escaped_at(body.as_bytes(), i) {
            out.push(first);
            i = i.saturating_add(first.len_utf8());
            at_line_start = false;
            continue;
        }
        if let Some((open_len, close, display)) = math_open(rest)
            && let Some(pos) = math_find_close(&rest[open_len..], close, display)
        {
            let inner = &rest[open_len..open_len.saturating_add(pos)];
            let end = open_len.saturating_add(pos).saturating_add(close.len());
            // Markdown 链接文字常用 [text \[x\], y](url)；闭合 \] / \) 到本行 `](`
            // 之间没有新的 `[`/`]` 说明这是链接标签，不是公式。误包会吞掉链接文字里的
            // Markdown 强调与后续链接。
            let link_label = matches!(close, "\\]" | "\\)") && {
                let line_end = rest[end..]
                    .find('\n')
                    .map_or(rest.len(), |p| end.saturating_add(p));
                rest[end..line_end].find("](").is_some_and(|p| {
                    let seg = &rest[end..end.saturating_add(p)];
                    !seg.contains('[') && !seg.contains(']')
                })
            };
            // \(...\) 与 \[...\] 是明确的 TeX 定界符，必须包装并实体化；
            // $...$ / $$...$$ 有货币歧义，只在含 Markdown 敏感字符时包装，
            // 其余交给运行期的 $ 兜底处理。
            let must_wrap = matches!(close, "\\]" | "\\)") || needs_wrap(inner);
            if link_label || !must_wrap {
                out.push_str(&rest[..end]);
            } else {
                let cls = if display {
                    "sep-math sep-math-display"
                } else {
                    "sep-math"
                };
                out.push_str("<span class=\"");
                out.push_str(cls);
                out.push_str("\">");
                out.push_str(&escape_math(&rest[..open_len]));
                out.push_str(&escape_math(inner));
                out.push_str(&escape_math(close));
                out.push_str("</span>");
            }
            i = i.saturating_add(end);
            at_line_start = false;
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        out.push(ch);
        i = i.saturating_add(ch.len_utf8());
        at_line_start = ch == '\n';
    }
    out
}

fn transform(
    body: &str,
    full_rel: &str,
    repo: &Path,
    ids: &mut HashMap<String, usize>,
    upstream: &mut UpstreamAnchors,
    pages: &PageMap,
) -> (String, Counts) {
    let mut counts = Counts {
        md_links: 0,
        rewritten: 0,
        unresolved: 0,
        sup: 0,
        sub: 0,
        ids: 0,
    };
    let mut out = String::with_capacity(body.len().saturating_add(128));
    let mut in_fence = false;
    let mut fence_marker = String::new();

    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            if !in_fence {
                in_fence = true;
                fence_marker = marker.to_string();
            } else if marker == fence_marker {
                in_fence = false;
            }
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        let mut owned = String::new();
        let mut refbuf = String::new();
        let mut unhooked = String::new();
        let base_line: &str = if let Some(r) = unwrap_dead_html_links(line, full_rel, repo) {
            unhooked.push_str(&r);
            &unhooked
        } else {
            line
        };
        let mut block_anchor: Option<String> = None;
        let line: &str = if let Some(h) = heading_with_id(base_line, ids, upstream) {
            counts.ids = counts.ids.saturating_add(1);
            owned.push_str(&h);
            &owned
        } else {
            block_anchor = upstream.take_block(base_line);
            if let Some(r) = rewrite_reference(base_line, full_rel, repo, &mut counts, pages) {
                refbuf.push_str(&r);
                &refbuf
            } else if let Some(r) = rewrite_html_attrs(base_line, full_rel, repo, &mut counts) {
                refbuf.clear();
                refbuf.push_str(&r);
                &refbuf
            } else {
                base_line
            }
        };
        if let Some(id) = block_anchor {
            let _ = write!(out, "<a id=\"{id}\"></a>");
        }
        for (idx, segment) in line.split('`').enumerate() {
            if idx > 0 {
                out.push('`');
            }
            if idx % 2 == 0 {
                out.push_str(&transform_segment_with_pages(
                    segment,
                    full_rel,
                    repo,
                    &mut counts,
                    pages,
                ));
            } else {
                out.push_str(segment);
            }
        }
    }
    (wrap_math(&replace_unicode_macros(&out)), counts)
}

#[derive(Clone, Copy, PartialEq)]
enum MathMode {
    None,
    Dollar,
    Double,
    Paren,
    Bracket,
}

/// 把正文里的裸 `~` 写成数字实体，避免 pulldown-cmark 的 GFM 删除线扩展把它们
/// 当成 `<del>` 定界符。SEP 原文的 `~` 是否定符号（`P(~E)`、`~*H*`），且常与
/// 原生 `<sub>~</sub>` 混写；`~` 成对出现时 pulldown 会吐出交叉嵌套的
/// `<sub><del>…`，再经 `zola --minify` 后变成未闭合的 `<del>`，浏览器解析时把
/// 后续整篇正文（含块级元素与表格）吞进前一个列表项，DOM 深度冲到 30+ 层、
/// 布局对象翻倍（bayes-theorem 实测首屏布局 800 ms）。实体在浏览器里仍显示
/// 为 `~`，但不参与 Markdown 定界；数学公式内由 `wrap_math` 另行实体化，
/// 行内代码与 HTML 标签属性不在此函数处理范围内。
fn escape_prose_tildes(chunk: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !chunk.contains('~') {
        return Cow::Borrowed(chunk);
    }
    let mut out = String::with_capacity(chunk.len().saturating_add(16));
    let mut in_tag = false;
    let mut quote: Option<char> = None;
    let mut prev = '\0';
    let mut escaped = false;
    let mut iter = chunk.chars().peekable();
    while let Some(ch) = iter.next() {
        if in_tag {
            out.push(ch);
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '>' {
                in_tag = false;
            }
            prev = ch;
            continue;
        }
        match ch {
            '<' if iter.peek().is_some_and(|next| {
                next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?')
            }) =>
            {
                in_tag = true;
                out.push(ch);
            }
            '~' => {
                // `\~` 是已转义的波浪线；紧跟 `/` 的多为 URL 路径（`/~user`）。
                if escaped || prev == '/' {
                    out.push(ch);
                } else {
                    out.push_str("&#126;");
                }
            }
            _ => out.push(ch),
        }
        if ch == '\\' {
            escaped = !escaped;
        } else {
            escaped = false;
        }
        prev = ch;
    }
    Cow::Owned(out)
}

#[cfg(test)]
fn transform_segment(seg: &str, full_rel: &str, repo: &Path, counts: &mut Counts) -> String {
    let pages = PageMap::new();
    transform_segment_with_pages(seg, full_rel, repo, counts, &pages)
}

/// 带站内页面映射的 Markdown 片段转换：把站内页面链接写成 `@/<staged>.md`
/// （Zola 才能记录 `internal_links` 并计算 page.backlinks）。测试用的
/// [`transform_segment`] 传空映射，行为与原版一致。
#[allow(
    clippy::too_many_lines,
    reason = "逐字节扫描 Markdown 片段的状态机，数学、链接、上下标与转义处理共享同一游标"
)]
fn transform_segment_with_pages(
    seg: &str,
    full_rel: &str,
    repo: &Path,
    counts: &mut Counts,
    pages: &PageMap,
) -> String {
    let mut out = String::with_capacity(seg.len().saturating_add(32));
    let mut i = 0;
    let mut math = MathMode::None;
    while i < seg.len() {
        // 数学区内原样透传：`$…$`、`$$…$$`、`\(…\)`、`\[…\]` 里的 `^{}`／`_{}`
        // 是 TeX 上下标，不能转成 HTML（否则 MathJax 拿到的是坏公式）。
        if math != MathMode::None {
            let closing = match math {
                MathMode::Dollar => "$",
                MathMode::Double => "$$",
                MathMode::Paren => "\\)",
                MathMode::Bracket => "\\]",
                MathMode::None => unreachable!(),
            };
            let Some(pos) = seg[i..].find(closing) else {
                out.push_str(&seg[i..]);
                return out;
            };
            // `\$` 是转义美元，不算行内公式结束。
            let escaped_dollar = pos > 0
                && seg
                    .as_bytes()
                    .get(i.saturating_add(pos).saturating_sub(1))
                    .is_some_and(|byte| *byte == b'\\');
            if math == MathMode::Dollar && escaped_dollar {
                let end = i.saturating_add(pos).saturating_add(1);
                out.push_str(&seg[i..end]);
                i = end;
                continue;
            }
            let end = i.saturating_add(pos).saturating_add(closing.len());
            out.push_str(&seg[i..end]);
            i = end;
            math = MathMode::None;
            continue;
        }

        let mut best: Option<(usize, u8)> = None;
        for (needle, kind) in [
            ("^{", 0u8),
            ("_{", 1u8),
            ("](", 2u8),
            ("$$", 3u8),
            ("\\(", 5u8),
            ("\\[", 6u8),
            ("$", 4u8),
        ] {
            if let Some(p) = seg[i..].find(needle) {
                let cand = (i.saturating_add(p), kind);
                if best.is_none_or(|(bp, bk)| cand.0 < bp || (cand.0 == bp && cand.1 < bk)) {
                    best = Some(cand);
                }
            }
        }
        let Some((abs, kind)) = best else {
            out.push_str(&escape_prose_tildes(&seg[i..]));
            break;
        };
        out.push_str(&escape_prose_tildes(&seg[i..abs]));

        if kind == 3 || kind == 4 || kind == 5 || kind == 6 {
            // 转义的 `\$`／`\(`／`\[` 不是公式起点。
            if abs > 0
                && seg
                    .as_bytes()
                    .get(abs.saturating_sub(1))
                    .is_some_and(|byte| *byte == b'\\')
            {
                out.push_str(&seg[abs..=abs]);
                i = abs.saturating_add(1);
                continue;
            }
            // 单个 `$` 只有在本行内成对、且不跨越 Markdown 链接时才算行内公式；
            // 图片 alt 里的货币符号（如 `$1M`）否则会把后续 `](…)` 一并吞进公式。
            if kind == 4 {
                let after = &seg[abs.saturating_add(1)..];
                // 图片 alt 里的货币符号（`$1M` 到下一个 `$` 之间跨过 `](`）不是公式；
                // 但 SEP 逻辑词条里的 `$[\lambda x X](f)$` 也含 `](`，其中若有 TeX
                // 标记（反斜杠、上下标、花括号、方括号）仍按公式处理。
                let paired = after.find('$').is_some_and(|p| {
                    let inner = &after[..p];
                    !inner.contains("](")
                        || inner
                            .chars()
                            .any(|c| matches!(c, '\\' | '^' | '_' | '{' | '}' | '[' | ']'))
                });
                if !paired {
                    out.push('$');
                    i = abs.saturating_add(1);
                    continue;
                }
            }
            let (text, len, mode) = match kind {
                3 => ("$$", 2, MathMode::Double),
                4 => ("$", 1, MathMode::Dollar),
                5 => ("\\(", 2, MathMode::Paren),
                _ => ("\\[", 2, MathMode::Bracket),
            };
            out.push_str(text);
            i = abs.saturating_add(len);
            math = mode;
            continue;
        }

        if kind == 0 || kind == 1 {
            let escaped = abs > 0
                && seg
                    .as_bytes()
                    .get(abs.saturating_sub(1))
                    .is_some_and(|byte| *byte == b'\\');
            if escaped {
                out.push_str(&seg[abs..abs.saturating_add(2)]);
                i = abs.saturating_add(2);
                continue;
            }
            let open_end = abs.saturating_add(2);
            if let Some(end) = seg[open_end..].find('}') {
                let inner_end = open_end.saturating_add(end);
                let inner = &seg[open_end..inner_end];
                let inner = escape_prose_tildes(inner);
                if kind == 0 {
                    out.push_str("<sup>");
                    out.push_str(&inner);
                    out.push_str("</sup>");
                    counts.sup = counts.sup.saturating_add(1);
                } else {
                    out.push_str("<sub>");
                    out.push_str(&inner);
                    out.push_str("</sub>");
                    counts.sub = counts.sub.saturating_add(1);
                }
                i = inner_end.saturating_add(1);
            } else {
                out.push_str(&seg[abs..abs.saturating_add(2)]);
                i = abs.saturating_add(2);
            }
            continue;
        }

        let link_open = abs.saturating_add(2);
        if let Some(close) = seg[link_open..].find(')') {
            let inside = &seg[link_open..link_open.saturating_add(close)];
            let (target, suffix) = split_target(inside);
            let is_md = target.strip_suffix(".md").is_some() || target.contains(".md#");
            if is_md {
                counts.md_links = counts.md_links.saturating_add(1);
            }
            let resolved = resolve_target(target, full_rel, repo);
            let mapped = match &resolved {
                Some(url) => map_anchor_target(url, pages),
                None => map_anchor_target(target, pages),
            };
            let after_close = abs
                .saturating_add(2)
                .saturating_add(close)
                .saturating_add(1);
            if let Some(new_target) = mapped {
                out.push_str("](");
                out.push_str(&new_target);
                out.push_str(suffix);
                out.push(')');
                counts.rewritten = counts.rewritten.saturating_add(1);
                i = after_close;
                continue;
            }
            if let Some(new_target) = resolved {
                out.push_str("](");
                out.push_str(&new_target);
                out.push_str(suffix);
                out.push(')');
                if is_md {
                    counts.rewritten = counts.rewritten.saturating_add(1);
                }
                i = after_close;
                continue;
            }
            // 外部 URL / 站内绝对路径 / 锚点原样保留；其余相对目标若本地不存在，
            // 回退为纯文本（与缺失 .md 链接一致）。例如逻辑式 `[the x: Fx](*Gx*)`
            // 里的 `*Gx*` 不是链接，保留会让 Markdown 生成指向 `.../*Gx*` 的死链。
            let target_is_absolute = target.starts_with('/')
                || target.starts_with('#')
                || target.starts_with("@/")
                || target.contains("://")
                || target.starts_with("mailto:")
                || target.starts_with("tel:")
                || target.starts_with("data:");
            if is_md || !target_is_absolute {
                counts.unresolved = counts.unresolved.saturating_add(1);
                // 图片保留原样，拆掉 `![]()` 会把图片变成裸文字。
                if let Some(open) = link_label_start(seg, abs)
                    && !(open > 0
                        && seg
                            .as_bytes()
                            .get(open.saturating_sub(1))
                            .is_some_and(|byte| *byte == b'!'))
                {
                    let drop = abs.saturating_sub(open);
                    if out.len() >= drop {
                        out.truncate(out.len().saturating_sub(drop));
                        out.push_str(&seg[open.saturating_add(1)..abs]);
                    }
                    i = after_close;
                    continue;
                }
            }
            out.push_str(&seg[abs..=abs.saturating_add(2).saturating_add(close)]);
            i = after_close;
        } else {
            out.push_str(&seg[abs..abs.saturating_add(2)]);
            i = abs.saturating_add(2);
        }
    }
    out
}

/// 从 `](` 的左方括号 `]`（闭括号下标）向前找匹配的 `[`；跳过 `\[`、`\]`。
fn link_label_start(seg: &str, close: usize) -> Option<usize> {
    let bytes = seg.as_bytes();
    let mut depth = 1usize;
    let mut i = close;
    while i > 0 {
        i = i.saturating_sub(1);
        let Some(&byte) = bytes.get(i) else {
            break;
        };
        match byte {
            b']' if !escaped_at(bytes, i) => depth = depth.saturating_add(1),
            b'[' if !escaped_at(bytes, i) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn escaped_at(bytes: &[u8], i: usize) -> bool {
    let mut n = 0usize;
    let mut j = i;
    while j > 0 && bytes.get(j.saturating_sub(1)) == Some(&b'\\') {
        n = n.saturating_add(1);
        j = j.saturating_sub(1);
    }
    n % 2 == 1
}

/// 原生 HTML 里指向不存在本地文件的文档链接（`notes.html#…`、`../x/y.md`）拆成纯文本。
/// 目标存在的链接保持原样，交给 `rewrite_html_attrs` 改写成站点 URL。
fn unwrap_dead_html_links(line: &str, full_rel: &str, repo: &Path) -> Option<String> {
    if !line.contains("<a ") {
        return None;
    }
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut changed = false;
    while let Some(pos) = line[i..].find("<a ") {
        let start = i.saturating_add(pos);
        out.push_str(&line[i..start]);
        let Some(gt) = line[start..].find('>') else {
            out.push_str(&line[start..]);
            return changed.then_some(out);
        };
        let open_end = start.saturating_add(gt).saturating_add(1);
        let Some(close_rel) = line[open_end..].find("</a>") else {
            out.push_str(&line[start..open_end]);
            i = open_end;
            continue;
        };
        let close_start = open_end.saturating_add(close_rel);
        let tag = &line[start..open_end];
        let href = tag.find("href=\"").and_then(|h| {
            let s = h.saturating_add(6);
            tag[s..].find('"').map(|e| &tag[s..s.saturating_add(e)])
        });
        let dead = href.is_some_and(|h| {
            let path = h.split('#').next().unwrap_or("");
            (path.strip_suffix(".md").is_some() || path.strip_suffix(".html").is_some())
                && !h.starts_with('/')
                && !h.starts_with('#')
                && !h.contains("://")
                && resolve_target(h, full_rel, repo).is_none()
        });
        if dead {
            out.push_str(&line[open_end..close_start]);
            i = close_start.saturating_add(4);
            changed = true;
        } else {
            out.push_str(&line[start..open_end]);
            i = open_end;
        }
    }
    out.push_str(&line[i..]);
    if changed { Some(out) } else { None }
}

/// 改写正文里的原生 HTML 相对链接（`<img src="../assets/...">` 等）。
fn rewrite_html_attrs(
    line: &str,
    full_rel: &str,
    repo: &Path,
    counts: &mut Counts,
) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut changed = false;
    loop {
        let rest = &line[i..];
        let cand = ["src=\"", "href=\""]
            .iter()
            .filter_map(|p| rest.find(p).map(|x| (x, p.len())))
            .min_by_key(|x| x.0);
        let Some((pos, plen)) = cand else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos.saturating_add(plen)]);
        let start = i.saturating_add(pos).saturating_add(plen);
        let Some(end) = line[start..].find('"') else {
            out.push_str(&line[start..]);
            break;
        };
        let value = &line[start..start.saturating_add(end)];
        if value.starts_with('.') {
            if let Some(new_value) = resolve_target(value, full_rel, repo) {
                out.push_str(&new_value);
                counts.rewritten = counts.rewritten.saturating_add(1);
                changed = true;
            } else {
                out.push_str(value);
            }
        } else {
            out.push_str(value);
        }
        out.push('"');
        i = start.saturating_add(end).saturating_add(1);
    }
    if changed { Some(out) } else { None }
}

fn split_target(inside: &str) -> (&str, &str) {
    let inside = inside.trim();
    inside
        .strip_prefix('<')
        .and_then(|s| s.split_once('>'))
        .unwrap_or_else(|| {
            let end = inside.find(char::is_whitespace).unwrap_or(inside.len());
            (&inside[..end], &inside[end..])
        })
}

fn resolve_target(target: &str, full_rel: &str, repo: &Path) -> Option<String> {
    let (path_part, anchor) = match target.split_once('#') {
        Some((p, a)) => (p, Some(a)),
        None => (target, None),
    };
    if path_part.is_empty()
        || path_part.starts_with('/')
        || path_part.starts_with('#')
        || path_part.contains("://")
        || path_part.starts_with("mailto:")
        || path_part.starts_with("tel:")
        || path_part.starts_with("data:")
    {
        return None;
    }
    let is_md = path_part.strip_suffix(".md").is_some();
    let base = Path::new(full_rel).parent().unwrap_or(Path::new(""));
    let joined = base.join(path_part);
    let normalized = normalize(&joined)?;
    if normalized == "README.md" {
        return Some("/".to_string());
    }
    let shared_asset = normalized.starts_with("assets/");
    if !(normalized.starts_with("en/") || normalized.starts_with("zh/") || shared_asset) {
        return None;
    }
    if normalized == "zh/SUMMARY.md" {
        return Some("/summary/".to_string());
    }
    if normalized == "README.md" {
        return Some("/".to_string());
    }
    if normalized.ends_with("/SUMMARY.md") || normalized.ends_with("/SUMMARY-en.md") {
        return None;
    }
    if !repo.join(&normalized).is_file() {
        return None;
    }
    let mut url = if is_md {
        url_for(&normalized)?
    } else if shared_asset {
        format!("/{normalized}")
    } else {
        // 静态资源：zh/<rest> → /<rest>，en/<rest> → /en/<rest>
        let (lang, rest) = normalized.split_once('/')?;
        if lang == "zh" {
            format!("/{rest}")
        } else {
            format!("/en/{rest}")
        }
    };
    if let Some(anchor) = anchor {
        url.push('#');
        url.push_str(anchor);
    }
    Some(url)
}

/// 源文件（zh/a/foo.md）→ 站点 URL（/a/foo/，en 加 /en 前缀）。
fn url_for(norm: &str) -> Option<String> {
    let (lang, rest) = norm.split_once('/')?;
    if lang != "zh" && lang != "en" {
        return None;
    }
    let rest = rest.strip_suffix(".md")?;
    let (dir, stem) = match rest.rsplit_once('/') {
        Some((d, s)) => (d, s),
        None => ("", rest),
    };
    let is_section = stem == "README" || stem == "index";
    let mut path = String::from("/");
    if lang == "en" {
        path.push_str("en/");
    }
    if !dir.is_empty() {
        for part in dir.split('/') {
            if part.is_empty() {
                continue;
            }
            path.push_str(&slug_component(part));
            path.push('/');
        }
    }
    if !is_section {
        path.push_str(&slug_component(stem));
        path.push('/');
    }
    Some(path)
}

fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_date_formats_pubinfo_and_iso_inputs() {
        // 上游 baseline 的 pubinfo 是 "Mar 10, 2002"；JSON-LD 只认 ISO。
        assert_eq!(iso_date("Mar 10, 2002"), "2002-03-10");
        assert_eq!(iso_date("Sep 9, 2011"), "2011-09-09");
        assert_eq!(iso_date("Jul 1, 2026"), "2026-07-01");
        // 已是 ISO 的输入补零后原样返回（带时间也可以）。
        assert_eq!(iso_date("2023-1-5"), "2023-01-05");
        assert_eq!(iso_date("2023-01-05T10:00:00Z"), "2023-01-05");
        // 无法解析时绝不猜测。
        assert_eq!(iso_date(""), "");
        assert_eq!(iso_date("春季"), "");
        assert_eq!(iso_date("unknown 2023"), "");
    }

    #[test]
    fn localize_date_still_produces_display_text() {
        let build = BuildConfig {
            date_formats: HashMap::from([(
                "zh".to_string(),
                "{year}年{month}月{day}日".to_string(),
            )]),
            ..BuildConfig::default()
        };
        assert_eq!(localize_date("Mar 10, 2002", "zh", &build), "2002年3月10日");
        // 展示文本与机器字段服务不同消费者，二者都不能消失。
        assert_eq!(iso_date("Mar 10, 2002"), "2002-03-10");
    }

    #[test]
    fn stub_is_exactly_one_heading() {
        // 内容仓未译词条的真实形态：只有一行 H1。
        assert!(body_is_stub("# 溯因 Abduction (Igor Douven)\n"));
        assert!(body_is_stub("# 彼得·阿伯拉尔 Peter Abelard\n\n"));
        // 任何实质正文（含二级标题、引用、脚注定义）都不是骨架。
        assert!(!body_is_stub("# 标题\n\n正文第一段。\n"));
        assert!(!body_is_stub("# 标题\n\n## 1. 小节\n"));
        assert!(!body_is_stub(
            "# 标题\n\n> *首次发表于 2023 年 1 月 11 日。*\n"
        ));
        assert!(!body_is_stub("# 标题\n\n[^note]: 脚注定义\n"));
        // 空正文与多行 H1 都不是骨架（前者由构建器缺 H1 报错覆盖）。
        assert!(!body_is_stub(""));
        assert!(!body_is_stub("没有 H1 的一段话。\n"));
        // 纯注释残留不算正文，仍按骨架处理。
        assert!(body_is_stub("# 标题\n\n<!-- 待译 -->\n"));
    }

    fn temp_out(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("sep-builder-unit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let out = root.join("content");
        fs::create_dir_all(&out).expect("创建临时 content");
        out
    }

    #[test]
    fn rejects_section_dir_escape() {
        let out = temp_out("section-escape");
        let dirs = BTreeSet::from([("../escaped".to_string(), "zh".to_string())]);
        let index_dirs = BTreeSet::new();
        let summary = Summary {
            weight: HashMap::new(),
            title: HashMap::new(),
            group_title: HashMap::new(),
        };
        let result = write_sections(&out, &dirs, &index_dirs, &summary);
        assert!(result.is_err(), "越界目录必须被拒绝");
        assert!(!out.parent().unwrap().join("escaped").exists());
        let _ = fs::remove_dir_all(out.parent().unwrap());
    }

    #[test]
    fn section_title_is_toml_escaped() {
        let out = temp_out("section-title");
        let dirs = BTreeSet::from([("aa".to_string(), "zh".to_string())]);
        let index_dirs = BTreeSet::new();
        let summary = Summary {
            weight: HashMap::new(),
            title: HashMap::new(),
            group_title: HashMap::from([("aa".to_string(), "x\"\\\n".to_string())]),
        };
        write_sections(&out, &dirs, &index_dirs, &summary).expect("写 section");
        let text = fs::read_to_string(out.join("aa/_index.md")).expect("读 section");
        assert!(text.contains(r#"title = "x\"\\\n""#), "{text}");
        let _ = fs::remove_dir_all(out.parent().unwrap());
    }

    #[test]
    fn zh_dir_alias_is_toml_escaped() {
        assert_eq!(
            zh_dir_alias_line("aa/bb").expect("普通目录"),
            "aliases = [\"/zh/aa/bb/\"]\n"
        );
        let line = zh_dir_alias_line("a\"b").expect("含引号目录应转义而非报错");
        assert_eq!(line, "aliases = [\"/zh/a\\\"b/\"]\n");
        let parsed: toml::Value = toml::from_str(&line).expect("alias 行必须是合法 TOML");
        let aliases = parsed["aliases"].as_array().expect("aliases 数组");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].as_str(), Some("/zh/a\"b/"));
        for bad in ["../escape", "a\\b", "a\u{0007}b", "/abs", ""] {
            assert!(zh_dir_alias_line(bad).is_err(), "应拒绝目录 {bad:?}");
        }
    }

    #[test]
    fn marks_math_that_needs_isolation() {
        assert!(wrap_math("\\(x + y\\)").contains("class=\"sep-math\""));
        assert!(wrap_math("\\[x_1\\]").contains("sep-math sep-math-display"));
        assert!(wrap_math("$x_1$").contains("class=\"sep-math\""));
        assert_eq!(wrap_math("$x$"), "$x$");
        let out = wrap_math("\\(x\\)");
        assert!(out.contains("&#92;("), "{out}");
        assert!(out.contains("&#92;)"), "{out}");
    }

    #[test]
    fn leaves_escaped_brackets_in_link_labels_alone() {
        let src = "[insolubles \\[= *insolubilia*\\]](../i/insolubles.md)";
        let out = wrap_math(src);
        assert!(!out.contains("sep-math"));
        assert!(out.contains("\\[= *insolubilia*\\]"));
    }

    #[test]
    fn leaves_code_alone() {
        let src = "`\\(x_1\\)`";
        assert_eq!(wrap_math(src), src);
    }

    #[test]
    fn authors_index_normalizes_and_aggregates() {
        let dir = std::env::temp_dir().join(format!("sep-authors-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let reg = dir.join("ren-ming-biao.md");
        fs::write(
            &reg,
            "| 原文 | 别名 | 译法 | 籍属 |\n| --- | --- | --- | --- |\n| Dyck, Corey | — | 科里·戴克 | 美国 |\n| Douven, Igor | — | 伊戈尔·杜文 | 荷兰 |\n| Aczel, Peter | — | Aczel（无通行汉名） | 英国 |\n",
        )
        .unwrap();
        let mut index = AuthorIndex::default();
        index.load_registry(&reg);
        index.record("Dyck, Corey", "词条一", "/1/entry-one/");
        index.record("Corey Dyck", "词条二", "/2/entry-two/");
        index.record("Douven, Igor", "词条一", "/1/entry-one/");
        index.record("Aczel, Peter", "词条三", "/3/entry-three/");
        index.record("Unknown, Person", "词条四", "/4/entry-four/");
        assert_eq!(index.buckets.len(), 4);
        assert_eq!(index.entries.len(), 4);
        let json = index.to_json();
        assert_eq!(json["count"], 4);
        assert_eq!(json["entry_count"], 4);
        let groups = json["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 26, "A–Z 分节必须齐全（含空节）");
        let d = groups.iter().find(|g| g["letter"] == "D").unwrap();
        let dyck = d["authors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == "Corey Dyck")
            .expect("Dyck 应合并为一位作者");
        assert_eq!(dyck["zh"], "科里·戴克");
        assert_eq!(dyck["entries"].as_array().unwrap().len(), 2);
        let a = groups.iter().find(|g| g["letter"] == "A").unwrap();
        assert_eq!(a["authors"][0]["name"], "Peter Aczel");
        assert!(a["authors"][0]["zh"].is_null(), "只有英文括注时不带中文名");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn footnote_ref_inside_bibliography_definition_keeps_note_def() {
        let body = "## References（引用注释）\n\nText (Author 2000)[^author-2000].\n\n[^author-2000]: Author, 2000. See [^note-79].\n\n[^note-79]: Note body.\n";
        let out = transform_references(body, "en", &BuildConfig::default());
        assert!(
            out.contains("[^note-79]:"),
            "文献定义里的脚注引用被误裁：{out}"
        );
    }

    #[test]
    fn wrap_math_leaves_blockquote_table_and_bibliography_list_intact() {
        let body = "## Academic Tools\n\n> <table class=\"vert-top\"><tr><td>x</td></tr></table>\n\n## Other Internet Resources\n\n* Aquinas, *Summa Theologiae*, [Part 1](https://example.com)\n\n$x$\n";
        let out = wrap_math(body);
        assert!(
            out.contains("> <table class=\"vert-top\">"),
            "blockquote table 被转义：{out}"
        );
        assert!(
            out.contains("* Aquinas, *Summa Theologiae*, [Part 1](https://example.com)"),
            "书目列表被转义：{out}"
        );
    }

    #[test]
    fn wrap_math_does_not_swallow_blocks_after_unclosed_display_delimiter() {
        let body = "- Barth, K., 1956, *Church Dogmatics* (Prolegomena, 2)\\[Second Half-Volume]*, trans.\n\n## Academic Tools\n\n> <table class=\"vert-top\"><tr><td>x</td></tr></table>\n\n* Aquinas, *Summa Theologiae*, [Part 1](https://example.com)\n\n[Abelard \\[Abailard\\], Peter](../a/abelard.md) | [x](y.md)\n";
        let out = wrap_math(body);
        assert!(
            out.contains("> <table class=\"vert-top\">"),
            "blockquote table 被转义：{out}"
        );
        assert!(
            out.contains("* Aquinas, *Summa Theologiae*, [Part 1](https://example.com)"),
            "书目列表被转义：{out}"
        );
        assert!(
            out.contains("[Abelard \\[Abailard\\], Peter](../a/abelard.md)"),
            "链接标签被当公式：{out}"
        );
        assert!(
            !out.contains("sep-math-display"),
            "未闭合定界符不应跨段：{out}"
        );
    }

    #[test]
    fn write_authors_uses_wide_layout() {
        let dir = std::env::temp_dir().join(format!("sep-authors-wide-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        write_authors(&dir, &AuthorIndex::default()).unwrap();
        let md = fs::read_to_string(dir.join("authors.md")).unwrap();
        assert!(
            md.contains("layout = \"wide\"\n"),
            "作者页必须走宽版布局：{md}"
        );
        assert!(md.contains("sidebar = false\n"), "保留旧主题回退：{md}");
        let _ = fs::remove_dir_all(&dir);
    }
}
