//! `sepctl site`：主题的一站式站点命令（init / build）。
//!
//! 目标是把部署复杂度从几百行 GitHub Action 收进主题：
//! - `site build` 自动识别 `GitBook` 结构（`.gitbook.yaml`/`SUMMARY.md`）、
//!   SEP-CN 旧布局（`docs/zh` + `docs/en`）或纯 Zola 站点，完成暂存 → 渲染 →
//!   Pagefind → 首图去 lazy → 可选链接/锚点与烟雾检查；
//! - `site init` 生成最小 `zola.toml` 与 Pages 工作流（已生成的配置不覆盖）。

use clap::Subcommand;
use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `sepctl site` 的子命令。
#[derive(Debug, Subcommand)]
pub enum SiteCommand {
    /// 构建站点（自动识别 `GitBook` / SEP-CN / Zola 布局）。
    Build {
        /// 站点根目录（含 zola.toml 与 content/themes）。
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// 内容源目录；缺省自动探测 `docs/` 或根目录 `GitBook`。
        #[arg(long)]
        source: Option<PathBuf>,
        /// 暂存输出目录（相对站点根）。
        #[arg(long = "content-out", default_value = "content")]
        content_out: PathBuf,
        /// 静态资源输出目录（相对站点根）。
        #[arg(long = "static-out", default_value = "static")]
        static_out: PathBuf,
        /// 站点身份/构建配置（兼容显式 `site.toml`/`zola.toml`；缺省自动探测）。
        #[arg(long)]
        site: Option<PathBuf>,
        /// 传给 `zola build` 的 `--minify`。
        #[arg(long)]
        minify: bool,
        /// 覆盖 `base_url`（如 GitHub Actions 由 configure-pages 解析的部署地址）；
        /// 同时用于传给 `zola build` 与 `--check` 的站内链接前缀校验。
        #[arg(long = "base-url")]
        base_url: Option<String>,
        /// 跳过 Pagefind 索引。
        #[arg(long = "skip-pagefind")]
        skip_pagefind: bool,
        /// 构建后运行站内链接检查和可选部署烟雾断言。
        #[arg(long)]
        check: bool,
        /// 跳过「config.languages 每种语言都要有内容」检查（临时调试用）。
        #[arg(long = "skip-language-check")]
        skip_language_check: bool,
    },
    /// 生成最小站点配置与 GitHub Pages 工作流。
    Init {
        /// 站点根目录。
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// 覆盖已存在的文件（默认保护不覆盖）。
        #[arg(long)]
        force: bool,
    },
}

/// 执行 `sepctl site`。
pub fn run(command: SiteCommand, _format: OutputFormat) -> u8 {
    match command {
        SiteCommand::Build {
            root,
            source,
            content_out,
            static_out,
            site,
            minify,
            base_url,
            skip_pagefind,
            check,
            skip_language_check,
        } => build(
            &root,
            source.as_deref(),
            &content_out,
            &static_out,
            site.as_deref(),
            minify,
            base_url.as_deref(),
            skip_pagefind,
            check,
            skip_language_check,
        ),
        SiteCommand::Init { root, force } => init(&root, force),
    }
}

