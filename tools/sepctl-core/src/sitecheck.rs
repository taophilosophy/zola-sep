//! 站点产物检查（主题 `sepctl` 通用能力）：
//!   * `eager-first-image`：每页正文第一张图 `loading=lazy` → `loading=eager`（幂等）；
//!   * `smoke`：数据驱动的烟雾断言（`[[case]] path/contains/absent`）；
//!   * `linkcheck`：渲染后 HTML 的站内链接与锚点检查（`zola check` 不覆盖的部分）；
//!   * `purge`：清理只供构建期 `load_data` 读取的数据文件（`toc.*.json` / `sidebar*.json`）。
//!
//! 全部逻辑在 core，cmd 只负责参数/输出/退出码。

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use url::Url;

// ---------------------------------------------------------------------------
// eager-first-image
// ---------------------------------------------------------------------------

/// 把每页正文（`data-pagefind-body` 之后）第一张图的 `loading=lazy` 改成 eager。
#[must_use]
pub fn fix_page(html: &str) -> String {
    let Some(body) = html.find("data-pagefind-body") else {
        return html.to_string();
    };
    let Some((start, end)) = find_img_tag(html, body) else {
        return html.to_string();
    };
    let tag = &html[start..end];
    if !tag.contains("loading=lazy") && !tag.contains("loading=\"lazy\"") {
        return html.to_string();
    }
    let new_tag = tag
        .replace("loading=lazy", "loading=eager")
        .replace("loading=\"lazy\"", "loading=\"eager\"");
    format!("{}{}{}", &html[..start], new_tag, &html[end..])
}

