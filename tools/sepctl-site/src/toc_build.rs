//! 构建期目录生成：扫描已暂存的 content/ 页面，产出两套按卷 TOC。
//!
//! 与 `toc.rs` 的分工：`toc.rs` 只做纯解析与序列化（可单测），本模块负责
//! 文件系统扫描、卷切分与写盘。输入是构建器自己刚写出的 `content/`，
//! 因此页面集合与最终站点完全一致（不会漏掉未列入 SUMMARY 的补充材料）。

use crate::toc::{self, AliasIndex, BuildReport, PageRef, Toc};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// 默认语言：zh 在站点根，其它语言在 `/<lang>/` 下。
const DEFAULT_LANGUAGE: &str = "zh";

/// 卷（顶层目录）→ 页面列表。
pub type Volumes = BTreeMap<String, Vec<PageRef>>;

/// 扫描结果：卷集合 + 无卷属的根页面。
pub type PageScan = (Volumes, Vec<PageRef>);

/// 扫描某语言的全部页面，按卷（顶层目录）分组。
///
/// content/ 里两种语言同目录、用 `.en.md` 后缀区分（zh 无后缀），因此这里是
/// 全树扫描后按后缀过滤，而不是只看 `content/<lang>/`。
/// 返回 `(卷 → 页面列表, 根页面列表)`；无 `/` 的根页（术语表、关于等）
/// 单独返回，避免被当成"伪卷"生成只含空分组的目录。页面按最终 URL 稳定排序。
pub fn collect_pages(out: &Path, lang: &str) -> Result<PageScan, String> {
    let root = out.to_path_buf();
    let mut volumes: Volumes = BTreeMap::new();
    let mut roots: Vec<PageRef> = Vec::new();
    if !root.is_dir() {
        return Ok((volumes, roots));
    }
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| format!("读 {} 失败: {e}", dir.display()))?
            .filter_map(std::result::Result::ok)
            .collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            if ft.is_symlink() {
                return Err(format!("{} 是符号链接，拒绝处理", path.display()));
            }
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            let Ok(rel) = path.strip_prefix(&root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            // 按语言后缀筛选：zh 走无后缀文件，en 走 `.en.md`。
            let is_en = rel_str.ends_with(".en.md");
            if (lang == DEFAULT_LANGUAGE) == is_en {
                continue;
            }
            // 跳过索引与生成物
            if rel_str.ends_with("_index.md") || rel_str.ends_with("_index.en.md") {
                continue;
            }
            let key = logical_key(lang, &rel_str)?;
            let title = read_title(&path).unwrap_or_else(|| key.clone());
            let page = PageRef {
                href: url_for_key(lang, &key),
                key: key.clone(),
                title,
            };
            match key.split_once('/') {
                Some((volume, _)) => volumes.entry(volume.to_string()).or_default().push(page),
                None => roots.push(page),
            }
        }
    }
    for pages in volumes.values_mut() {
        pages.sort_by(|a, b| a.href.cmp(&b.href));
    }
    roots.sort_by(|a, b| a.href.cmp(&b.href));
    Ok((volumes, roots))
}

/// 暂存文件名 → 语言无关键：去掉 `.en.md` 与 `en/` 前缀、`.md` 后缀。
fn logical_key(lang: &str, rel: &str) -> Result<String, String> {
    let mut name = rel.to_string();
    if lang == DEFAULT_LANGUAGE {
        let Some(stripped) = name.strip_suffix(".md") else {
            return Err(format!("{name} 不是 Markdown"));
        };
        name = stripped.to_string();
    } else {
        let suffix = format!(".{lang}.md");
        if !name.ends_with(&suffix) {
            return Err(format!("{name} 缺少语言后缀 {suffix}"));
        }
        name.truncate(name.len().saturating_sub(suffix.len()));
    }
    if name.is_empty() {
        return Err(format!("{rel} 归一化后为空"));
    }
    Ok(name)
}

/// 卷名只允许普通路径组件：非空、非 `.`/`..`、不含 `/`、`\` 与控制字符。
fn safe_volume(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
}

