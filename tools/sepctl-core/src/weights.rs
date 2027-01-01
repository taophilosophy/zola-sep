//! `weights`：开关 → 页面下载量（specs/086 T-28 的数据源）。
//!
//! ## 为什么这张表必须由工具生成
//!
//! "关掉 `math` 能省多少"是个**随时会变的事实**：多引入一个脚本、把某个脚本挪进
//! 另一个开关、换掉 medium-zoom 的实现，都会改变答案。手写一张表，第一次是对的，
//! 之后每一版都在撒谎，而且没人会发现——因为没有任何东西会因此变红。
//!
//! ## 口径：按模板结构，不按手写映射
//!
//! 归属关系**从模板本身读出来**：`partials/scripts.html` 里
//! `{% if math_enabled %}<script … get_url(path='js/math.js') …>{% endif %}`
//! 这一行就是"`math` 开关控制 `js/math.js`"这个事实的唯一出处。扫描器只认这一种写法：
//!
//! * 行内出现 `{% if <X>_enabled %}` 且 X 在 [`SWITCHES`] 登记 → 该行引用的资产记到 X；
//! * 行内没有任何已登记的 `_enabled` 条件 → 记到「基础」（关不掉的那部分）；
//! * 出现**未登记**的 `_enabled` 条件 → 报错。新开关忘了登记，表会静默漏掉一整个开关，
//!   这是本模块唯一需要人跟进的漂移点，所以它必须红。
//!
//! 只统计 `get_url`／`get_hash` 的字面量引用，因此 `mathjax/tex-svg.js` 这类
//! **运行期才加载**的资产（`math.js` 在页面有公式时才 `new URL(...)`）不在表内——
//! 它们不是"每个页面都要下载"的固定开销，混进来会让数字失去意义。
//!
//! ## 体积怎么算
//!
//! 原始字节：优先取 `static/` 下同名文件（Zola 最后复制 static，会覆盖编译产物）；
//! CSS 若无 `static/` 覆盖，且存在 `sass/css/<name>.scss`，用与 Zola 相同的 grass 选项
//! （`OutputStyle::Compressed`）在内存里编译后取产物字节（与线上 `public/css/<name>.css`
//! 一致）。每个文件只计一次：模板里 `get_url(path='x')` 与 `get_hash(path='x')` 会同时
//! 引用同一资产，重复引用不能重复累计。
//! gzip 用单文件独立压缩（`flate2`，best 级别）。这不是 HTTP 的实测传输量
//! （不含头、不含 h2 帧、不含 TLS），但用于"哪个开关更贵"的横向比较与预算跟踪足够，
//! 且完全可复现。

use crate::Error;
use crate::format::Finding;
use crate::sitemetrics::gzip_bytes;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

/// 已登记的开关：条件变量名 → 对外展示名。
///
/// 只登记"会带出静态资产"的开关。`breadcrumbs`／`outline` 之类只改 HTML 结构，
/// 不改变下载量，列进表里只会让读者以为它们有成本。
pub const SWITCHES: &[(&str, &str)] = &[
    ("math_enabled", "math"),
    ("lightbox_enabled", "lightbox"),
    ("copy_code_enabled", "copy_code"),
    ("search_enabled", "pagefind"),
];

/// 只决定**属性**、不决定"资源是否出现"的局部条件。
///
/// `head-assets.html` 的 `{% if integrity_attr_on %}…{% endif %}` 包的是
/// `integrity="sha384-…"` 这一小段属性：样式表无论如何都会输出，只是带不带 SRI。
/// 把它当开关会让 8 个 CSS 全部"无归属"，而它又不是用户可配的开关（值来自
/// `[extra.sep].integrity`，且模板内部的变量名不在 `sep.setting` 的三级覆盖里）。
/// 这类条件在归属判定里当作**透明**：跳过它，继续看外层条件。
pub const ATTRIBUTE_ONLY_CONDITIONS: &[&str] = &["integrity_attr_on"];