#[allow(
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "站点构建入口集中透传 CLI 开关，拆分会割裂参数到行为的对应关系"
)]
fn build(
    root: &Path,
    source: Option<&Path>,
    content_out: &Path,
    static_out: &Path,
    site: Option<&Path>,
    minify: bool,
    base_url: Option<&str>,
    skip_pagefind: bool,
    check: bool,
    skip_language_check: bool,
) -> u8 {
    let root = match fs::canonicalize(root) {
        Ok(path) if path.is_dir() => path,
        Ok(path) => {
            eprintln!("error: {} 不是目录", path.display());
            return EXIT_USAGE;
        }
        Err(error) => {
            eprintln!("error: 无法解析站点根 {}：{error}", root.display());
            return EXIT_USAGE;
        }
    };
    if let Err(error) = std::env::set_current_dir(&root) {
        eprintln!("error: 进入 {} 失败：{error}", root.display());
        return EXIT_FAIL;
    }

    // 源目录与布局探测：显式 --source 优先；否则 docs/zh + docs/en 视为 SEP-CN 布局，
    // 根目录 `.gitbook.yaml` 或 `SUMMARY.md` 视为通用 GitBook，否则直接 Zola。
    let sep_docs = root.join("docs");
    let detected_sep =
        sep_docs.join("zh").join("SUMMARY.md").is_file() && sep_docs.join("en").is_dir();
    let detected_gitbook =
        root.join(".gitbook.yaml").is_file() || root.join("SUMMARY.md").is_file();
    let source_dir = source
        .map(|path| root.join(path))
        .or_else(|| detected_sep.then(|| sep_docs.clone()))
        .unwrap_or_else(|| root.clone());
    let is_sep = source.map_or(detected_sep, |_| {
        source_dir.join("zh").join("SUMMARY.md").is_file() && source_dir.join("en").is_dir()
    });
    let is_gitbook = !is_sep
        && (source.is_some() || detected_gitbook)
        && (source_dir.join(".gitbook.yaml").is_file() || source_dir.join("SUMMARY.md").is_file());

    let content_abs = root.join(content_out);
    let static_abs = root.join(static_out);
    if let Some(site) = site
        && !root.join(site).is_file()
        && !site.is_file()
    {
        eprintln!("error: 找不到站点配置 {}", site.display());
        return EXIT_USAGE;
    }
    if is_sep {
        let site_path = site
            .map(|path| {
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    root.join(path)
                }
            })
            .or_else(|| {
                ["site.toml", "sep-site.toml", "zola.toml"]
                    .iter()
                    .map(|name| root.join(name))
                    .find(|path| path.is_file())
            });
        println!("stage: sep-cn ({})", source_dir.display());
        if let Err(error) =
            sepctl_site::run(&source_dir, &content_abs, &static_abs, site_path.as_deref())
        {
            eprintln!("error: 内容暂存失败：{error}");
            return EXIT_FAIL;
        }
    } else if is_gitbook {
        println!("stage: gitbook ({})", source_dir.display());
        if let Err(error) =
            sepctl_site::gitbook::stage_gitbook(&source_dir, &content_abs, &static_abs)
        {
            eprintln!("error: GitBook 暂存失败：{error}");
            return EXIT_FAIL;
        }
    } else if !root.join("content").is_dir() {
        eprintln!("error: 既不是 GitBook/SEP-CN 内容布局，也没有 content/ 目录");
        return EXIT_USAGE;
    }

    // 语言完整性（specs/086 T-35）：Zola 对"声明了语言但没有该语言文件"不会失败，
    // 而是给该语言生成一份空壳页（实测：`/ar/index.html` 的 h1 为空）。空壳页
    // 在 CI 里完全看不出来，所以在这里先点名。
    if !skip_language_check {
        match check_language_completeness(&root) {
            Ok(0) => {}
            Ok(empty) => {
                eprintln!("error: config 声明了 {empty} 种没有内容的语言（详见上）");
                return EXIT_FAIL;
            }
            Err(error) => {
                eprintln!("warn: 语言完整性检查未执行：{error}");
            }
        }
    }

    // Zola 的内部模板（如 `internal/alias.html`）按精确名注册，主题前缀覆盖对它
    // 无效（实测），只有站点层的 `templates/internal/alias.html` 能替换；因此渲染
    // 之前先补脚手架，否则别名页是无 noindex、无 canonical 的裸跳转，会被搜索引擎
    // 当成重复入口。已存在的站点模板一律不覆盖（用户自定义优先）。
    match ensure_alias_template(&root) {
        Ok(true) => println!("wrote: templates/internal/alias.html"),
        Ok(false) => {}
        Err(error) => {
            eprintln!("error: 别名页模板脚手架失败：{error}");
            return EXIT_FAIL;
        }
    }

    // Zola 渲染
    let mut zola = Command::new("zola");
    zola.arg("build");
    if minify {
        zola.arg("--minify");
    }
    if let Some(url) = base_url {
        zola.args(["--base-url", url]);
    }
    match zola.status() {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("error: zola build 失败（退出码 {:?}）", status.code());
            return EXIT_FAIL;
        }
        Err(error) => {
            eprintln!("error: 无法运行 zola：{error}（需 Zola 0.23.6 在 PATH）");
            return EXIT_FAIL;
        }
    }

    let public = root.join("public");
    // 顺序：zola build → 清理构建期数据 → Pagefind。
    // `toc.*.json` / `sidebar*.json` 只供模板在构建期 `load_data` 读取，渲染后被
    // zola 原样复制进 public（线上单个 58 KB、全站约 11 MB 且公开可达），
    // 因此在 Pagefind 之前删掉：既能缩小部署面，也省去 Pagefind 遍历死数据。
    match sepctl_core::sitecheck::purge_build_only_assets(&public) {
        Ok(removed) => println!("purge: 删除 {} 个构建期数据文件", removed.len()),
        Err(error) => {
            eprintln!("error: 清理构建期数据失败：{error}");
            return EXIT_FAIL;
        }
    }
    if !skip_pagefind {
        match Command::new("pagefind")
            .args(["--site", &public.display().to_string()])
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                eprintln!("error: pagefind 失败（退出码 {:?}）", status.code());
                return EXIT_FAIL;
            }
            Err(error) => {
                eprintln!("warn: 未运行 Pagefind（{error}）；如需搜索请安装 pagefind extended");
            }
        }
    }
    if let Err(error) = sepctl_core::sitecheck::eager_first_image(&public) {
        eprintln!("error: eager-first-image 失败：{error}");
        return EXIT_FAIL;
    }
    if check && let Err(code) = run_checks(&root, &public, base_url) {
        return code;
    }
    println!("site build 完成：{}", public.display());
    EXIT_OK
}

