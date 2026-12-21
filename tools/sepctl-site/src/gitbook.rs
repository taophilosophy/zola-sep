//! 通用 GitBook 结构适配：`.gitbook.yaml` + `SUMMARY.md` + `README.md` 风格项目
//! → Zola `content/` + `static/` + TOC v1 (`toc.json`)。
//!
//! 只做结构适配与保守的 Markdown 规范化（不带 SEP-CN 词条语义）：
//! - 支持 `.gitbook.yaml` 的 `root` / `structure.readme` / `structure.summary`；
//! - `README.md`/`index.md` → 目录 `_index.md`；目录缺 README 时补 section 索引；
//! - 相对 `.md` 链接改写为站内 URL，相对资源链接取 `/路径` 并复制到 `static/`；
//! - 无 front matter 时从首个 H1 生成 TOML front matter 并去掉重复 H1；
//! - `SUMMARY.md` 的 `##` 分组与缩进列表转成主题 TOC v1（`content/toc.json`）。

use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".github",
    ".gitbook",
    ".zola",
    "themes",
    "content",
    "static",
    "public",
    "target",
    "node_modules",
    "$RECYCLE.BIN",
    "System Volume Information",
];

struct BookConfig {
    root: PathBuf,
    readme: String,
    summary: String,
}

fn parse_book_config(source: &Path) -> Result<BookConfig, String> {
    let mut cfg = BookConfig {
        root: PathBuf::from("."),
        readme: "README.md".to_string(),
        summary: "SUMMARY.md".to_string(),
    };
    let path = source.join(".gitbook.yaml");
    if !path.is_file() {
        return Ok(cfg);
    }
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("读取 {} 失败：{error}", path.display()))?;
    let mut in_structure = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or(raw).trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        if indent == 0 {
            in_structure = trimmed == "structure:";
            if let Some((key, value)) = trimmed.split_once(':') {
                if key.trim() == "root" {
                    let root = unquote(value);
                    if !root.is_empty() {
                        cfg.root = PathBuf::from(root);
                    }
                }
            }
        } else if in_structure {
            if let Some((key, value)) = trimmed.split_once(':') {
                match key.trim() {
                    "readme" => cfg.readme = unquote(value),
                    "summary" => cfg.summary = unquote(value),
                    _ => {}
                }
            }
        }
    }
    Ok(cfg)
}

fn unquote(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn safe_relative(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if text.is_empty() || text.contains('\\') || text.chars().any(char::is_control) {
                    return None;
                }
                out.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|error| format!("读 {} 失败：{error}", dir.display()))?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // 常见无关目录（含 themes 子模块与点目录）不参与暂存扫描；
            // 先按名字跳过，避免把主题子模块（可能是联接/符号链接）误当内容。
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            let meta = fs::symlink_metadata(&path)
                .map_err(|error| format!("读 {} 元数据失败：{error}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!("{} 是符号链接，拒绝处理", path.display()));
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// 源相对路径 → Zola URL（目录索引 → `/dir/`，普通 md → `/stem/`）。
fn url_for(rel: &str) -> String {
    let rel = rel.replace('\\', "/");
    let (dir, file) = match rel.rsplit_once('/') {
        Some((dir, file)) => (dir, file),
        None => ("", rel.as_str()),
    };
    let stem = file.strip_suffix(".md").unwrap_or(file);
    let is_index = stem.eq_ignore_ascii_case("index") || stem.eq_ignore_ascii_case("readme");
    let mut parts: Vec<&str> = Vec::new();
    if !dir.is_empty() {
        parts.extend(dir.split('/').filter(|part| !part.is_empty()));
    }
    if !is_index {
        parts.push(stem);
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}/", parts.join("/"))
    }
}

fn staged_rel(rel: &str) -> String {
    let rel = rel.replace('\\', "/");
    let (dir, file) = match rel.rsplit_once('/') {
        Some((dir, file)) => (dir, file),
        None => ("", rel.as_str()),
    };
    let stem = file.strip_suffix(".md").unwrap_or(file);
    let is_index = stem.eq_ignore_ascii_case("index") || stem.eq_ignore_ascii_case("readme");
    if is_index {
        if dir.is_empty() {
            "_index.md".to_string()
        } else {
            format!("{dir}/_index.md")
        }
    } else {
        rel
    }
}

fn plain_title(text: &str) -> String {
    text.trim()
        .trim_matches('#')
        .trim()
        .trim_matches('*')
        .trim_matches('_')
        .trim()
        .to_string()
}

/// 首个 H1（跳过围栏代码块）。
fn first_h1(markdown: &str) -> Option<(String, String)> {
    let mut fenced = false;
    for (index, line) in markdown.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ") {
            let title = plain_title(rest);
            if !title.is_empty() {
                // 去掉该行
                let mut lines: Vec<&str> = markdown.lines().collect();
                lines.remove(index);
                let mut body = lines.join("\n");
                if markdown.ends_with('\n') {
                    body.push('\n');
                }
                return Some((title, body));
            }
        }
    }
    None
}

