//! `sepctl site`：主题的一站式站点命令（init / build）。
//!
//! 目标是把部署复杂度从几百行 GitHub Action 收进主题：
//! - `site build` 自动识别 GitBook 结构（`.gitbook.yaml`/`SUMMARY.md`）、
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
    /// 构建站点（自动识别 GitBook / SEP-CN / Zola 布局）。
    Build {
        /// 站点根目录（含 zola.toml 与 content/themes）。
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// 内容源目录；缺省自动探测 `docs/` 或根目录 GitBook。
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
        ),
        SiteCommand::Init { root, force } => init(&root, force),
    }
}

#[allow(clippy::too_many_arguments)]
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
    let is_sep = source
        .map(|_| {
            source_dir.join("zh").join("SUMMARY.md").is_file() && source_dir.join("en").is_dir()
        })
        .unwrap_or(detected_sep);
    let is_gitbook = !is_sep
        && (source.is_some() || detected_gitbook)
        && (source_dir.join(".gitbook.yaml").is_file() || source_dir.join("SUMMARY.md").is_file());

    let content_abs = root.join(content_out);
    let static_abs = root.join(static_out);
    if let Some(site) = site {
        if !root.join(site).is_file() && !site.is_file() {
            eprintln!("error: 找不到站点配置 {}", site.display());
            return EXIT_USAGE;
        }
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
    if check {
        if let Err(code) = run_checks(&root, &public, base_url) {
            return code;
        }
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
    match sepctl_core::sitecheck::linkcheck_with_base(public, &ignore, base_url.as_deref()) {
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

const INIT_WORKFLOW: &str = r#"name: Deploy site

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
    uses: taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v2
    with:
      theme-path: themes/zola-sep
      args: --minify --check
"#;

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