/// 一组资产的体积。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Weight {
    /// 原始字节。
    pub bytes: u64,
    /// gzip 后字节。
    pub gzip: u64,
    /// 涉及的文件（posix 相对 `static/`），已去重排序。
    pub files: Vec<String>,
}

impl Weight {
    fn add(&mut self, path: &str, bytes: u64, gzip: u64) {
        self.bytes = self.bytes.saturating_add(bytes);
        self.gzip = self.gzip.saturating_add(gzip);
        if !self.files.iter().any(|existing| existing == path) {
            self.files.push(path.to_string());
            self.files.sort();
        }
    }

    /// `1.2 KB / gzip 0.4 KB`。
    #[must_use]
    pub fn render(&self) -> String {
        format!("{:.1} / {:.1}", kb(self.bytes), kb(self.gzip))
    }
}

/// 把 `u64` 精确转成 `f64`（经十进制字符串解析，结果与标准转换一致且无 `as` 截断）。
fn u64_to_f64(value: u64) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

fn kb(bytes: u64) -> f64 {
    (u64_to_f64(bytes) / 1024.0 * 10.0).round() / 10.0
}

/// 一张表的一行。
#[derive(Debug, Clone)]
pub struct Row {
    /// 开关名（`base` 为不可关闭的基础部分）。
    pub name: String,
    /// 该开关控制的 JS。
    pub js: Weight,
    /// 该开关控制的 CSS。
    pub css: Weight,
}

/// 一次测量的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 表行（`base` 在前，其余按登记顺序）。
    pub rows: Vec<Row>,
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

/// 量一遍开关与资产的关系。
///
/// # Errors
///
/// 读取模板或静态资产、gzip 压缩失败时返回错误。
pub fn measure(root: &Path) -> Result<Report, Error> {
    let static_dir = root.join("static");
    let mut report = Report::default();
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let insert = |name: &str, rows: &mut BTreeMap<String, Row>| {
        rows.entry(name.to_string()).or_insert_with(|| Row {
            name: name.to_string(),
            js: Weight::default(),
            css: Weight::default(),
        });
    };
    insert("base", &mut rows);

    let partials = root.join("templates").join("partials");
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for name in ["scripts.html", "head-assets.html"] {
        let path = partials.join(name);
        if !path.is_file() {
            continue;
        }
        let label = format!("templates/partials/{name}");
        let text = std::fs::read_to_string(&path).map_err(|error| Error::io(&path, error))?;
        for (line, raw, switch) in references_with_switch(&text) {
            if let Some(variable) = &switch
                && !SWITCHES.iter().any(|(known, _)| known == variable)
                && !ATTRIBUTE_ONLY_CONDITIONS.contains(&variable.as_str())
            {
                report.findings.push(
                    Finding::error(
                        format!("weights/unregistered-switch:{label}:{line}"),
                        format!(
                            "{label}:{line} 用了未登记的开关键 {variable}；先把它加进 weights::SWITCHES，否则体积表会漏掉整组资产"
                        ),
                    )
                    .at_path(&label)
                    .at_line(u32::try_from(line).unwrap_or(u32::MAX)),
                );
            }
            let owner = match &switch {
                Some(variable) => SWITCHES
                    .iter()
                    .find(|(known, _)| *known == *variable)
                    .map_or_else(|| "base".to_string(), |(_, name)| (*name).to_string()),
                None => "base".to_string(),
            };
            insert(&owner, &mut rows);
            // `get_url(path='x')` 与 `get_hash(path='x')` 会同时引用同一资产：按
            // (owner, 路径) 去重，只计量一次；同一资产在不同开关下仍各归属一次。
            if !seen.insert((owner.clone(), raw.clone())) {
                continue;
            }
            let data = match load_asset(root, &static_dir, &raw) {
                Ok(data) => data,
                Err(error) => {
                    let code = match error {
                        AssetError::Missing(_) => "weights/missing-asset",
                        AssetError::SassCompile(_) => "weights/sass-compile",
                    };
                    report.findings.push(
                        Finding::error(
                            format!("{code}:{label}:{line}"),
                            format!("{label}:{line} {error}"),
                        )
                        .at_path(&label)
                        .at_line(u32::try_from(line).unwrap_or(u32::MAX)),
                    );
                    continue;
                }
            };
            let bytes = u64::try_from(data.len()).unwrap_or(u64::MAX);
            let gzip = gzip_bytes(&data).map_err(Error::Other)?;
            let Some(row) = rows.get_mut(&owner) else {
                continue;
            };
            if raw.starts_with("js/") {
                row.js.add(&raw, bytes, gzip);
            } else if raw.starts_with("css/") {
                row.css.add(&raw, bytes, gzip);
            }
            // 其余前缀（字体等）不属"开关成本"，忽略。
        }
    }

    // 顺序：base 在前，其余按 SWITCHES 的登记顺序，未出现的开关也给一行（显示 0）。
    report.rows.push(rows.remove("base").unwrap_or_else(|| Row {
        name: "base".to_string(),
        js: Weight::default(),
        css: Weight::default(),
    }));
    for (_, name) in SWITCHES {
        let key = (*name).to_string();
        if let Some(row) = rows.remove(&key) {
            report.rows.push(row);
        } else {
            report.rows.push(Row {
                name: (*name).to_string(),
                js: Weight::default(),
                css: Weight::default(),
            });
        }
    }
    Ok(report)
}