fn parse_yaml_front_matter(raw: &str) -> Option<(String, Option<String>, String)> {
    let rest = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))?;
    let mut end = None;
    for (offset, _line) in rest.match_indices("\n---") {
        let after = &rest[offset + 4..];
        if after.is_empty() || after.starts_with('\n') || after.starts_with("\r\n") {
            end = Some((offset, after.trim_start_matches(['\r', '\n'])));
            break;
        }
    }
    let (offset, body) = end?;
    let header = &rest[..offset];
    let mut title = String::new();
    let mut description = None;
    for line in header.lines() {
        if let Some(value) = line.strip_prefix("title:") {
            title = unquote(value);
        } else if let Some(value) = line.strip_prefix("description:") {
            let value = unquote(value);
            if !value.is_empty() {
                description = Some(value);
            }
        }
    }
    Some((title, description, body.to_string()))
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn rewrite_links(body: &str, current_rel: &str, existing: &BTreeSet<String>) -> String {
    let Ok(re) = Regex::new(r"(\!?\[[^\]]*\]\()([^)\s]+)([^)]*\))") else {
        return body.to_string();
    };
    let current_dir = current_rel
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");
    re.replace_all(body, |caps: &regex::Captures<'_>| {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let target = caps.get(2).map_or("", |m| m.as_str());
        let suffix = caps.get(3).map_or("", |m| m.as_str());
        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
            || target.starts_with("tel:")
            || target.starts_with('#')
            || target.starts_with("data:")
            || target.starts_with('/')
        {
            return format!("{prefix}{target}{suffix}");
        }
        let (path_part, fragment) = match target.split_once('#') {
            Some((path, frag)) => (path, Some(frag)),
            None => (target, None),
        };
        let joined = if current_dir.is_empty() {
            path_part.to_string()
        } else {
            format!("{current_dir}/{path_part}")
        };
        let Some(normalized) = safe_relative(Path::new(&joined)) else {
            return format!("{prefix}{target}{suffix}");
        };
        let normalized = normalized.to_string_lossy().replace('\\', "/");
        let replacement = if normalized.ends_with(".md") {
            let mut url = url_for(&normalized);
            if let Some(fragment) = fragment {
                url.push('#');
                url.push_str(fragment);
            }
            url
        } else if existing.contains(&normalized) {
            format!("/{normalized}")
        } else {
            return format!("{prefix}{target}{suffix}");
        };
        format!("{prefix}{replacement}{suffix}")
    })
    .into_owned()
}

fn ensure_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("建目录 {} 失败：{error}", parent.display()))?;
    }
    Ok(())
}

fn write_file(path: &Path, content: &[u8]) -> Result<(), String> {
    ensure_parent(path)?;
    fs::write(path, content).map_err(|error| format!("写 {} 失败：{error}", path.display()))
}

#[allow(dead_code)]
struct SummaryItem {
    indent: usize,
    title: String,
    href: Option<String>,
    key: Option<String>,
}

