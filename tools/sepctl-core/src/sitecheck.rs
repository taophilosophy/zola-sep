//! 站点产物检查（主题 `sepctl` 通用能力）：
//!   * `eager-first-image`：每页正文第一张图 `loading=lazy` → `loading=eager`（幂等）；
//!   * `smoke`：数据驱动的烟雾断言（`[[case]] path/contains/absent`）；
//!   * `linkcheck`：渲染后 HTML 的站内链接与锚点检查（`zola check` 不覆盖的部分）。
//!
//! 全部逻辑在 core，cmd 只负责参数/输出/退出码。

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use url::Url;

// ---------------------------------------------------------------------------
// eager-first-image
// ---------------------------------------------------------------------------

/// 把每页正文（`data-pagefind-body` 之后）第一张图的 `loading=lazy` 改成 eager。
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
    while i + 3 < b.len() {
        if b[i] == b'<'
            && b[i + 1].eq_ignore_ascii_case(&b'i')
            && b[i + 2].eq_ignore_ascii_case(&b'm')
            && b[i + 3].eq_ignore_ascii_case(&b'g')
        {
            let after = i + 4;
            let boundary = after >= b.len() || !is_word_byte(b[after]);
            if boundary {
                let gt = b[after..].iter().position(|&c| c == b'>')?;
                return Some((i, after + gt + 1));
            }
        }
        i += 1;
    }
    None
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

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
            changed += 1;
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
pub fn check_smoke(root: &Path, cases_path: &Path) -> Result<(usize, Vec<String>), String> {
    let text = fs::read_to_string(cases_path)
        .map_err(|e| format!("读取 {} 失败: {e}", cases_path.display()))?;
    let file: SmokeFile =
        toml::from_str(&text).map_err(|e| format!("解析 {} 失败: {e}", cases_path.display()))?;
    let mut errors = Vec::new();
    for case in &file.case {
        let rel = case.path.trim_start_matches("/");
        let target = if rel.is_empty() {
            root.join("index.html")
        } else if rel.ends_with(".html") {
            root.join(rel)
        } else {
            root.join(rel.trim_end_matches("/")).join("index.html")
        };
        if !target.is_file() {
            errors.push(format!("{} 不存在（smoke 目标）", target.display()));
            continue;
        }
        let html = fs::read_to_string(&target)
            .map_err(|e| format!("读取 {} 失败: {e}", target.display()))?;
        for needle in &case.contains {
            if !html.contains(needle.as_str()) {
                errors.push(format!("{} 缺少标记 {needle:?}", case.path));
            }
        }
        for needle in &case.absent {
            if html.contains(needle.as_str()) {
                errors.push(format!("{} 不应出现标记 {needle:?}", case.path));
            }
        }
    }
    Ok((file.case.len(), errors))
}

// ---------------------------------------------------------------------------
// linkcheck
// ---------------------------------------------------------------------------

pub struct LinkcheckReport {
    pub pages: usize,
    pub links: usize,
    pub ignored: usize,
    pub broken: Vec<(String, String, &'static str)>,
}

pub fn linkcheck(root: &Path, ignore_path: &Path) -> Result<LinkcheckReport, String> {
    linkcheck_with_base(root, ignore_path, None)
}

/// 带可选 `base_url` 的 linkcheck：站点部署在子路径时，站内根相对链接与同源绝对
/// 链接必须带 base 路径前缀（否则浏览器会解析到域名根而 404），校验前把前缀剥掉
/// 再映射到 `public/` 文件系统。
pub fn linkcheck_with_base(
    root: &Path,
    ignore_path: &Path,
    base_url: Option<&str>,
) -> Result<LinkcheckReport, String> {
    let (base_host, base_path) = base_parts(base_url);
    let mut ignored: HashSet<(String, String)> = HashSet::new();
    if ignore_path.is_file() {
        let text = fs::read_to_string(ignore_path)
            .map_err(|e| format!("读取忽略表失败 {}: {e}", ignore_path.display()))?;
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                if let Some((page, raw)) = line.split_once('|') {
                    ignored.insert((page.trim().to_string(), raw.trim().to_string()));
                }
            }
        }
    }

    let mut pages = Vec::new();
    collect_by_extension(root, "html", &mut pages)?;
    pages.sort();

    let mut id_cache: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut broken: Vec<(String, String, &'static str)> = Vec::new();
    let mut checked = 0usize;

    for page in &pages {
        let page_url = url_of(root, page)?;
        let text =
            fs::read_to_string(page).map_err(|e| format!("读取失败 {}: {e}", page.display()))?;
        for link in attr_values(&text, &["href", "src"]) {
            let raw = link.trim().to_string();
            if raw.is_empty() || raw.starts_with('#') {
                if raw.starts_with('#') && raw.len() > 1 {
                    checked += 1;
                    let frag = percent_decode(&raw[1..]);
                    if !id_cache.contains_key(page) {
                        let ids: HashSet<String> =
                            attr_values(&text, &["id"]).into_iter().collect();
                        id_cache.insert(page.clone(), ids);
                    }
                    let ids = id_cache.get(page).expect("刚插入");
                    if !ids.contains(&frag) {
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
                        checked += 1;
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
                        checked += 1;
                        broken.push((page_url.clone(), raw, reason));
                        continue;
                    }
                }
            };
            checked += 1;
            let (candidates, fragment) = resolve(root, &page_url, &target_raw);
            let target = candidates.into_iter().find(|c| c.is_file());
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
                let ids = id_cache.get(&target).expect("刚插入");
                if !ids.contains(&fragment) {
                    broken.push((page_url.clone(), raw, "锚点不存在"));
                }
            }
        }
    }

    let before = broken.len();
    broken.retain(|(page, raw, _)| !ignored.contains(&(page.clone(), raw.clone())));
    let skipped = before - broken.len();

    Ok(LinkcheckReport {
        pages: pages.len(),
        links: checked,
        ignored: skipped,
        broken,
    })
}