/// 资产读取失败原因：区分“文件缺失/非法路径”与“SCSS 编译失败”，便于门禁给出不同错误码。
enum AssetError {
    Missing(String),
    SassCompile(String),
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(message) | Self::SassCompile(message) => f.write_str(message),
        }
    }
}

/// 校验并规范化模板里的相对资产路径：拒绝绝对路径、反斜杠、`.`/`..` 分量。
fn clean_relative(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\\') {
        return None;
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// 取一条静态引用的真实产物字节：先读 `static/`（Zola 最后复制 static，覆盖 Sass 编译产物），
/// 不存在时对 `css/x.css` 用 `sass/css/x.scss` 按 Zola 的 grass 选项（`OutputStyle::Compressed`）
/// 编译；行尾归一化避免 LF／CRLF 让不同机器量出两个值（见 `sitemetrics::read_uniform` 的注释）。
fn load_asset(root: &Path, static_dir: &Path, raw: &str) -> Result<Vec<u8>, AssetError> {
    let Some(rel) = clean_relative(raw) else {
        return Err(AssetError::Missing(format!(
            "资产路径非法（含 ..、.、反斜杠或为绝对路径）：{raw}"
        )));
    };
    let static_path = static_dir.join(&rel);
    if static_path.is_file() {
        return crate::sitemetrics::read_uniform(&static_path).map_err(|_| {
            AssetError::Missing(format!("引用的 static/{raw} 无法读取，体积无法计量"))
        });
    }
    if let Some(stem) = raw
        .strip_prefix("css/")
        .and_then(|value| value.strip_suffix(".css"))
        && let Some(stem_rel) = clean_relative(stem)
    {
        let sass_rel = format!("css/{stem}.scss");
        let descriptors = stem_rel.to_string_lossy().replace('\\', "/");
        let sass_path = root
            .join("sass")
            .join("css")
            .join(format!("{descriptors}.scss"));
        if sass_path.is_file() {
            let options = grass::Options::default().style(grass::OutputStyle::Compressed);
            return grass::from_path(&sass_path, &options)
                .map(String::into_bytes)
                .map_err(|error| {
                    AssetError::SassCompile(format!(
                        "sass/{sass_rel} 编译失败，体积无法计量：{error}"
                    ))
                });
        }
        return Err(AssetError::Missing(format!(
            "引用的 static/{raw} 与 sass/css/{stem}.scss 均不存在，体积无法计量"
        )));
    }
    Err(AssetError::Missing(format!(
        "引用的 static/{raw} 不存在，体积无法计量"
    )))
}

/// 渲染成 markdown 表（写进 `content/docs/reference.md` 的标记段内）。
#[must_use]
pub fn render_table(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(
        "| 开关 | 控制的 JS（原始 / gzip，KB） | 控制的 CSS（原始 / gzip，KB） | 文件 |\n",
    );
    out.push_str("| ---- | ---- | ---- | ---- |\n");
    for row in &report.rows {
        let label = if row.name == "base" {
            "**基础**（不可关）".to_string()
        } else {
            format!("`{}`", row.name)
        };
        let files = {
            let mut all: Vec<&str> = Vec::new();
            all.extend(row.js.files.iter().map(String::as_str));
            all.extend(row.css.files.iter().map(String::as_str));
            if all.is_empty() {
                "—".to_string()
            } else {
                all.iter()
                    .map(|file| format!("`{file}`"))
                    .collect::<Vec<_>>()
                    .join("、")
            }
        };
        let _ = writeln!(
            out,
            "| {label} | {} | {} | {files} |",
            row.js.render(),
            row.css.render()
        );
    }
    out
}

/// 标记段起止（与 E16 的扩展契约段同构，便于 `--update-*` 统一处理）。
pub const WEIGHTS_START: &str = "<!-- switch-weights:start -->";
/// 标记段结束。
pub const WEIGHTS_END: &str = "<!-- switch-weights:end -->";

/// 定位标记段；缺任一标记返回 `None`。
#[must_use]
pub fn weights_section(text: &str) -> Option<&str> {
    let start = text.find(WEIGHTS_START)?.checked_add(WEIGHTS_START.len())?;
    let rest = &text[start..];
    let end = rest.find(WEIGHTS_END)?;
    Some(&rest[..end])
}

/// 一行的字面量静态引用 `(行号, 路径)`；与 `assets` 模块同口径（前导 `/` 归一、跳过拼接）。
#[must_use]
pub fn literal_references(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let Some(ref_pat) = reference_re() else {
        return out;
    };
    for captures in ref_pat.captures_iter(text) {
        let Some(quoted) = captures.get(1).or_else(|| captures.get(2)) else {
            continue;
        };
        let Some(whole) = captures.get(0) else {
            continue;
        };
        if text[whole.end()..].trim_start().starts_with('~') {
            continue;
        }
        let path = quoted.as_str().trim_start_matches('/');
        if path.is_empty() || path.ends_with('/') {
            continue;
        }
        let line = text[..whole.start()].lines().count().max(1);
        out.push((line, path.to_string()));
    }
    out
}

/// 第 `line` 行（1 起）里出现的全部 `{% if <X>_enabled %}` 的 X。
#[must_use]
pub fn enabled_conditions(text: &str, line: usize) -> Vec<String> {
    let Some(source) = text.lines().nth(line.saturating_sub(1)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(cond_pat) = condition_re() else {
        return out;
    };
    for captures in cond_pat.captures_iter(source) {
        let Some(name) = captures.get(1) else {
            continue;
        };
        let variable = name.as_str();
        if let Some(stripped) = variable.strip_suffix("_enabled")
            && !stripped.is_empty()
            && !out.iter().any(|existing| existing == variable)
        {
            out.push(variable.to_string());
        }
    }
    out
}

/// 引用 + 它所在的条件块（`(行号, 路径, 开关变量)`）。
///
/// 为什么不逐行看：`{% if lightbox_enabled %}` 的块体常常跨多行——
/// `scripts.html` 里 `medium-zoom.min.js` 与 `zoom.js` 都在同一个块内，但只有第一行
/// 与条件同行。逐行扫会把第二行判成"基础"，表上就少算一个文件（实测：第一版把
/// `js/zoom.js` 记进了基础部分）。所以这里按**字节位置**推进，维护一个条件栈：
/// 遇到 `{% if X %}` 入栈、`{% endif %}` 出栈，命中引用时取栈顶（最近的开关条件）。
/// 单行内的 `{% if %}…{% endif %}` 也因按位置推进而正确：引用落在入栈之后、出栈之前。
#[must_use]
pub fn references_with_switch(text: &str) -> Vec<(usize, String, Option<String>)> {
    enum Event {
        Open(Option<String>),
        Close,
        Reference(String),
    }
    let Some(tag_pat) = tag_re() else {
        return Vec::new();
    };
    let Some(cond_pat) = condition_re() else {
        return Vec::new();
    };
    let Some(ref_pat) = reference_re() else {
        return Vec::new();
    };
    let mut events: Vec<(usize, Event)> = Vec::new();
    for token in tag_pat.find_iter(text) {
        let tag = token.as_str();
        if tag.starts_with("{% endif") || tag.starts_with("{%- endif") {
            events.push((token.start(), Event::Close));
        } else if let Some(captures) = cond_pat.captures(tag) {
            let variable = captures.get(1).map(|matched| matched.as_str().to_string());
            events.push((token.start(), Event::Open(variable)));
        }
    }
    for captures in ref_pat.captures_iter(text) {
        let Some(quoted) = captures.get(1).or_else(|| captures.get(2)) else {
            continue;
        };
        let Some(whole) = captures.get(0) else {
            continue;
        };
        if text[whole.end()..].trim_start().starts_with('~') {
            continue;
        }
        let path = quoted.as_str().trim_start_matches('/');
        if path.is_empty() || path.ends_with('/') {
            continue;
        }
        events.push((whole.start(), Event::Reference(path.to_string())));
    }
    events.sort_by_key(|(offset, _)| *offset);

    let mut out = Vec::new();
    let mut stack: Vec<Option<String>> = Vec::new();
    for (offset, event) in events {
        match event {
            Event::Open(variable) => stack.push(variable),
            Event::Close => {
                stack.pop();
            }
            Event::Reference(path) => {
                let line = text[..offset].lines().count().max(1);
                // 属性类条件对下载量透明：跳过它继续找外层开关。
                let switch = stack
                    .iter()
                    .rev()
                    .filter_map(Clone::clone)
                    .find(|variable| !ATTRIBUTE_ONLY_CONDITIONS.contains(&variable.as_str()));
                out.push((line, path, switch));
            }
        }
    }
    out
}

fn tag_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{%[^%]*%\}").ok()).as_ref()
}

fn reference_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?:get_url|get_hash)\s*\(\s*path\s*=\s*'([^'"{}~%]+)'|(?:get_url|get_hash)\s*\(\s*path\s*=\s*"([^'"{}~%]+)""#,
        )
        .ok()
    })
    .as_ref()
}