fn run_checks(root: &Path, public: &Path, base_override: Option<&str>) -> Result<(), u8> {
    let ignore = root.join("tools").join("linkcheck-ignore.txt");
    // 显式 `--base-url`（部署工作流传入的 configure-pages 地址）优先，
    // 否则读站点配置里的 base_url。
    let base_url = base_override
        .map(str::to_string)
        .or_else(|| site_base_url(root));
    // 站点 `[link_checker]` 的 skip_prefixes／skip_anchor_prefixes 与 zola check 共用
    // 同一份配置（单一事实源）；精确「页|链接」豁免仍在 tools/linkcheck-ignore.txt。
    let (skip_prefixes, skip_anchor_prefixes) = sepctl_core::sitecheck::link_checker_skips(root);
    match sepctl_core::sitecheck::linkcheck_full(
        public,
        &ignore,
        base_url.as_deref(),
        &skip_prefixes,
        &skip_anchor_prefixes,
    ) {
        Ok(report) => {
            println!(
                "linkcheck: pages={} links={} broken={} ignored={}",
                report.pages,
                report.links,
                report.broken.len(),
                report.ignored
            );
            if !report.broken.is_empty() {
                for (page, raw, reason) in report.broken.iter().take(20) {
                    eprintln!("  [{reason}] {page} -> {raw}");
                }
                return Err(EXIT_FAIL);
            }
        }
        Err(error) => {
            eprintln!("error: linkcheck 失败：{error}");
            return Err(EXIT_FAIL);
        }
    }
    // sitemap 30k 拆分阈值预警：与独立 gate 同口径，`site build --check` 时也跑（部署链默认带 --check）。
    // 站点显式关闭 generate_sitemap 时跳过，避免无意义的 missing warn 噪声。
    if site_sitemap_enabled(root) {
        let content_dir = root.join("content");
        let content_arg = content_dir.is_dir().then_some(content_dir.as_path());
        match sepctl_core::sitemap::check(public, content_arg) {
            Ok(report) => {
                println!(
                    "sitemap-budget: entries={} source={} urls={} warn_at={} split_at={}",
                    report.entries,
                    report.source,
                    report.urls,
                    sepctl_core::sitemap::WARN_THRESHOLD,
                    sepctl_core::sitemap::ZOLA_SPLIT_THRESHOLD
                );
                for finding in &report.findings {
                    if finding.level == sepctl_core::format::Level::Error {
                        eprintln!("  sitemap-budget: {}", finding.message);
                    } else {
                        println!("  sitemap-budget warn: {}", finding.message);
                    }
                }
                if report.has_errors() {
                    return Err(EXIT_FAIL);
                }
            }
            Err(error) => {
                eprintln!("error: sitemap-budget 失败：{error}");
                return Err(EXIT_FAIL);
            }
        }
    }
    let smoke = root.join("tests").join("deploy-smoke.toml");
    if smoke.is_file() {
        match sepctl_core::sitecheck::check_smoke(public, &smoke) {
            Ok((count, errors)) => {
                if errors.is_empty() {
                    println!("smoke: 通过 {count} 条用例");
                } else {
                    for error in errors {
                        eprintln!("smoke: {error}");
                    }
                    return Err(EXIT_FAIL);
                }
            }
            Err(error) => {
                eprintln!("error: smoke 失败：{error}");
                return Err(EXIT_FAIL);
            }
        }
    }
    Ok(())
}