/// 语言无关键 → 站内 URL（与 builder 的 `url_for` 保持一致）。
fn url_for_key(lang: &str, key: &str) -> String {
    let mut url = String::from("/");
    if lang != DEFAULT_LANGUAGE {
        url.push_str(lang);
        url.push('/');
    }
    url.push_str(key);
    url.push('/');
    url
}

/// 取页面 front matter 的 title；读不到返回 None。
fn read_title(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut lines = text.lines();
    if lines.next()?.trim() != "+++" {
        return None;
    }
    for line in lines {
        let line = line.trim();
        if line == "+++" {
            break;
        }
        if let Some(rest) = line.strip_prefix("title = ") {
            let value = rest.trim();
            if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                return Some(inner.replace("\\\"", "\""));
            }
        }
    }
    None
}

/// 为某语言生成全部卷的两套目录并写盘。
///
/// 一次 `write_all` 的两个写出目录（specs/086 T-21）。
///
/// 为什么打包成结构体：这两个目录必须**成对**出现（主路径 `static/` 与过渡
/// 双写的 `content/`），分开当事务参数既容易传反，也会把参数个数顶到 clippy 上限。
#[derive(Debug, Clone, Copy)]
pub struct TocDirs<'a> {
    /// 内容树（`content/`）：过渡双写目标。
    pub content: &'a Path,
    /// 站点静态目录（`static/`）：TOC JSON 的主写出目标（`load_data` 优先读这里）。
    pub data: &'a Path,
}

/// 为某语言生成全部卷的两套目录并写盘。
///
/// `summary_markdown`：zh 用 `docs/zh/SUMMARY.md`；en 没有独立 SUMMARY 时传 None
/// （英文侧按标题排序，分类目录同样可用 mu-lu-s 的分组）。
///
/// 写出位置见 `TocDirs`：主路径是站点 `static/`（specs/086 T-21）。
/// 为什么迁到 `static/`：`content/` 是"内容树"，构建期数据混在里面要靠
/// `ignored_content` 挡着不进产物，且容易与真实内容页混淆；`static/` 天然是
/// "原样复制"目录，用 `ignored_static` 精确排除即可。实测（zola 0.23.6）：
/// `load_data` 的搜索顺序是 **static 优先于 content**，所以模板里的
/// `load_data(path="toc.zh.json")` 完全不用改；`ignored_static` 按**完整相对路径**
/// 匹配，`**/toc.*.json` 同时覆盖根层与嵌套层。
pub fn write_all(
    dirs: TocDirs<'_>,
    lang: &str,
    volumes: &Volumes,
    roots: &[PageRef],
    summary_markdown: Option<&str>,
    catalog_markdown: &str,
    aliases: &AliasIndex,
) -> Result<(), String> {
    let mut report_total = BuildReport::default();
    // 先建全站目录：SUMMARY 第一个 `##` 之前的条目（结构上无卷属）组成前言组，
    // 供根页与 /summary/ 作为入口（术语表／人名表等在此可达）。
    //
    // **只用于根页**：卷目录不注入该组。2026-12-27 用户裁定（2.3／2.7）——前言组
    // （分类目录／版权说明／术语表／人名表等）在卷页上就是「A 上方那堆标题」，
    // 读者在词条页看到它们会误以为它们属于本卷。
    let summary = summary_markdown.unwrap_or("");
    let all: Vec<PageRef> = volumes
        .values()
        .flatten()
        .chain(roots.iter())
        .cloned()
        .collect();
    if !all.is_empty() {
        let (mut global, _) = toc::build_summary_toc("", lang, summary, &all, aliases);
        global.book = String::new();
        // 只保留当前语言真实存在的页面节点：英文侧没有术语表/关于等中文页，
        // 不能让它们以无链接标题的形式混进目录。
        let lang_keys: BTreeSet<&str> = all.iter().map(|p| p.key.as_str()).collect();
        for group in &mut global.groups {
            if group.title.is_empty() {
                group
                    .children
                    .retain(|n| n.key.as_deref().is_some_and(|k| lang_keys.contains(k)));
            }
        }
        // 空的前言组没有渲染价值，去掉（英文侧可能全部落空）。
        global
            .groups
            .retain(|g| !g.title.is_empty() || !g.children.is_empty());
        write_toc(dirs, &format!("toc.{lang}.json"), &global)?;
    }
    for (volume, pages) in volumes {
        if pages.is_empty() {
            continue;
        }
        // 卷名来自暂存目录名，直接拼进 TOC 文件名；拒绝路径分隔符、`..`
        // 与控制字符，避免把 toc.* 写到 content/ 之外。
        if !safe_volume(volume) {
            return Err(format!("不安全的卷目录名: {volume}"));
        }
        let (summary_toc, report) = toc::build_summary_toc(volume, lang, summary, pages, aliases);
        // 前言组不注入卷目录：它在卷页上就是「A 上方那堆标题」（2.3／2.7 裁定）。
        write_toc(dirs, &format!("toc.doc.{volume}.{lang}.json"), &summary_toc)?;
        report_total.missing_pages = report_total
            .missing_pages
            .saturating_add(report.missing_pages);
        report_total.aliases_resolved = report_total
            .aliases_resolved
            .saturating_add(report.aliases_resolved);
        report_total.aliases_ambiguous = report_total
            .aliases_ambiguous
            .saturating_add(report.aliases_ambiguous);
        report_total.aliases_unresolved = report_total
            .aliases_unresolved
            .saturating_add(report.aliases_unresolved);
        report_total.extra_pages = report_total.extra_pages.saturating_add(report.extra_pages);

        let (catalog_toc, report) =
            toc::build_catalog_toc(volume, "mu-lu-s", catalog_markdown, pages);
        write_toc(
            dirs,
            &format!("toc.catalog.{volume}.{lang}.json"),
            &catalog_toc,
        )?;
        report_total.missing_pages = report_total
            .missing_pages
            .saturating_add(report.missing_pages);
        report_total.extra_pages = report_total.extra_pages.saturating_add(report.extra_pages);
    }
    println!(
        "toc.lang={lang} volumes={} aliases_found={} aliases_ambiguous={} aliases_unresolved={} missing={} extra={}",
        volumes.len(),
        report_total.aliases_resolved,
        report_total.aliases_ambiguous,
        report_total.aliases_unresolved,
        report_total.missing_pages,
        report_total.extra_pages
    );
    Ok(())
}