fn condition_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{%-?\s*if\s+(?:not\s+)?([A-Za-z0-9_]+)").ok())
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一个最小主题骨架：两个开关 + 一段基础脚本。
    fn scaffold(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "sepctl-weights-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(root.join("templates/partials")).expect("建模板");
        std::fs::create_dir_all(root.join("static/js")).expect("建 static");
        std::fs::create_dir_all(root.join("static/css")).expect("建 css");
        std::fs::write(root.join("static/js/theme.js"), "x".repeat(1000)).expect("写 theme.js");
        std::fs::write(root.join("static/js/math.js"), "y".repeat(300)).expect("写 math.js");
        std::fs::write(root.join("static/js/zoom.js"), "z".repeat(0)).expect("写 zoom.js");
        std::fs::write(root.join("static/css/base.css"), "b".repeat(500)).expect("写 base.css");
        root
    }

    #[test]
    fn attributes_assets_to_registered_switches() {
        let root = scaffold("attr");
        std::fs::write(
            root.join("templates/partials/scripts.html"),
            concat!(
                "<script src=\"{{ get_url(path='js/theme.js') }}\"></script>\n",
                "{% if math_enabled %}<script src=\"{{ get_url(path='js/math.js') }}\"></script>{% endif %}\n",
                "{% if lightbox_enabled %}<script src=\"{{ get_url(path='js/zoom.js') }}\"></script>{% endif %}\n",
            ),
        )
        .expect("写脚本模板");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\">\n",
        )
        .expect("写 head 模板");

        let report = measure(&root).expect("测量");
        assert!(!report.has_errors(), "{:?}", report.findings);
        let base = report
            .rows
            .iter()
            .find(|row| row.name == "base")
            .expect("有 base 行");
        assert_eq!(base.js.bytes, 1000);
        assert_eq!(base.css.bytes, 500);
        let math = report
            .rows
            .iter()
            .find(|row| row.name == "math")
            .expect("有 math 行");
        assert_eq!(math.js.bytes, 300);
        assert_eq!(math.js.files, vec!["js/math.js".to_string()]);
        let lightbox = report
            .rows
            .iter()
            .find(|row| row.name == "lightbox")
            .expect("有 lightbox 行");
        assert_eq!(lightbox.js.bytes, 0, "0 字节文件也应出现在行里");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn measures_compiled_sass_when_static_css_absent() {
        let root = scaffold("sass");
        std::fs::remove_file(root.join("static/css/base.css")).expect("删 static css");
        std::fs::create_dir_all(root.join("sass/css")).expect("建 sass");
        std::fs::write(
            root.join("sass/css/base.scss"),
            "$w: 10px;\n.base { width: $w; }\n",
        )
        .expect("写 scss");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\">\n",
        )
        .expect("写 head 模板");
        let report = measure(&root).expect("测量");
        assert!(!report.has_errors(), "{:?}", report.findings);
        let base = report
            .rows
            .iter()
            .find(|row| row.name == "base")
            .expect("有 base 行");
        assert!(base.css.bytes > 0, "应量到编译后的 CSS 字节");
        assert_eq!(base.css.files, vec!["css/base.css".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_get_url_and_get_hash_counted_once() {
        let root = scaffold("dedupe");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            concat!(
                "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\" ",
                "integrity=\"{{ get_hash(path='css/base.css') }}\">\n",
            ),
        )
        .expect("写 head 模板");
        let report = measure(&root).expect("测量");
        assert!(!report.has_errors(), "{:?}", report.findings);
        let base = report
            .rows
            .iter()
            .find(|row| row.name == "base")
            .expect("有 base 行");
        assert_eq!(
            base.css.bytes, 500,
            "同一资产被 get_url + get_hash 引用只计一次"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn static_css_overrides_sass_in_weights() {
        let root = scaffold("static-first");
        std::fs::create_dir_all(root.join("sass/css")).expect("建 sass");
        std::fs::write(root.join("sass/css/base.scss"), "a { width: 1px; }\n").expect("写 scss");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\">\n",
        )
        .expect("写 head 模板");
        let report = measure(&root).expect("测量");
        let base = report
            .rows
            .iter()
            .find(|row| row.name == "base")
            .expect("有 base 行");
        assert_eq!(
            base.css.bytes, 500,
            "Zola 最后复制 static，静态 CSS 覆盖 Sass 产物"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sass_compile_error_uses_separate_code() {
        let root = scaffold("sass-err");
        std::fs::remove_file(root.join("static/css/base.css")).expect("删 static css");
        std::fs::create_dir_all(root.join("sass/css")).expect("建 sass");
        std::fs::write(root.join("sass/css/base.scss"), ".x { color: $missing; }\n")
            .expect("写坏 scss");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\">\n",
        )
        .expect("写 head 模板");
        let report = measure(&root).expect("测量");
        assert!(report.has_errors(), "{:?}", report.findings);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code.starts_with("weights/sass-compile")),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_relative_path_is_rejected() {
        let root = scaffold("traversal");
        std::fs::write(root.join("evil.css"), "x").expect("写根目录诱饵");
        std::fs::write(
            root.join("templates/partials/head-assets.html"),
            "<link rel=\"stylesheet\" href=\"{{ get_url(path='css/../../evil.css') }}\">\n",
        )
        .expect("写 head 模板");
        let report = measure(&root).expect("测量");
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code.contains("missing-asset")),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unregistered_switch_is_an_error() {
        let root = scaffold("unreg");
        std::fs::write(
            root.join("templates/partials/scripts.html"),
            "{% if toc_enabled %}<script src=\"{{ get_url(path='js/theme.js') }}\"></script>{% endif %}\n",
        )
        .expect("写模板");
        let report = measure(&root).expect("测量");
        assert!(report.has_errors(), "{:?}", report.findings);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code.contains("unregistered-switch")),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_asset_is_an_error() {
        let root = scaffold("miss");
        std::fs::write(
            root.join("templates/partials/scripts.html"),
            "{% if math_enabled %}<script src=\"{{ get_url(path='js/gone.js') }}\"></script>{% endif %}\n",
        )
        .expect("写模板");
        let report = measure(&root).expect("测量");
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code.contains("missing-asset")),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rows_are_ordered_base_first_then_registered() {
        let root = scaffold("order");
        std::fs::write(
            root.join("templates/partials/scripts.html"),
            "<script src=\"{{ get_url(path='js/theme.js') }}\"></script>\n",
        )
        .expect("写模板");
        let report = measure(&root).expect("测量");
        assert_eq!(report.rows[0].name, "base");
        let names: Vec<&str> = report.rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["base", "math", "lightbox", "copy_code", "pagefind"]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn multi_line_switch_block_keeps_its_body_attributed() {
        // 块体跨行：`zoom.js` 与条件不同行，仍须归到 lightbox（第一版判成基础，实测）。
        let text = concat!(
            "{% if lightbox_enabled %}<script src=\"{{ get_url(path='js/medium-zoom.min.js') }}\"></script>\n",
            "<script src=\"{{ get_url(path='js/zoom.js') }}\"></script>{% endif %}\n",
        );
        let refs = references_with_switch(text);
        assert_eq!(refs.len(), 2, "{refs:?}");
        assert_eq!(refs[0].2.as_deref(), Some("lightbox_enabled"));
        assert_eq!(refs[1].2.as_deref(), Some("lightbox_enabled"));
        assert_eq!(refs[1].1, "js/zoom.js");
        assert_eq!(refs[1].0, 2, "第二行引用应报第 2 行");
    }

    #[test]
    fn nested_blocks_use_the_innermost_switch() {
        let text = concat!(
            "{% if math_enabled %}\n",
            "{% if lightbox_enabled %}<script src=\"{{ get_url(path='js/zoom.js') }}\"></script>{% endif %}\n",
            "{% endif %}\n",
        );
        let refs = references_with_switch(text);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].2.as_deref(), Some("lightbox_enabled"));
    }

    #[test]
    fn attribute_only_condition_is_transparent() {
        // `{% if integrity_attr_on %}integrity="…"{% endif %}` 只决定属性，
        // 不能让整张样式表失去归属（实测：第一版把 8 个 CSS 全判成未登记开关）。
        let text = "{% if integrity_attr_on %}<link rel=\"stylesheet\" href=\"{{ get_url(path='css/base.css') }}\" integrity=\"x\">{% endif %}\n";
        let refs = references_with_switch(text);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].2, None, "属性条件应透明，落到基础");
    }

    #[test]
    fn section_markers_are_locatable() {
        let text = format!("前言\n{WEIGHTS_START}\n| a |\n{WEIGHTS_END}\n后记\n");
        assert_eq!(weights_section(&text).map(str::trim), Some("| a |"));
    }
}