fn find_img_tag(s: &str, from: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut i = from;
    while i.saturating_add(3) < b.len() {
        if b.get(i) == Some(&b'<')
            && b.get(i.saturating_add(1))
                .is_some_and(|c| c.eq_ignore_ascii_case(&b'i'))
            && b.get(i.saturating_add(2))
                .is_some_and(|c| c.eq_ignore_ascii_case(&b'm'))
            && b.get(i.saturating_add(3))
                .is_some_and(|c| c.eq_ignore_ascii_case(&b'g'))
        {
            let after = i.saturating_add(4);
            let boundary = b.get(after).is_none_or(|c| !is_word_byte(*c));
            if boundary {
                let gt = b.get(after..)?.iter().position(|&c| c == b'>')?;
                return Some((i, after.saturating_add(gt).saturating_add(1)));
            }
        }
        i = i.saturating_add(1);
    }
    None
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// 对 `root` 下全部 HTML 执行 [`fix_page`]，返回（页面总数, 改动数）。
///
/// # Errors
///
/// 目录缺失、遍历失败、读写文件失败时返回错误文本。
pub fn eager_first_image(root: &Path) -> Result<(usize, usize), String> {
    if !root.is_dir() {
        return Err(format!("目录不存在: {}", root.display()));
    }
    let mut htmls = Vec::new();
    collect_by_extension(root, "html", &mut htmls)?;
    htmls.sort();
    let mut changed = 0usize;
    for path in &htmls {
        let text =
            fs::read_to_string(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
        let fixed = fix_page(&text);
        if fixed != text {
            fs::write(path, fixed).map_err(|e| format!("写入失败 {}: {e}", path.display()))?;
            changed = changed.saturating_add(1);
        }
    }
    Ok((htmls.len(), changed))
}

fn collect_by_extension(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败 {}: {e}", dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat 失败 {}: {e}", path.display()))?;
        if meta.is_dir() {
            collect_by_extension(&path, ext, out)?;
        } else if meta.is_file()
            && path
                .extension()
                .is_some_and(|e| e == std::ffi::OsStr::new(ext))
        {
            out.push(path);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// purge（构建期数据文件）
// ---------------------------------------------------------------------------

/// 判定文件名是否为"只给构建期读"的数据文件。
///
/// 主题的侧栏 TOC 走 `load_data`（`toc.json` / `toc.<lang>.json` /
/// `toc.doc.<key>.<lang>.json` / `toc.catalog.<key>.<lang>.json` 以及 1.x 兼容的
/// `sidebar*.json`）。`load_data` 的搜索路径包含站点 `content/` 与输出目录，
/// 所以 `zola build` 会把这些 JSON **原样复制进 `public/`**；渲染完成后它们
/// 对访客毫无用处，却会被 GitHub Pages 当成公开文件（实测 `toc.doc.a.zh.json`
/// 单文件 58 KB、全站 115 个约 11 MB，线上均返回 200）。
fn is_build_only_asset(name: &str) -> bool {
    if name.strip_suffix(".json").is_none() {
        return false;
    }
    // `toc.json` 本身也以 `toc.` 开头，同一条件即覆盖全部形态。
    // `authors.json` 是作者单页（T-15）的构建期聚合数据，同样只供 load_data 读取。
    name.starts_with("toc.") || name.starts_with("sidebar") || name == "authors.json"
}

/// 删除 `root` 下全部构建期数据文件，返回被删的相对路径（`/` 分隔、排序、去重）。
///
/// 安全约束：
/// * 只处理**普通文件**（`symlink_metadata` 判定）：遇到符号链接直接报错，
///   既不跟随也不删除——产物中出现链接本身即异常，跟随可能把删除带出 `root`；
/// * 遍历只进入真实目录，不越过 `root`；
/// * 逐个 `remove_file`，不用 `remove_dir_all`（目录绝不在清理范围内）。
///
/// # Errors
///
/// 产物目录缺失、含符号链接、遍历或删除失败时返回错误文本。
pub fn purge_build_only_assets(root: &Path) -> Result<Vec<String>, String> {
    if !root.is_dir() {
        return Err(format!("缺少产物目录: {}", root.display()));
    }
    let mut removed = Vec::new();
    purge_inner(root, root, &mut removed)?;
    removed.sort_unstable();
    removed.dedup();
    Ok(removed)
}

fn purge_inner(root: &Path, dir: &Path, removed: &mut Vec<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败 {}: {e}", dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat 失败 {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "产物含符号链接，拒绝清理（不跟随、不删除）: {}",
                path.display()
            ));
        }
        if meta.is_dir() {
            purge_inner(root, &path, removed)?;
        } else if meta.is_file() {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !is_build_only_asset(name) {
                continue;
            }
            fs::remove_file(&path).map_err(|e| format!("删除失败 {}: {e}", path.display()))?;
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("路径不在产物目录内 {}: {e}", path.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            removed.push(rel);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// smoke
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
struct SmokeCase {
    #[serde(default)]
    path: String,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    absent: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct SmokeFile {
    #[serde(default)]
    case: Vec<SmokeCase>,
}

/// 数据驱动烟雾断言：每条 case 的 path 命中文件并检查 contains / absent。
///
/// # Errors
///
/// 读取或解析 smoke 用例文件失败时返回错误文本。
pub fn check_smoke(root: &Path, cases_path: &Path) -> Result<(usize, Vec<String>), String> {
    let text = fs::read_to_string(cases_path)
        .map_err(|e| format!("读取 {} 失败: {e}", cases_path.display()))?;
    let file: SmokeFile =
        toml::from_str(&text).map_err(|e| format!("解析 {} 失败: {e}", cases_path.display()))?;
    let mut errors = Vec::new();
    for case in &file.case {
        let rel = case.path.trim_start_matches('/');
        // 路径解析：空路径＝首页；明确指向文件的（尾部不是 `/` 且直接命中文件，或
        // 以 `.html` 结尾）按文件读；其余按目录拼 `index.html`。支持 `.xml` 等非 HTML
        // 产物（如 `/sitemap.xml`），否则 smoke 无法断言 sitemap 内容。
        let target = if rel.is_empty() {
            root.join("index.html")
        } else if rel.ends_with('/') {
            root.join(rel).join("index.html")
        } else {
            let direct = root.join(rel);
            if direct.is_file() || rel.strip_suffix(".html").is_some() {
                direct
            } else {
                direct.join("index.html")
            }
        };
        if !target.is_file() {
            errors.push(format!("{} 不存在（smoke 目标）", target.display()));
            continue;
        }
        let content = fs::read_to_string(&target)
            .map_err(|e| format!("读取 {} 失败: {e}", target.display()))?;
        for needle in &case.contains {
            if !content.contains(needle.as_str()) {
                errors.push(format!("{} 缺少标记 {needle:?}", case.path));
            }
        }
        for needle in &case.absent {
            if content.contains(needle.as_str()) {
                errors.push(format!("{} 不应出现标记 {needle:?}", case.path));
            }
        }
    }
    Ok((file.case.len(), errors))
}

// ---------------------------------------------------------------------------
// linkcheck
// ---------------------------------------------------------------------------

/// `linkcheck` 的结果汇总。
pub struct LinkcheckReport {
    /// 检查的页面数。
    pub pages: usize,
    /// 检查的链接数。
    pub links: usize,
    /// 按忽略表跳过的断链数。
    pub ignored: usize,
    /// 断链明细：（页面 URL、原始链接、原因）。
    pub broken: Vec<(String, String, &'static str)>,
}

/// 校验 `root` 下全部 HTML 的站内链接与锚点。
///
/// # Errors
///
/// 遍历目录、读取页面或收集 HTML 失败时返回错误文本。
pub fn linkcheck(root: &Path, ignore_path: &Path) -> Result<LinkcheckReport, String> {
    linkcheck_with_base(root, ignore_path, None)
}

/// 读站点配置的 `[link_checker]` 跳过表（与 `zola check` 共用同一份配置，单一事实源）：
/// 返回 `(skip_prefixes, skip_anchor_prefixes)`；配置文件按 `zola.toml` → `config.toml` 解析。
/// 精确到「页|链接」的豁免仍走 `tools/linkcheck-ignore.txt`（带原因注释）。
#[must_use]
pub fn link_checker_skips(config_root: &Path) -> (Vec<String>, Vec<String>) {
    for name in ["zola.toml", "config.toml"] {
        let path = config_root.join(name);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = toml::from_str::<toml::Value>(&text) else {
            continue;
        };
        let Some(lc) = value.get("link_checker") else {
            continue;
        };
        let get = |key: &str| -> Vec<String> {
            lc.get(key)
                .and_then(toml::Value::as_array)
                .map_or_default(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
        };
        return (get("skip_prefixes"), get("skip_anchor_prefixes"));
    }
    (Vec::new(), Vec::new())
}

/// 带可选 `base_url` 的 linkcheck：站点部署在子路径时，站内根相对链接与同源绝对
/// 链接必须带 base 路径前缀（否则浏览器会解析到域名根而 404），校验前把前缀剥掉
/// 再映射到 `public/` 文件系统。
///
/// # Errors
///
/// 遍历目录、读取页面或收集 HTML 失败时返回错误文本。
pub fn linkcheck_with_base(
    root: &Path,
    ignore_path: &Path,
    base_url: Option<&str>,
) -> Result<LinkcheckReport, String> {
    linkcheck_full(root, ignore_path, base_url, &[], &[])
}

/// 完整版 linkcheck：额外应用站点 `[link_checker]` 的 `skip_prefixes`／
/// `skip_anchor_prefixes`（与 `zola check` 同口径；由 `link_checker_skips` 读出）。
///
/// # Errors
///
/// 遍历目录、读取页面、忽略表或 canonicalize 站点根失败时返回错误文本。
#[allow(
    clippy::too_many_lines,
    reason = "链接分类、路径归一化与锚点缓存共用同一遍历状态，拆分反而增加参数传递"
)]
pub fn linkcheck_full(
    root: &Path,
    ignore_path: &Path,
    base_url: Option<&str>,
    skip_prefixes: &[String],
    skip_anchor_prefixes: &[String],
) -> Result<LinkcheckReport, String> {
    let (base_host, base_path) = base_parts(base_url);
    let mut ignored: HashSet<(String, String)> = HashSet::new();
    if ignore_path.is_file() {
        let text = fs::read_to_string(ignore_path)
            .map_err(|e| format!("读取忽略表失败 {}: {e}", ignore_path.display()))?;
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty()
                && !line.starts_with('#')
                && let Some((page, raw)) = line.split_once('|')
            {
                ignored.insert((page.trim().to_string(), raw.trim().to_string()));
            }
        }
    }

    let mut pages = Vec::new();
    collect_by_extension(root, "html", &mut pages)?;
    pages.sort();
    let root_canon = fs::canonicalize(root)
        .map_err(|e| format!("无法解析站点根目录 {}: {e}", root.display()))?;

    let mut id_cache: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut broken: Vec<(String, String, &'static str)> = Vec::new();
    let mut checked = 0usize;

    for page in &pages {
        let page_url = url_of(root, page)?;
        let text =
            fs::read_to_string(page).map_err(|e| format!("读取失败 {}: {e}", page.display()))?;
        for link in attr_values(&text, &["href", "src"]) {
            let raw = link.trim().to_string();
            if skip_prefixes.iter().any(|p| raw.starts_with(p.as_str())) {
                continue;
            }
            if raw.starts_with('#')
                && skip_anchor_prefixes
                    .iter()
                    .any(|p| raw.starts_with(p.as_str()))
            {
                continue;
            }
            if raw.is_empty() || raw.starts_with('#') {
                if raw.starts_with('#') && raw.len() > 1 {
                    checked = checked.saturating_add(1);
                    let frag = percent_decode(&raw[1..]);
                    if !id_cache.contains_key(page) {
                        let ids: HashSet<String> =
                            attr_values(&text, &["id"]).into_iter().collect();
                        id_cache.insert(page.clone(), ids);
                    }
                    if let Some(ids) = id_cache.get(page)
                        && !ids.contains(&frag)
                    {
                        broken.push((page_url.clone(), raw, "锚点不存在"));
                    }
                }
                continue;
            }
            if raw.starts_with('?') {
                continue;
            }
            if raw.contains('{') || raw.contains('}') {
                continue;
            }
            let lower = raw.to_ascii_lowercase();
            let target_raw = if lower.starts_with("http://") || lower.starts_with("https://") {
                let Ok(url) = Url::parse(&raw) else {
                    continue;
                };
                if base_host.is_empty() || url.host_str().unwrap_or_default() != base_host {
                    continue;
                }
                let path = percent_decode(url.path());
                let normalized = match normalize_internal_path(&path, &base_path) {
                    Ok(value) => value,
                    Err(reason) => {
                        checked = checked.saturating_add(1);
                        broken.push((page_url.clone(), raw, reason));
                        continue;
                    }
                };
                let fragment = url.fragment().unwrap_or("");
                if fragment.is_empty() {
                    normalized
                } else {
                    format!("{normalized}#{fragment}")
                }
            } else if starts_with_skip_scheme(&raw) {
                continue;
            } else {
                match normalize_internal_path(&raw, &base_path) {
                    Ok(value) => value,
                    Err(reason) => {
                        checked = checked.saturating_add(1);
                        broken.push((page_url.clone(), raw, reason));
                        continue;
                    }
                }
            };
            checked = checked.saturating_add(1);
            let (candidates, fragment) = match resolve(root, &page_url, &target_raw) {
                Ok(value) => value,
                Err(reason) => {
                    broken.push((page_url.clone(), raw, reason));
                    continue;
                }
            };
            // 实际读取前过 canonicalize 包含检查：不存在、越界或符号链接逃逸都按
            // “目标不存在”处理，保持非存在候选的回退序列。
            let target = candidates
                .into_iter()
                .find_map(|candidate| contained_existing_file(&root_canon, &candidate));
            let Some(target) = target else {
                broken.push((page_url.clone(), raw, "目标不存在"));
                continue;
            };
            if !fragment.is_empty()
                && target
                    .extension()
                    .is_some_and(|e| e == std::ffi::OsStr::new("html"))
            {
                if !id_cache.contains_key(&target) {
                    let text = fs::read_to_string(&target)
                        .map_err(|e| format!("读取失败 {}: {e}", target.display()))?;
                    let ids: HashSet<String> = attr_values(&text, &["id"]).into_iter().collect();
                    id_cache.insert(target.clone(), ids);
                }
                if let Some(ids) = id_cache.get(&target)
                    && !ids.contains(&fragment)
                {
                    broken.push((page_url.clone(), raw, "锚点不存在"));
                }
            }
        }
    }

    let before = broken.len();
    broken.retain(|(page, raw, _)| !ignored.contains(&(page.clone(), raw.clone())));
    let skipped = before.saturating_sub(broken.len());

    Ok(LinkcheckReport {
        pages: pages.len(),
        links: checked,
        ignored: skipped,
        broken,
    })
}

fn base_parts(base_url: Option<&str>) -> (String, String) {
    let Some(raw) = base_url else {
        return (String::new(), String::new());
    };
    let Ok(url) = Url::parse(raw) else {
        return (String::new(), String::new());
    };
    (
        url.host_str().unwrap_or_default().to_string(),
        url.path().trim_end_matches('/').to_string(),
    )
}

fn has_base_prefix(path: &str, base_path: &str) -> bool {
    if base_path.is_empty() {
        return true;
    }
    let prefix = format!("{base_path}/");
    path == base_path || path.starts_with(&prefix)
}

fn normalize_internal_path(raw: &str, base_path: &str) -> Result<String, &'static str> {
    if base_path.is_empty() {
        return Ok(raw.to_string());
    }
    let mut cut = raw.len();
    if let Some(pos) = raw.find('?') {
        cut = cut.min(pos);
    }
    if let Some(pos) = raw.find('#') {
        cut = cut.min(pos);
    }
    let path = &raw[..cut];
    let suffix = &raw[cut..];
    if !has_base_prefix(path, base_path) {
        return Err("缺少 base 路径前缀");
    }
    let stripped = if path == base_path {
        "/".to_string()
    } else if let Some(rest) = path.strip_prefix(base_path) {
        if rest.is_empty() {
            "/".to_string()
        } else if rest.starts_with('/') {
            rest.to_string()
        } else {
            format!("/{rest}")
        }
    } else {
        "/".to_string()
    };
    Ok(format!("{stripped}{suffix}"))
}

fn url_of(root: &Path, path: &Path) -> Result<String, String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|e| format!("路径不在产物目录内 {}: {e}", path.display()))?
        .to_string_lossy()
        .replace('\\', "/");
    if rel == "index.html" {
        return Ok("/".to_string());
    }
    if let Some(dir) = rel.strip_suffix("index.html") {
        return Ok(format!("/{dir}"));
    }
    Ok(format!("/{rel}"))
}