#[allow(dead_code)]
fn parse_summary(markdown: &str) -> Vec<SummaryItem> {
    let link_re = Regex::new(r#"\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).ok();
    let mut items = Vec::new();
    let mut group_title: Option<(usize, String)> = None;
    for raw in markdown.lines() {
        let line = raw.trim_end();
        if let Some(rest) = line.strip_prefix("## ") {
            let title = plain_title(rest);
            group_title = Some((items.len(), title));
            continue;
        }
        if line.starts_with("# ") || line.trim().is_empty() {
            continue;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let bullet = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "))
            .or_else(|| trimmed.strip_prefix("+ "));
        let Some(content) = bullet else {
            continue;
        };
        let Some(re) = &link_re else {
            continue;
        };
        let Some(caps) = re.captures(content) else {
            continue;
        };
        let title = plain_title(&caps[1]);
        let target = &caps[2];
        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
            || target.starts_with("tel:")
        {
            items.push(SummaryItem {
                indent,
                title: title.clone(),
                href: Some(target.to_string()),
                key: None,
            });
            continue;
        }
        let path = target.split('#').next().unwrap_or(target);
        let normalized = path.trim_start_matches("./");
        let href = if normalized.ends_with(".md") {
            url_for(normalized)
        } else if normalized.ends_with('/') {
            format!("/{normalized}")
        } else {
            format!("/{normalized}/")
        };
        items.push(SummaryItem {
            indent,
            title: title.clone(),
            href: Some(href),
            key: Some(normalized.trim_end_matches(".md").to_string()),
        });
        let _ = group_title;
    }
    items
}

fn build_toc_items(markdown: &str) -> Vec<serde_json::Value> {
    use serde_json::{json, Value};
    // 以标题分节，再按缩进挂树。
    let mut roots: Vec<Value> = Vec::new();
    let mut stack: Vec<(usize, Value)> = Vec::new();
    let link_re = Regex::new(r#"\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).ok();
    let mut current_group: Option<Value> = None;

    let flush_group = |current_group: &mut Option<Value>, roots: &mut Vec<Value>| {
        if let Some(group) = current_group.take() {
            roots.push(group);
        }
    };

    for raw in markdown.lines() {
        if let Some(rest) = raw.strip_prefix("## ") {
            flush_group(&mut current_group, &mut roots);
            stack.clear();
            current_group = Some(json!({
                "title": plain_title(rest),
                "collapsed": true,
                "children": []
            }));
            continue;
        }
        if raw.starts_with("# ") || raw.trim().is_empty() {
            continue;
        }
        let trimmed = raw.trim_start();
        let indent = raw.len() - trimmed.len();
        let bullet = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "))
            .or_else(|| trimmed.strip_prefix("+ "));
        let (Some(content), Some(re)) = (bullet, &link_re) else {
            continue;
        };
        let Some(caps) = re.captures(content) else {
            continue;
        };
        let title = plain_title(&caps[1]);
        let target = &caps[2];
        let is_external = target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
            || target.starts_with("tel:");
        let href = if is_external {
            target.to_string()
        } else if target.ends_with(".md") {
            url_for(target.trim_start_matches("./"))
        } else if target.ends_with('/') {
            format!("/{}", target.trim_start_matches("./"))
        } else {
            format!("/{}/", target.trim_start_matches("./"))
        };
        let key = if is_external {
            Value::Null
        } else {
            Value::String(
                target
                    .trim_start_matches("./")
                    .trim_end_matches(".md")
                    .to_string(),
            )
        };
        let mut node = json!({
            "title": title,
            "href": href,
            "collapsed": true,
            "children": []
        });
        if let Value::String(k) = key {
            node["key"] = Value::String(k);
        }
        while let Some((level, _)) = stack.last() {
            if *level >= indent {
                stack.pop();
            } else {
                break;
            }
        }
        if let Some((_, parent)) = stack.last_mut() {
            if let Some(arr) = parent.get_mut("children").and_then(Value::as_array_mut) {
                arr.push(node.clone());
            }
        } else if let Some(group) = current_group.as_mut() {
            if let Some(arr) = group.get_mut("children").and_then(Value::as_array_mut) {
                arr.push(node.clone());
            }
        } else {
            roots.push(node.clone());
        }
        stack.push((indent, node));
    }
    flush_group(&mut current_group, &mut roots);
    // 去掉尾部空 children 字段（叶子节点更干净）。
    fn clean(value: &mut Value) {
        if let Some(obj) = value.as_object_mut() {
            let empty = obj
                .get("children")
                .and_then(Value::as_array)
                .map(|arr| arr.is_empty())
                .unwrap_or(true);
            if empty && obj.contains_key("children") && obj.contains_key("href") {
                obj.remove("children");
            }
            if let Some(arr) = obj.get_mut("children").and_then(Value::as_array_mut) {
                for child in arr {
                    clean(child);
                }
            }
        }
    }
    for node in &mut roots {
        clean(node);
    }
    let _ = parse_summary(markdown);
    roots
}

/// 暂存一个 GitBook 结构项目。
///
/// # Errors
///
/// 源目录/输出目录非法、符号链接、路径越界或读写失败时返回错误。
pub fn stage_gitbook(source: &Path, out: &Path, static_dir: &Path) -> Result<(), String> {
    let source = fs::canonicalize(source)
        .map_err(|error| format!("源目录 {} 无法解析：{error}", source.display()))?;
    if !source.is_dir() {
        return Err(format!("源目录 {} 不是目录", source.display()));
    }
    let config = parse_book_config(&source)?;
    let content_root = safe_relative(&config.root)
        .map(|rel| source.join(rel))
        .ok_or_else(|| format!(".gitbook.yaml root 非法：{}", config.root.display()))?;
    if !content_root.is_dir() {
        return Err(format!(
            ".gitbook.yaml root 指向的目录不存在：{}",
            content_root.display()
        ));
    }
    validate_outputs(&source, out, static_dir)?;
    let out_abs = absolute_lexical(out)?;
    let static_abs = absolute_lexical(static_dir)?;
    if out_abs.exists() {
        fs::remove_dir_all(&out_abs)
            .map_err(|error| format!("清理 {} 失败：{error}", out_abs.display()))?;
    }
    if static_abs.exists() {
        fs::remove_dir_all(&static_abs)
            .map_err(|error| format!("清理 {} 失败：{error}", static_abs.display()))?;
    }
    fs::create_dir_all(&out_abs)
        .map_err(|error| format!("建 {} 失败：{error}", out_abs.display()))?;
    fs::create_dir_all(&static_abs)
        .map_err(|error| format!("建 {} 失败：{error}", static_abs.display()))?;

    let files = walk_files(&content_root)?;
    let summary_rel = safe_relative(Path::new(&config.summary)).unwrap_or_default();
    let readme_rel = safe_relative(Path::new(&config.readme)).unwrap_or_default();
    let mut markdown_rels: Vec<String> = Vec::new();
    let mut asset_rels: Vec<String> = Vec::new();
    for file in &files {
        let rel = file
            .strip_prefix(&content_root)
            .map_err(|error| format!("路径 {} 越界：{error}", file.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        if rel == summary_rel.to_string_lossy().replace('\\', "/") {
            continue;
        }
        if rel.ends_with(".md") {
            markdown_rels.push(rel);
        } else {
            asset_rels.push(rel);
        }
    }
    let existing: BTreeSet<String> = asset_rels.iter().cloned().collect();
    let mut section_dirs: BTreeSet<String> = BTreeSet::new();

    for rel in &asset_rels {
        let dest = static_abs.join(safe_relative(Path::new(rel)).ok_or("非法资源路径")?);
        write_file(
            &dest,
            &fs::read(content_root.join(rel)).map_err(|e| e.to_string())?,
        )?;
    }

    for rel in &markdown_rels {
        let raw = crate::read_text_checked(&content_root.join(rel), rel)?;
        let mut title = plain_title(
            Path::new(rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(rel),
        );
        let mut description: Option<String> = None;
        let mut body = raw.clone();
        let mut has_front_matter = false;
        if raw.starts_with("+++\n") || raw.starts_with("+++\r\n") {
            has_front_matter = true;
        } else if let Some((yaml_title, yaml_desc, rest)) = parse_yaml_front_matter(&raw) {
            if !yaml_title.is_empty() {
                title = yaml_title;
            }
            description = yaml_desc;
            body = rest;
        }
        if !has_front_matter {
            let is_readme = rel.as_str() == readme_rel.to_string_lossy().replace('\\', "/");
            if let Some((h1, rest)) = first_h1(&body) {
                title = h1;
                body = rest;
            } else if rel.rsplit('/').next().is_some_and(|name| {
                name.eq_ignore_ascii_case("README.md") || name.eq_ignore_ascii_case("index.md")
            }) {
                let _ = is_readme;
            }
            let mut front = format!("+++\ntitle = \"{}\"\n", toml_escape(&title));
            if let Some(desc) = description {
                front.push_str(&format!("description = \"{}\"\n", toml_escape(&desc)));
            }
            front.push_str("+++\n\n");
            body = format!("{front}{}", rewrite_links(&body, rel, &existing));
        } else {
            body = rewrite_links(&body, rel, &existing);
        }
        let dest_rel = staged_rel(rel);
        if dest_rel.ends_with("/_index.md") || dest_rel == "_index.md" {
            let dir = dest_rel.rsplit_once('/').map(|(d, _)| d.to_string());
            if let Some(dir) = dir {
                section_dirs.insert(dir);
            }
        }
        write_file(&out_abs.join(&dest_rel), body.as_bytes())?;
    }

    // 为有内容的目录补 section 索引（缺 README 的目录），并确保首页存在。
    for rel in &markdown_rels {
        let dest_rel = staged_rel(rel);
        if let Some((dir, file)) = dest_rel.rsplit_once('/') {
            if !file.ends_with("_index.md") {
                section_dirs.insert(dir.to_string());
            }
        }
    }
    for dir in &section_dirs {
        let idx = out_abs.join(dir).join("_index.md");
        if !idx.is_file() {
            let name = dir.rsplit('/').next().unwrap_or(dir);
            let title = plain_title(name);
            let content = format!(
                "+++\ntitle = \"{}\"\ntemplate = \"section.html\"\nsort_by = \"weight\"\n+++\n",
                toml_escape(&title)
            );
            write_file(&idx, content.as_bytes())?;
        }
    }
    let home = out_abs.join("_index.md");
    if !home.is_file() {
        write_file(&home, b"+++\ntitle = \"Home\"\n+++\n\n# Home\n")?;
    }

    // TOC v1：SUMMARY.md → content/toc.json
    let summary_path = content_root.join(&summary_rel);
    if summary_path.is_file() {
        let summary = crate::read_text_checked(&summary_path, "SUMMARY.md")?;
        let groups = build_toc_items(&summary);
        let toc = serde_json::json!({
            "version": 1,
            "book": source
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("docs"),
            "groups": groups,
        });
        let text = serde_json::to_string_pretty(&toc)
            .map_err(|error| format!("序列化 toc.json 失败：{error}"))?;
        write_file(&out_abs.join("toc.json"), text.as_bytes())?;
    }
    println!(
        "pages={} assets={} root={}",
        markdown_rels.len(),
        asset_rels.len(),
        content_root.display()
    );
    Ok(())
}

fn validate_outputs(source: &Path, out: &Path, static_dir: &Path) -> Result<(), String> {
    let out_abs = absolute_lexical(out)?;
    let static_abs = absolute_lexical(static_dir)?;
    if out_abs == static_abs {
        return Err("out 与 static 不能是同一目录".to_string());
    }
    for (label, path) in [("out", &out_abs), ("static", &static_abs)] {
        if path == source || source.starts_with(path) {
            return Err(format!(
                "{label} 输出目录不能是源目录或其父目录：{}",
                path.display()
            ));
        }
        if path.parent().is_none() {
            return Err(format!("{label} 不能是文件系统根"));
        }
    }
    Ok(())
}

fn absolute_lexical(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!("输出路径非法：{}", path.display()));
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("取当前目录失败：{error}"))?
            .join(path)
    };
    Ok(abs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-gitbook-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    #[test]
    fn url_and_stage_mapping() {
        assert_eq!(url_for("README.md"), "/");
        assert_eq!(url_for("guide/README.md"), "/guide/");
        assert_eq!(url_for("guide/start.md"), "/guide/start/");
        assert_eq!(staged_rel("guide/README.md"), "guide/_index.md");
        assert_eq!(staged_rel("guide/start.md"), "guide/start.md");
        assert_eq!(staged_rel("README.md"), "_index.md");
    }

    #[test]
    fn stages_minimal_gitbook_and_toc() {
        let root = tmp("stage");
        fs::write(root.join("README.md"), "# My Book\n\nIntro.\n").unwrap();
        fs::write(
            root.join("SUMMARY.md"),
            "# Summary\n\n## Guide\n\n* [Start](start.md)\n  * [Deep](guide/deep.md)\n",
        )
        .unwrap();
        fs::write(
            root.join("start.md"),
            "# Start\n\nSee [Deep](guide/deep.md) and ![x](img/a.png).\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("guide")).unwrap();
        fs::write(
            root.join("guide/deep.md"),
            "# Deep\n\nBack [Start](../start.md).\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("img")).unwrap();
        fs::write(root.join("img/a.png"), b"png").unwrap();
        let out = root.join("content-out");
        let st = root.join("static-out");
        stage_gitbook(&root, &out, &st).expect("stage");
        assert!(out.join("_index.md").is_file());
        assert!(out.join("start.md").is_file());
        assert!(out.join("guide/deep.md").is_file());
        assert!(out.join("guide/_index.md").is_file());
        assert!(st.join("img/a.png").is_file());
        let start = fs::read_to_string(out.join("start.md")).unwrap();
        assert!(start.contains("title = \"Start\""));
        assert!(start.contains("(/guide/deep/)"), "{start}");
        assert!(start.contains("(/img/a.png)"), "{start}");
        let toc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(out.join("toc.json")).unwrap()).unwrap();
        assert_eq!(toc["version"], 1);
        assert_eq!(toc["groups"][0]["title"], "Guide");
        assert_eq!(toc["groups"][0]["children"][0]["href"], "/start/");
        let _ = fs::remove_dir_all(&root);
    }
}