fn write_toc(dirs: TocDirs<'_>, name: &str, toc: &Toc) -> Result<(), String> {
    let body = toc::to_json(toc).map_err(|e| format!("序列化 {name} 失败: {e}"))?;
    // 主路径：static/（`load_data` 优先读这里，且用 `ignored_static` 精确排除）。
    // 目录可能还没建（`copy_assets` 在这之后才跑），所以先按需创建。
    fs::create_dir_all(dirs.data)
        .map_err(|e| format!("建目录 {} 失败: {e}", dirs.data.display()))?;
    let primary = dirs.data.join(name);
    fs::write(&primary, &body).map_err(|e| format!("写 {} 失败: {e}", primary.display()))?;
    // 过渡双写：旧站点仍可能把数据目录指到 content/（`--content-out`），
    // `ignored_content` 的 `**/toc.*.json` 继续兜住它。等所有站点都切到
    // static/ 后删掉这一份（迁移说明见 MIGRATION-3.2.md）。
    let legacy = dirs.content.join(name);
    if legacy != primary {
        fs::write(&legacy, &body).map_err(|e| format!("写 {} 失败: {e}", legacy.display()))?;
    }
    Ok(())
}

/// 分类目录页（`mu-lu-s`）自己的侧栏目录：正文 H1 分类 → 页内锚点。
///
/// 该页跨全部卷，按卷生成的 `toc.catalog.*.json` 没有它的位置；而它的正文
/// 结构本身就是分类树（H1 是顶层分类）。这里只取 H1，写成一份 per-doc 的
/// `toc.doc.<doc_key>.<lang>.json`：主题按文档目录直出，条目链接为
/// `#<页内锚点>`，随页面滚动高亮当前分类。正文没有 H1 时不写文件，回退
/// 主题原有的全站目录。
/// `content_dir` 是**读** Markdown 的目录（要解析 `mu-lu-s.md` 的 H1），
/// `data_out` 是**写** TOC JSON 的目录（站点 `static/`，T-21）。
pub fn write_catalog_page_toc(
    content_dir: &Path,
    data_out: &Path,
    lang: &str,
    doc_key: &str,
) -> Result<(), String> {
    let file = if lang == DEFAULT_LANGUAGE {
        format!("{doc_key}.md")
    } else {
        format!("{doc_key}.{lang}.md")
    };
    let path = content_dir.join(&file);
    if !path.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("读 {} 失败: {e}", path.display()))?;
    let body = strip_staged_front_matter(&text);
    let items = catalog_h1_items(body, doc_key);
    if items.is_empty() {
        return Ok(());
    }
    let toc = Toc {
        version: toc::TOC_VERSION,
        book: doc_key.to_string(),
        title: read_title(&path),
        // 空标题顶层分组：主题直接平铺子项，不渲染分组头。
        groups: vec![toc::Node {
            title: String::new(),
            children: items,
            ..toc::Node::default()
        }],
    };
    write_toc(
        TocDirs {
            content: content_dir,
            data: data_out,
        },
        &format!("toc.doc.{doc_key}.{lang}.json"),
        &toc,
    )
}