/// 站点配置是否启用 sitemap（`generate_sitemap = false` 时跳过 sitemap-budget 检查）。
fn site_sitemap_enabled(root: &Path) -> bool {
    for name in ["zola.toml", "config.toml"] {
        let Ok(text) = std::fs::read_to_string(root.join(name)) else {
            continue;
        };
        if text
            .lines()
            .any(|line| line.trim() == "generate_sitemap = false")
        {
            return false;
        }
    }
    true
}

/// 语言完整性：返回「声明了但没有内容的语言」个数（0 即通过）；诊断打到 stderr。
///
/// 读站点 `zola.toml`（缺失时回退 `config.toml`）。两者都没有时什么也不做——
/// 那是 `zola build` 自己会报的错。
fn check_language_completeness(root: &Path) -> Result<usize, String> {
    let config_path = ["zola.toml", "config.toml"]
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file());
    let Some(config_path) = config_path else {
        return Ok(0);
    };
    let text = fs::read_to_string(&config_path)
        .map_err(|error| format!("读不到 {}：{error}", config_path.display()))?;
    let config: toml::Value = toml::from_str(&text)
        .map_err(|error| format!("{} 不是合法 TOML：{error}", config_path.display()))?;
    let report = sepctl_core::languages::check(root, &config)
        .map_err(|error| format!("语言完整性检查失败：{error}"))?;
    for finding in &report.findings {
        match finding.level {
            sepctl_core::format::Level::Error => eprintln!("error: {}", finding.message),
            sepctl_core::format::Level::Warn => eprintln!("warn: {}", finding.message),
        }
    }
    if !report.has_errors() {
        println!(
            "languages: {} 种语言 / {} 个 Markdown 文件，全部有内容",
            report.declared.len(),
            report.files
        );
    }
    Ok(if report.has_errors() {
        report.findings.len()
    } else {
        0
    })
}

/// 从站点配置里读 `base_url`（zola.toml 优先，其次旧 site.toml/sep-site.toml）。
/// 只读顶层 `base_url = "..."`，给 linkcheck 提供子路径前缀。
fn site_base_url(root: &Path) -> Option<String> {
    for name in ["zola.toml", "site.toml", "sep-site.toml"] {
        let path = root.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if let Some(after) = line.strip_prefix("base_url") {
                let after = after.trim();
                if let Some(value) = after.strip_prefix('=') {
                    let value = value.trim().trim_start_matches('"').trim_end_matches('"');
                    if !value.is_empty() {
                        return Some(value.to_string());
                    }
                }
            }
        }
    }
    None
}

/// 站点层别名页模板的相对路径。
const ALIAS_TEMPLATE_REL: &str = "templates/internal/alias.html";

/// 别名页脚手架：跳转目标由 Zola 以 `url` 传入，`noindex` + `canonical` 消除重复入口。
///
/// 不能引用 `config` / `lang`：Zola 渲染 `internal/alias.html` 时只注入 `url`，
/// 其他变量一律"未定义"而报错（已实测）。`{{ url }}` 保持原值不做 `escape_xml`：
/// href 与 refresh 的 URL 需要可用的原字符，而 Tera 默认的 HTML 自动转义已处理
/// `"` / `<` / `>`；`url` 来自 Zola 对本站 permalink 的生成结果，属可信来源。
const ALIAS_TEMPLATE: &str = r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<meta name="robots" content="noindex, follow">
<meta http-equiv="refresh" content="0; url={{ url }}">
<link rel="canonical" href="{{ url }}">
<title>Redirect</title>
</head>
<body>
<p><a href="{{ url }}">Redirect</a></p>
</body>
</html>
"#;