fn starts_with_skip_scheme(raw: &str) -> bool {
    const SKIP: &[&str] = &[
        "http://",
        "https://",
        "mailto:",
        "tel:",
        "javascript:",
        "data:",
        "//",
    ];
    let lower = raw.to_ascii_lowercase();
    SKIP.iter().any(|s| lower.starts_with(s))
}

fn attr_values(text: &str, names: &[&str]) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let mut matched: Option<(&str, usize)> = None;
        for name in names {
            let n = name.as_bytes();
            let end = i.saturating_add(n.len());
            if end <= b.len()
                && b.get(i..end)
                    .is_some_and(|slice| slice.eq_ignore_ascii_case(n))
                && (i == 0 || b.get(i.saturating_sub(1)).is_none_or(|c| !is_word_byte(*c)))
            {
                matched = Some((name, end));
                break;
            }
        }
        let Some((_, mut j)) = matched else {
            i = i.saturating_add(1);
            continue;
        };
        while j < b.len() && b.get(j).is_some_and(u8::is_ascii_whitespace) {
            j = j.saturating_add(1);
        }
        if b.get(j) != Some(&b'=') {
            i = i.saturating_add(1);
            continue;
        }
        j = j.saturating_add(1);
        while j < b.len() && b.get(j).is_some_and(u8::is_ascii_whitespace) {
            j = j.saturating_add(1);
        }
        if j >= b.len() {
            break;
        }
        let quote = b.get(j).copied().filter(|c| matches!(c, b'"' | b'\''));
        let (value, next) = if let Some(q) = quote {
            let start = j.saturating_add(1);
            let mut k = start;
            while k < b.len() && b.get(k) != Some(&q) {
                k = k.saturating_add(1);
            }
            let end = k.min(b.len());
            (
                text.get(start..end).unwrap_or_default(),
                k.saturating_add(1).min(b.len()),
            )
        } else {
            let start = j;
            let mut k = j;
            while k < b.len()
                && b.get(k)
                    .is_some_and(|c| !c.is_ascii_whitespace() && *c != b'>')
            {
                k = k.saturating_add(1);
            }
            (text.get(start..k).unwrap_or_default(), k)
        };
        out.push(html_unescape(value));
        i = next.max(i.saturating_add(1));
    }
    out
}

fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            rest = "";
            break;
        };
        let entity = &tail[1..semi];
        let decoded = decode_entity(entity);
        if let Some(ch) = decoded {
            out.push(ch);
            rest = tail.get(semi.saturating_add(1)..).unwrap_or_default();
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(num) = entity.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(code).or(Some('\u{FFFD}'));
    }
    let ch = match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => return None,
    };
    Some(ch)
}

pub(crate) fn percent_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

/// 校验并归一化已 percent-decode 的站内路径，返回只含普通组件的相对路径。
///
/// `allow_dot_segments` 为真时按 URL 路径语义折叠 `.` 与 `..`（`..` 越过站点根
/// 即拒绝）；为假时直接拒绝 `.`/`..`（静态服务器只接受 `Component::Normal`）。
///
/// 反斜杠、控制字符与冒号在进入 `Path::components()` 前就拒绝：非 Windows 主机上
/// 它们只是普通字符，但同一路径到 Windows 上会变成目录分隔符、盘符（`C:foo`）
/// 或 ADS 形态；最后按组件复核，只允许 `Component::Normal`。空路径或仅分隔符
/// 返回空路径，由调用方映射到站点根（如 `index.html`）。
///
/// # Errors
///
/// 路径含控制字符、反斜杠、冒号、非法组件或越出站点根时返回错误原因。
pub fn safe_relative_path(
    decoded: &str,
    allow_dot_segments: bool,
) -> Result<PathBuf, &'static str> {
    if decoded.chars().any(char::is_control) {
        return Err("路径含控制字符");
    }
    if decoded.contains('\\') {
        return Err("路径含反斜杠");
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in decoded.split('/') {
        match segment {
            "" => {}
            "." if allow_dot_segments => {}
            ".." if allow_dot_segments => {
                if parts.pop().is_none() {
                    return Err("路径越出站点根");
                }
            }
            "." | ".." => return Err("路径含非法组件"),
            other => {
                if other.contains(':') {
                    return Err("路径含 Windows 盘符/冒号");
                }
                parts.push(other);
            }
        }
    }
    let mut path = PathBuf::new();
    for part in parts {
        path.push(part);
    }
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("路径含非法组件");
    }
    Ok(path)
}