/// 去掉构建器自己写的 TOML front matter。
fn strip_staged_front_matter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("+++") else {
        return text;
    };
    let Some(pos) = rest.find("\n+++") else {
        return text;
    };
    let after = &rest[pos.saturating_add(4)..];
    after.strip_prefix('\n').unwrap_or(after)
}

/// 收集正文 H1 分类（跳过代码块），每个标题取显式锚点或按标题 slug 兜底。
///
/// `PREAMBLE_HEADINGS` 里的标题（前言／关于）**不进侧栏**（2026-12-27 用户裁定，2.8）：
/// 它们是版式说明而不是分类，留在侧栏最上面会让读者以为「前言」也是哲学分类；
/// 内容本身仍留在正文里（首页另有入口）。
fn catalog_h1_items(body: &str, doc_key: &str) -> Vec<toc::Node> {
    let mut items = Vec::new();
    let mut in_fence = false;
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        let (title, explicit) = split_heading_anchor(rest);
        if title.is_empty() || PREAMBLE_HEADINGS.contains(&title.trim()) {
            continue;
        }
        let anchor = match explicit {
            Some(id) => id.to_string(),
            None => crate::heading_slug(title),
        };
        if anchor.is_empty() {
            continue;
        }
        let key = format!("{doc_key}#{anchor}");
        items.push(toc::Node {
            title: title.to_string(),
            href: Some(format!("#{anchor}")),
            key: Some(key.clone()),
            keys: vec![key],
            ..toc::Node::default()
        });
    }
    items
}

/// 不进分类目录侧栏的 H1：版式性标题（不是哲学分类）。
const PREAMBLE_HEADINGS: &[&str] = &["前言", "关于"];