/// 确保站点根存在 `templates/internal/alias.html`；返回是否**新建**。
///
/// 已存在即原样保留（用户自定义优先）：站点层模板可以覆盖 Zola 内置的
/// `internal/alias.html`，而主题层的前缀覆盖对内建模板无效，所以这个文件
/// 只能落在站点仓库里。
fn ensure_alias_template(root: &Path) -> Result<bool, String> {
    let path = root.join(ALIAS_TEMPLATE_REL);
    if path.is_file() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建 {} 失败：{error}", parent.display()))?;
    }
    fs::write(&path, ALIAS_TEMPLATE)
        .map_err(|error| format!("写入 {} 失败：{error}", path.display()))?;
    Ok(true)
}

const INIT_ZOLA: &str = r#"base_url = "https://example.com/"
title = "My Docs"
theme = "zola-sep"
default_language = "en"
generate_sitemap = true
generate_robots_txt = true

[markdown]
bottom_footnotes = true
lazy_async_image = true
insert_anchor_links = "right"
external_links_class = "external-link"
github_alerts = true

[markdown.highlighting]
style = "class"
light_theme = "github-light-high-contrast"
dark_theme = "github-dark"

# 主题选项：[extra.sep] 可覆盖全部行为开关（见主题 content/docs/configuration.md）。
[extra.sep]
# pagefind = true   # 安装 Pagefind 后开启搜索

# 站点身份：品牌、导航、仓库、编辑入口、分享图（[extra.sep.site]）。
# [extra.sep.site]
# github = "https://github.com/you/repo"
# logo = "logo.svg"
# [extra.sep.site.brand]
# zh = "我的文档"
# [[extra.sep.site.nav]]
# key = "nav_home"
# path = "@/_index.md"
# labels = { zh = "首页", en = "Home" }
"#;

const INIT_WORKFLOW: &str = r"name: Deploy site

# 薄调用工作流：部署逻辑全部在主题仓注册的可复用工作流里
# （checkout 子模块 → 解析 Pages 地址 → 注册复合 action site-build → 上传并部署）。
# 调用方顶层 permissions 是被调工作流权限的上限：pages: write 与 id-token: write 必需；
# 启用 sync-submodules 时还需要 contents: write。

on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: pages
  cancel-in-progress: false

jobs:
  deploy:
    uses: taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3
    with:
      theme-path: themes/zola-sep
      args: --minify --check
";