fn base_parts(base_url: Option<&str>) -> (String, String) {
    let Some(raw) = base_url else {
        return ("".to_string(), "".to_string());
    };
    let Ok(url) = Url::parse(raw) else {
        return ("".to_string(), "".to_string());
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
    let mut i = 0;
    while i < b.len() {
        let mut matched: Option<(&str, usize)> = None;
        for name in names {
            let n = name.as_bytes();
            if i + n.len() <= b.len()
                && b[i..i + n.len()].eq_ignore_ascii_case(n)
                && (i == 0 || !is_word_byte(b[i - 1]))
            {
                matched = Some((name, i + n.len()));
                break;
            }
        }
        let Some((_, mut j)) = matched else {
            i += 1;
            continue;
        };
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || b[j] != b'=' {
            i += 1;
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() {
            break;
        }
        let (value, next) = match b[j] {
            q @ (b'"' | b'\'') => {
                let start = j + 1;
                let mut k = start;
                while k < b.len() && b[k] != q {
                    k += 1;
                }
                (&text[start..k.min(b.len())], (k + 1).min(b.len()))
            }
            _ => {
                let start = j;
                let mut k = j;
                while k < b.len() && !b[k].is_ascii_whitespace() && b[k] != b'>' {
                    k += 1;
                }
                (&text[start..k], k)
            }
        };
        out.push(html_unescape(value));
        i = next.max(i + 1);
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
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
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

fn percent_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

fn resolve(root: &Path, page_url: &str, target: &str) -> (Vec<PathBuf>, String) {
    let base = Url::parse(&format!("http://sep.invalid{page_url}"))
        .unwrap_or_else(|_| Url::parse("http://sep.invalid/").expect("合法基址"));
    let joined = base.join(target).unwrap_or(base);
    let fragment = percent_decode(joined.fragment().unwrap_or(""));
    let full = percent_decode(joined.path());
    let mut parts: Vec<&str> = Vec::new();
    for seg in full.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let clean = format!("/{}", parts.join("/"));
    if clean.ends_with('/') {
        return (
            vec![root.join(clean.trim_start_matches('/')).join("index.html")],
            fragment,
        );
    }
    let base_path = root.join(clean.trim_start_matches('/'));
    if base_path.extension().is_some() {
        return (vec![base_path], fragment);
    }
    (
        vec![
            root.join(clean.trim_start_matches('/')).join("index.html"),
            base_path.with_extension("html"),
        ],
        fragment,
    )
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
    #[allow(clippy::needless_borrow)]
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
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(dir.join("a")).expect("建目录");
        fs::write(dir.join("a/index.html"), "<p>ScholarlyArticle ok</p>").expect("写页");
        fs::write(
            dir.join("smoke.toml"),
            "[[case]]\npath = \"/a/\"\ncontains = [\"ScholarlyArticle\"]\nabsent = [\"bad\"]\n",
        )
        .expect("写用例");
        let (count, errors) = check_smoke(&dir, &dir.join("smoke.toml")).expect("smoke");
        assert_eq!(count, 1);
        assert!(errors.is_empty(), "{errors:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