/// 标题 → (文字, 显式锚点)；识别构建器注入的尾部 `{#id}`。
fn split_heading_anchor(text: &str) -> (&str, Option<&str>) {
    let text = text.trim_end();
    if text.ends_with('}')
        && let Some(pos) = text.rfind("{#")
    {
        let id = &text[pos.saturating_add(2)..text.len().saturating_sub(1)];
        if !id.is_empty() && !id.chars().any(char::is_whitespace) {
            return (text[..pos].trim_end(), Some(id));
        }
    }
    (text, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_key_strips_language() {
        assert_eq!(logical_key("zh", "a/alpha.md").unwrap(), "a/alpha");
        assert_eq!(logical_key("en", "a/alpha.en.md").unwrap(), "a/alpha");
    }

    #[test]
    fn url_matches_layout() {
        assert_eq!(url_for_key("zh", "a/alpha"), "/a/alpha/");
        assert_eq!(url_for_key("en", "a/alpha"), "/en/a/alpha/");
    }

    #[test]
    fn rejects_unsafe_volume_names() {
        assert!(safe_volume("a"));
        assert!(safe_volume("shu-yu-biao"));
        assert!(!safe_volume(""));
        assert!(!safe_volume("."));
        assert!(!safe_volume(".."));
        assert!(!safe_volume("a/b"));
        assert!(!safe_volume("a\\b"));
        assert!(!safe_volume("a\nb"));
    }

    #[test]
    fn splits_explicit_anchor() {
        assert_eq!(split_heading_anchor("关于 {#关于}"), ("关于", Some("关于")));
        assert_eq!(
            split_heading_anchor("科学、逻辑与数学 {#科学逻辑与数学}"),
            ("科学、逻辑与数学", Some("科学逻辑与数学"))
        );
        assert_eq!(split_heading_anchor("无锚点"), ("无锚点", None));
        assert_eq!(split_heading_anchor("坏锚点 {#}"), ("坏锚点 {#}", None));
    }

    #[test]
    fn catalog_page_items_are_h1_anchors() {
        let body = "* [日志](qian-yan/a.md)\n\n# 西方哲学史 {#西方哲学史}\n\n* [术语表](shu-yu-biao.md)\n\n## 不是 H1\n\n# 价值理论 {#价值理论}\n";
        let items = catalog_h1_items(body, "mu-lu-s");
        let titles: Vec<_> = items.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["西方哲学史", "价值理论"]);
        assert_eq!(items[0].href.as_deref(), Some("#西方哲学史"));
        assert_eq!(items[0].key.as_deref(), Some("mu-lu-s#西方哲学史"));
        assert_eq!(items[1].keys, ["mu-lu-s#价值理论"]);
    }

    /// 前言／关于不进分类目录侧栏（2026-12-27 裁定 2.8）：它们是版式说明，
    /// 不是哲学分类；留在侧栏最上面会让读者以为「前言」也是一个分类。
    #[test]
    fn catalog_page_items_skip_preamble_headings() {
        let body =
            "# 前言 {#前言}\n\n* [x](x.md)\n\n# 关于 {#关于}\n\n# 西方哲学史 {#西方哲学史}\n";
        let items = catalog_h1_items(body, "mu-lu-s");
        let titles: Vec<_> = items.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["西方哲学史"], "前言与关于必须被排除");
    }

    #[test]
    fn catalog_page_items_skip_fenced_headings() {
        let body = "# 真分类 {#真分类}\n\n```\n# 假标题 {#假标题}\n```\n";
        let items = catalog_h1_items(body, "mu-lu-s");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "真分类");
    }

    #[test]
    fn catalog_page_toc_round_trips() {
        let dir = std::env::temp_dir().join(format!("sep-cat-page-{}", std::process::id()));
        let data = dir.join("static");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(
            dir.join("mu-lu-s.md"),
            "+++\ntitle = \"分类目录\"\n+++\n\n# 西方哲学史 {#西方哲学史}\n\n* [术语表](x.md)\n",
        )
        .unwrap();
        // T-21：读 Markdown 在 content/（这里就用 dir），写 TOC 在 static/。
        write_catalog_page_toc(&dir, &data, "zh", "mu-lu-s").unwrap();
        let raw = fs::read_to_string(data.join("toc.doc.mu-lu-s.zh.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["title"], "分类目录");
        assert_eq!(value["groups"][0]["children"][0]["href"], "#西方哲学史");
        assert_eq!(
            value["groups"][0]["children"][0]["key"],
            "mu-lu-s#西方哲学史"
        );
        // 过渡双写：content/ 侧也有一份（旧站点仍可能读这里）。
        assert!(dir.join("toc.doc.mu-lu-s.zh.json").is_file());
        fs::remove_dir_all(&dir).ok();
    }
}