fn init(root: &Path, force: bool) -> u8 {
    let root = root.to_path_buf();
    if let Err(error) = fs::create_dir_all(root.join(".github/workflows")) {
        eprintln!("error: 创建目录失败：{error}");
        return EXIT_FAIL;
    }
    let files = [
        (root.join("zola.toml"), INIT_ZOLA),
        (root.join(".github/workflows/pages.yml"), INIT_WORKFLOW),
    ];
    for (path, body) in files {
        if path.exists() && !force {
            println!("skip: {}（已存在；--force 覆盖）", path.display());
            continue;
        }
        if let Err(error) = fs::write(&path, body) {
            eprintln!("error: 写 {} 失败：{error}", path.display());
            return EXIT_FAIL;
        }
        println!("wrote: {}", path.display());
    }
    println!(
        "下一步：git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep"
    );
    println!("（-b main 会把 branch = main 写进 .gitmodules；不要省略）");
    println!("然后：git add . && git commit && git push（GitHub Pages Source 选 GitHub Actions）");
    EXIT_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 临时站点根（每个用例独立，避免并行测试互相踩）。
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-sitecmd-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        fs::create_dir_all(&dir).expect("建临时站点根");
        dir
    }

    #[test]
    fn alias_template_is_written_once_and_carries_noindex() {
        let root = scratch("alias-new");
        assert!(
            ensure_alias_template(&root).expect("首次创建"),
            "首次应新建"
        );
        let path = root.join(ALIAS_TEMPLATE_REL);
        assert!(path.is_file(), "{} 未创建", path.display());
        let body = fs::read_to_string(&path).expect("读模板");
        // 脚手架必须带 noindex/canonical，并且只引用 Tera 注入的 url。
        assert!(body.contains("noindex"), "{body}");
        assert!(body.contains("rel=\"canonical\""), "{body}");
        assert!(body.contains("{{ url }}"), "{body}");
        assert!(!body.contains("config"), "别名模板不得引用 config：{body}");
        assert!(!body.contains("lang"), "别名模板不得引用 lang：{body}");
        // 第二次运行不再覆盖：先写哨兵，再跑一次，内容必须原样保留。
        fs::write(&path, "# sentinel\n").expect("写哨兵");
        assert!(
            !ensure_alias_template(&root).expect("再跑一次"),
            "已存在时不应新建"
        );
        assert_eq!(
            fs::read_to_string(&path).expect("读回哨兵"),
            "# sentinel\n",
            "已存在的站点模板不得被脚手架覆盖"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// 调用顺序的常量断言：清理必须在 `zola build` 之后、Pagefind 之前，
    /// 别名模板必须在 `zola build` 之前。顺序本身写在 `build()` 的注释里，
    /// 这条用例把「清理对象」钉死，防止有人把 toc.* 从名单里删掉。
    #[test]
    fn purge_targets_are_the_build_only_data_files() {
        let root = scratch("order");
        let public = root.join("public");
        fs::create_dir_all(&public).expect("建产物目录");
        fs::write(public.join("toc.doc.a.zh.json"), b"{}").expect("写 toc");
        fs::write(public.join("index.html"), "<p>x</p>").expect("写页面");
        let removed = sepctl_core::sitecheck::purge_build_only_assets(&public).expect("清理");
        assert_eq!(removed, vec!["toc.doc.a.zh.json".to_string()]);
        assert!(public.join("index.html").is_file(), "页面必须保留");
        let _ = fs::remove_dir_all(&root);
    }

    /// 本机 PATH 里有没有 `zola`（真构建用例的前提；没有就跳过，不联网也不失败）。
    fn zola_on_path() -> bool {
        Command::new("zola")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// 真跑一次最小 `zola build`，验证"zola 会把 `content/toc.*.json` 原样复制进
    /// `public/`"这条经验事实，以及 `purge_build_only_assets` 在真实产物上的行为。
    ///
    /// 需要 zola 在 PATH（本机 0.23.6）；CI 的文本门禁腿没装 zola 时直接跳过，
    /// 因为这条断言的前提就是"有 zola"，用桩替换没有意义。不引入任何网络依赖。
    #[test]
    fn real_build_copies_toc_json_and_purge_removes_it() {
        if !zola_on_path() {
            eprintln!("跳过：PATH 里没有 zola（真构建用例只在装了 Zola 0.23.6 的环境跑）");
            return;
        }
        let root = scratch("real-zola");
        fs::create_dir_all(root.join("content")).expect("建 content");
        fs::write(
            root.join("zola.toml"),
            "base_url = \"https://example.org/\"\ntitle = \"T\"\n",
        )
        .expect("写配置");
        fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"Home\"\n+++\n正文\n",
        )
        .expect("写首页");
        fs::write(root.join("content/toc.zh.json"), "{\"version\":1}\n").expect("写 toc 数据");
        // Zola 要求站点有 templates/ 或 theme；这里只放一个最小首页模板。
        fs::create_dir_all(root.join("templates")).expect("建 templates");
        fs::write(
            root.join("templates/index.html"),
            "<!DOCTYPE html><html><body>{{ section.title }}</body></html>\n",
        )
        .expect("写首页模板");

        let status = Command::new("zola")
            .arg("build")
            .current_dir(&root)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("运行 zola build");
        assert!(status.success(), "zola build 失败：{status:?}");

        let public = root.join("public");
        assert!(
            public.join("toc.zh.json").is_file(),
            "前提不成立：zola 应把 content/toc.zh.json 复制进产物"
        );
        let removed = sepctl_core::sitecheck::purge_build_only_assets(&public).expect("清理");
        assert_eq!(removed, vec!["toc.zh.json".to_string()]);
        assert!(!public.join("toc.zh.json").exists(), "构建期数据应被删除");
        assert!(public.join("index.html").is_file(), "页面必须保留");
        let _ = fs::remove_dir_all(&root);
    }

    /// T-21：`ignored_static` 能挡住 `static/` 里的构建期数据，且 `load_data` 仍读得到。
    ///
    /// 这条钉的是实测出来的两件事（zola 0.23.6）：
    /// * `ignored_static` 按**完整路径**匹配，必须写 `**/toc.*.json`；
    /// * `load_data` 的搜索顺序是 **static 优先于 content**——因此 T-21 把数据
    ///   主写到 `static/` 后，模板里 `load_data(path="toc.zh.json")` 不用改。
    #[test]
    fn ignored_static_hides_toc_data_but_load_data_still_reads_it() {
        if !zola_on_path() {
            eprintln!("跳过：PATH 里没有 zola（真构建用例只在装了 Zola 0.23.6 的环境跑）");
            return;
        }
        let root = scratch("ignored-static");
        fs::create_dir_all(root.join("content")).expect("建 content");
        fs::create_dir_all(root.join("static/sub")).expect("建 static");
        fs::create_dir_all(root.join("templates")).expect("建 templates");
        fs::write(
            root.join("zola.toml"),
            "base_url = \"https://example.org/\"\ntitle = \"T\"\nignored_static = [\"**/toc.*.json\", \"**/toc.json\", \"**/sidebar*.json\"]\n",
        )
        .expect("写配置");
        fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"Home\"\n+++\n正文\n",
        )
        .expect("写首页");
        // 站点侧的 toc 数据（模拟构建器主写到 static/）。
        fs::write(root.join("static/toc.zh.json"), "{\"from\":\"static\"}\n")
            .expect("写 static toc");
        fs::write(
            root.join("static/toc.doc.a.zh.json"),
            "{\"from\":\"static\"}\n",
        )
        .expect("写 static doc toc");
        // 嵌套层同样要被挡（实证裸 glob 命不中它）。
        fs::write(
            root.join("static/sub/toc.zh.json"),
            "{\"from\":\"nested\"}\n",
        )
        .expect("写嵌套 toc");
        // 普通静态资源不能被误伤。
        fs::write(root.join("static/keep.css"), "a{}\n").expect("写 keep.css");
        fs::write(
            root.join("templates/index.html"),
            "<!DOCTYPE html><html><body>TOC={{ load_data(path=\"toc.zh.json\") | json_encode() }}</body></html>\n",
        )
        .expect("写模板");

        let status = Command::new("zola")
            .arg("build")
            .current_dir(&root)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("运行 zola build");
        assert!(status.success(), "zola build 失败：{status:?}");

        let public = root.join("public");
        // ① 三份 toc 数据都不进产物。
        for name in ["toc.zh.json", "toc.doc.a.zh.json", "sub/toc.zh.json"] {
            assert!(
                !public.join(name).exists(),
                "ignored_static 未挡住 {name}（必须用 **/ 前缀）"
            );
        }
        // ② 普通静态资源仍然复制。
        assert!(public.join("keep.css").is_file(), "静态资源被误伤");
        // ③ load_data 仍读得到（static 优先）。
        let html = fs::read_to_string(public.join("index.html")).expect("读产物首页");
        assert!(
            html.contains("from") && html.contains("static"),
            "load_data 没从 static 读到 toc 数据：{html}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// 真跑一次最小 `zola build` + 别名页：脚手架落盘后，别名产物必须带
    /// `noindex` 与 `canonical`（替换 Zola 内置的裸跳转模板）。
    #[test]
    fn real_build_uses_the_alias_scaffold() {
        if !zola_on_path() {
            eprintln!("跳过：PATH 里没有 zola（别名页模板用例只在装了 Zola 0.23.6 的环境跑）");
            return;
        }
        let root = scratch("real-alias");
        fs::create_dir_all(root.join("content")).expect("建 content");
        fs::write(
            root.join("zola.toml"),
            "base_url = \"https://example.org/\"\ntitle = \"T\"\n",
        )
        .expect("写配置");
        fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"Home\"\n+++\n正文\n",
        )
        .expect("写首页");
        fs::write(
            root.join("content/old.md"),
            "+++\ntitle = \"Old\"\naliases = [\"/legacy/\"]\n+++\n正文\n",
        )
        .expect("写带别名的页面");
        assert!(
            ensure_alias_template(&root).expect("落脚手架"),
            "应新建模板"
        );

        let status = Command::new("zola")
            .arg("build")
            .current_dir(&root)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("运行 zola build");
        assert!(status.success(), "zola build 失败：{status:?}");

        let alias_page = root.join("public").join("legacy").join("index.html");
        let html = fs::read_to_string(&alias_page).expect("读别名页");
        assert!(html.contains("noindex"), "别名页缺少 noindex：{html}");
        assert!(
            html.contains("rel=\"canonical\" href=\"https://example.org/old/\""),
            "别名页缺少 canonical：{html}"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