/// 把候选路径规范化并确认真实路径仍在 `root_canon`（已 canonicalize）内且为文件。
///
/// 这是纯字面校验之外的第二道防线：阻断符号链接与平台路径解析差异把读取带出根
/// 目录。不存在或越界返回 `None`，由调用方按“目标不存在”处理。
pub(crate) fn contained_existing_file(root_canon: &Path, candidate: &Path) -> Option<PathBuf> {
    let canon = fs::canonicalize(candidate).ok()?;
    if canon.starts_with(root_canon) && canon.is_file() {
        Some(canon)
    } else {
        None
    }
}

fn resolve(
    root: &Path,
    page_url: &str,
    target: &str,
) -> Result<(Vec<PathBuf>, String), &'static str> {
    let base = match Url::parse(&format!("http://sep.invalid{page_url}")) {
        Ok(url) => url,
        Err(_) => Url::parse("http://sep.invalid/").map_err(|_| "合法基址无法解析")?,
    };
    let joined = base.join(target).unwrap_or(base);
    let fragment = percent_decode(joined.fragment().unwrap_or(""));
    let full = percent_decode(joined.path());
    let relative = safe_relative_path(&full, true)?;
    if relative.as_os_str().is_empty() {
        return Ok((vec![root.join("index.html")], fragment));
    }
    let base_path = root.join(&relative);
    if base_path.extension().is_some() {
        return Ok((vec![base_path], fragment));
    }
    Ok((
        vec![
            root.join(&relative).join("index.html"),
            base_path.with_extension("html"),
        ],
        fragment,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eager_fixes_first_body_image_only() {
        let html = "<img loading=\"lazy\" src=\"top\"><div data-pagefind-body><img loading=\"lazy\" src=\"a\"><img loading=\"lazy\" src=\"b\"></div>";
        let fixed = fix_page(html);
        assert!(fixed.contains("<img loading=\"eager\" src=\"a\">"));
        assert!(fixed.contains("<img loading=\"lazy\" src=\"b\">"));
        assert!(fixed.starts_with("<img loading=\"lazy\" src=\"top\">"));
    }

    #[test]
    fn purge_removes_build_only_data_and_keeps_real_assets() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-purge-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let public = dir.join("public");
        fs::create_dir_all(public.join("js")).expect("建产物目录");
        for name in ["toc.zh.json", "toc.doc.a.zh.json", "sidebar.json"] {
            fs::write(public.join(name), b"{}").expect("写数据文件");
        }
        fs::write(public.join("index.html"), "<p>x</p>").expect("写页面");
        fs::write(public.join("js").join("theme.js"), "x").expect("写脚本");

        let removed = purge_build_only_assets(&public).expect("清理产物");
        assert_eq!(
            removed,
            vec![
                "sidebar.json".to_string(),
                "toc.doc.a.zh.json".to_string(),
                "toc.zh.json".to_string(),
            ]
        );
        for name in ["toc.zh.json", "toc.doc.a.zh.json", "sidebar.json"] {
            assert!(!public.join(name).exists(), "{name} 应被删除");
        }
        assert!(public.join("index.html").is_file(), "HTML 不得被删");
        assert!(public.join("js").join("theme.js").is_file(), "JS 不得被删");

        // 子目录里的同类文件同样清理，相对路径保持 `/` 分隔。
        fs::create_dir_all(public.join("en")).expect("建子目录");
        fs::write(public.join("en").join("toc.catalog.a.zh.json"), b"{}").expect("写");
        let removed = purge_build_only_assets(&public).expect("再清理");
        assert_eq!(removed, vec!["en/toc.catalog.a.zh.json".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn purge_rejects_symlinks_without_following() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-purge-link-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let public = dir.join("public");
        fs::create_dir_all(&public).expect("建产物目录");
        fs::write(public.join("toc.zh.json"), b"{}").expect("写真数据文件");

        // 造一个指向目录外的链接：既不能用它把删除带出 public，也不能删掉链接本身。
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).expect("建外部目录");
        let victim = outside.join("toc.outside.json");
        fs::write(&victim, b"{}").expect("写外部文件");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&victim, public.join("toc.link.json")).expect("建符号链接");
            let error = purge_build_only_assets(&public).expect_err("符号链接必须被拒绝");
            assert!(error.contains("符号链接"), "{error}");
            assert!(victim.is_file(), "不得跟随链接删除目标文件");
        }
        #[cfg(windows)]
        {
            // Windows 上建符号链接需要开发者模式或管理员权限。有权限就覆盖“拒绝”分支；
            // 没有权限时 `symlink` 直接失败，此时只保留下面“外部文件未被误删”的强约束。
            if std::os::windows::fs::symlink_file(&victim, public.join("toc.link.json")).is_ok() {
                let error = purge_build_only_assets(&public).expect_err("符号链接必须被拒绝");
                assert!(error.contains("符号链接"), "{error}");
            }
        }
        assert!(victim.is_file(), "目录外文件不得被删除");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn purge_on_missing_root_is_an_error() {
        let missing = std::env::temp_dir().join("sepctl-purge-missing-does-not-exist");
        assert!(purge_build_only_assets(&missing).is_err());
    }

    #[test]
    #[allow(
        clippy::needless_borrow,
        reason = "显式借用 Path 以固定 url_of 的调用形态"
    )]
    fn linkcheck_url_mapping_shapes() {
        let root = Path::new("public");
        assert_eq!(url_of(&root, &root.join("index.html")).unwrap(), "/");
        assert_eq!(
            url_of(&root, &root.join("a/abduction/index.html")).unwrap(),
            "/a/abduction/"
        );
        assert_eq!(url_of(&root, &root.join("404.html")).unwrap(), "/404.html");
    }

    #[test]
    fn smoke_reads_cases() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-smoke-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(dir.join("a")).expect("建目录");
        fs::write(dir.join("a/index.html"), "<p>ScholarlyArticle ok</p>").expect("写页");
        fs::write(
            dir.join("sitemap.xml"),
            "<urlset><url><loc>/keep/</loc></url></urlset>",
        )
        .expect("写 sitemap");
        fs::write(
            dir.join("smoke.toml"),
            "[[case]]\npath = \"/a/\"\ncontains = [\"ScholarlyArticle\"]\nabsent = [\"bad\"]\n\n\
             [[case]]\npath = \"/sitemap.xml\"\ncontains = [\"/keep/\"]\nabsent = [\"/stub/\"]\n",
        )
        .expect("写用例");
        let (count, errors) = check_smoke(&dir, &dir.join("smoke.toml")).expect("smoke");
        assert_eq!(count, 2);
        assert!(errors.is_empty(), "{errors:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_relative_path_validates_and_normalizes() {
        assert_eq!(
            safe_relative_path("/a/b.css", true).expect("正常路径"),
            PathBuf::from("a").join("b.css")
        );
        assert_eq!(
            safe_relative_path("/a/", true).expect("尾斜杠"),
            PathBuf::from("a")
        );
        assert!(
            safe_relative_path("/", true)
                .expect("站点根")
                .as_os_str()
                .is_empty()
        );
        assert_eq!(
            safe_relative_path("/a/./../b", true).expect("点段归一"),
            PathBuf::from("b")
        );
        assert!(safe_relative_path("/a/../b", false).is_err());
        assert!(safe_relative_path("/a/./b", false).is_err());
        assert!(safe_relative_path("/../b", true).is_err());
        // 直接在 helper 上覆盖 Windows 形态：任何平台都必须拒绝，不能只在 Windows
        // 编译时依赖 `Path::components()` 才会出现 `Component::Prefix`。
        for bad in [
            r"a\..\..\x",
            r"\Windows\win.ini",
            r"\\server\share\x",
            "C:foo",
            "C:/Windows/win.ini",
            "a\u{0}b",
            "a\nb",
            "a\u{7f}b",
        ] {
            assert!(safe_relative_path(bad, true).is_err(), "{bad:?} 必须拒绝");
        }
        assert!(safe_relative_path(&percent_decode("%5c..%5c..%5cx"), true).is_err());
        assert!(safe_relative_path(&percent_decode("%2e%2e%2fx"), true).is_err());
    }

    #[test]
    fn resolve_rejects_windows_shaped_escapes_and_keeps_anchor_semantics() {
        let root = Path::new("/srv/public");
        for bad in [
            "/..%5c..%5cWindows%5cwin.ini",
            "/a%5c..%5c..%5coutside.html",
            "/a%5c..%5c..%5coutside.html?q=1#secret",
            "/%5cWindows%5cwin.ini",
            "/C:foo",
            "/C%3afoo",
            "/C:/Windows/win.ini",
            "/%2e%2e%2f..%2fetc%2fpasswd",
            "/a%00b.html",
            "/a%0ab.html",
            "/a%7fb.html",
        ] {
            assert!(resolve(root, "/", bad).is_err(), "{bad:?} 必须被拒绝");
        }
        // 正常路径、候选顺序与查询/锚点（fragment）语义保持不变。
        let (candidates, fragment) =
            resolve(root, "/demo/", "other.html?q=1#sec").expect("相对链接");
        assert_eq!(
            candidates,
            vec![PathBuf::from("/srv/public/demo/other.html")]
        );
        assert_eq!(fragment, "sec");
        let (candidates, fragment) = resolve(root, "/", "/").expect("站点根");
        assert_eq!(candidates, vec![PathBuf::from("/srv/public/index.html")]);
        assert_eq!(fragment, "");
        let (candidates, _) = resolve(root, "/a/", "/b/").expect("目录候选");
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/srv/public/b/index.html"),
                PathBuf::from("/srv/public/b.html"),
            ]
        );
        let (candidates, fragment) = resolve(root, "/a/", "b.html#%E4%B8%AD").expect("编码锚点");
        assert_eq!(candidates, vec![PathBuf::from("/srv/public/a/b.html")]);
        assert_eq!(fragment, "中");
        let (candidates, _) = resolve(root, "/a/", "/b.css?h=abc").expect("带查询");
        assert_eq!(candidates, vec![PathBuf::from("/srv/public/b.css")]);
    }

    /// Windows 上反斜杠是目录分隔符：未修复前 `a%5c..%5c..%5coutside.html` 会越出
    /// `root` 并读取外部 HTML 收集锚点，从而不报断链。其他平台此用例不适用
    /// （反斜杠只是普通字符），由上面的 helper 输入测试跨平台覆盖拒绝逻辑。
    #[cfg(windows)]
    #[test]
    fn linkcheck_blocks_windows_backslash_escape_with_fragment() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |delta| delta.as_nanos());
        let base =
            std::env::temp_dir().join(format!("sepctl-linkcheck-{}-{stamp}", std::process::id()));
        let root = base.join("root");
        fs::create_dir_all(&root).expect("建站点根");
        fs::write(
            root.join("index.html"),
            "<a href=\"a%5c..%5c..%5coutside.html?q=1#secret\">x</a>",
        )
        .expect("写页面");
        fs::write(
            base.join("outside.html"),
            "<div id=\"secret\">outside</div>",
        )
        .expect("写外部文件");
        let report = linkcheck(&root, &base.join("ignore.txt")).expect("linkcheck");
        assert_eq!(report.pages, 1);
        assert!(
            report
                .broken
                .iter()
                .any(|(_, raw, _)| raw.contains("outside.html")),
            "Windows 反斜杠逃逸必须被拦为断链：{:?}",
            report.broken
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// `[link_checker] skip_prefixes` 与 `zola check` 同口径：从 zola.toml 读出并生效，
    /// 未命中前缀的断链照常报出（T-08）。
    #[test]
    fn link_checker_skips_are_read_and_applied() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |delta| delta.as_nanos());
        let base = std::env::temp_dir().join(format!(
            "sepctl-linkcheck-skips-{}-{stamp}",
            std::process::id()
        ));
        let root = base.join("root");
        fs::create_dir_all(&root).expect("建站点根");
        fs::write(
            root.join("zola.toml"),
            "base_url = \"https://example.com/\"\n[link_checker]\nskip_prefixes = [\"https://dead.example/\"]\n",
        )
        .expect("写配置");
        fs::write(
            root.join("index.html"),
            "<a href=\"https://dead.example/x\">x</a><a href=\"/missing/\">m</a>",
        )
        .expect("写页面");
        let (prefixes, anchors) = link_checker_skips(&root);
        assert_eq!(prefixes, vec!["https://dead.example/".to_string()]);
        assert_eq!(anchors, Vec::<String>::new());
        let report = linkcheck_full(
            &root,
            &base.join("ignore.txt"),
            Some("https://example.com/"),
            &prefixes,
            &anchors,
        )
        .expect("linkcheck");
        assert!(
            report
                .broken
                .iter()
                .all(|(_, raw, _)| !raw.contains("dead.example")),
            "skip_prefixes 未生效：{:?}",
            report.broken
        );
        assert!(
            report
                .broken
                .iter()
                .any(|(_, raw, _)| raw.contains("/missing/")),
            "未命中前缀的断链必须照常报出：{:?}",
            report.broken
        );
        let _ = fs::remove_dir_all(&base);
    }
}
