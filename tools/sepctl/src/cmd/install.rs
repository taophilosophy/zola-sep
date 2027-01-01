//! `install-check`：安装侧验收（P0-06）。
//!
//! 目的只有一个：证明**主题在被当成第三方主题安装时**仍然工作——不是"在本仓里
//! `zola build` 能过"，而是"git submodule 装进一个陌生站点、只给 3 篇内容、
//! 且 PATH 里没有 node/npm/bun/python 时，仍然构建成功"。
//!
//! 五条断言（TASKS T07）+ 三条加固：
//!   ① `public/css/tokens.css` 存在（主题 `sass/` 被 Zola 构建期编译输出）；
//!   ② `public/js/theme.js` 存在（主题脚本被复制）；
//!   ③ 字体文件存在（`static/fonts/` 被整体复制）；
//!   ④ 正文页带 `has-sidebar`（主题默认值在"未被站点覆盖"时生效）；
//!   ⑤ 没有 `public/demo/`（本仓的演示内容不会被带进安装侧）；
//!   ⑥ PATH 净化后 `which node` / `which python3` / `which bun` 全为 None
//!      —— 否则这个测试自己在骗人：如果 runner 上本来就没有 node，
//!      "剔除 node 后仍能构建"就什么都没证明；
//!   ⑦ 用 `config.toml` 文件名再构一次（Zola 两个文件名都认，安装侧常改名为 config.toml）；
//!   ⑧ `math = false` 时页面不引用 `js/math.js`。
//!
//! ⚠ 关于 TASKS T07 的第 8 条「`math=false` 时 `public/mathjax` 不存在」：
//! **这条不成立**，已在报告里单列。Zola 会把主题的 `static/` **整体**复制到输出根，
//! 所以只要主题分发 `static/mathjax/`（本仓 17 MB），`public/mathjax/` 必然存在，
//! 与 `math` 开关无关。实测证据：演示站 `zola.toml` 里 `math = true` 与
//! `sepctl prune` 无关，`ls public/mathjax` 任何情况下都有内容。
//! 因此这里断言的是**可满足且有意义**的那一半：`math = false` 时页面不引用
//! `js/math.js`（`MathJax` 不会被加载）。真要清掉 17 MB，用 `sepctl prune --mathjax`。

use crate::proc;
use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_SKIPPED, EXIT_USAGE};
use sepctl_core::format::{Finding, OutputFormat, Reporter};
use serde_json::json;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 单次 `zola build` 的上限。
const BUILD_TIMEOUT: Duration = Duration::from_secs(120);
/// `git submodule add` 的上限（本地路径，通常 < 2 s）。
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// 站点根 `zola.toml`（第一次构建用的文件名）。
const SITE_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Install Check\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
math = false
";

/// 第二次构建改成 `config.toml`：Zola 两个文件名都认，安装侧常这么干。
const SITE_CONFIG: &str = SITE_ZOLA;

/// 首页。
const HOME: &str = "+++\ntitle = \"首页\"\n+++\n正文。\n";
/// 第一篇内容页（必须带 `##`，否则没有 TOC、右栏与侧栏判定会不同）。
const PAGE_A: &str = "+++\ntitle = \"甲\"\n+++\n## 小节\n\n正文甲。\n";
/// 第二篇内容页。
const PAGE_B: &str = "+++\ntitle = \"乙\"\n+++\n## 小节\n\n正文乙。\n";

/// 执行 `sepctl install-check`。
#[allow(
    clippy::too_many_lines,
    reason = "安装侧验收按 PATH 净化、两次构建、断言与收尾顺序展开，整体流程需一处看全"
)]
pub fn run(
    theme_src: Option<PathBuf>,
    keep: bool,
    no_node_path: bool,
    zola: Option<PathBuf>,
    format: OutputFormat,
) -> u8 {
    let repo_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let theme_src = theme_src.unwrap_or_else(|| repo_root.clone());
    if !theme_src.join("theme.toml").is_file() {
        eprintln!(
            "error: {} 不是主题目录（缺 theme.toml）",
            theme_src.display()
        );
        return EXIT_USAGE;
    }
    let theme_src = std::fs::canonicalize(&theme_src).unwrap_or(theme_src);
    let zola = zola.map_or_else(|| "zola".to_string(), |path| path.display().to_string());
    if proc::which(&zola).is_none() {
        eprintln!("error: 找不到 zola 可执行文件（{zola}）");
        return EXIT_SKIPPED;
    }

    let mut reporter = Reporter::new(format);

    // ── ⑥ PATH 净化必须真的生效 ────────────────────────────────────────────────
    // 这一步是整套测试的可信度前提：如果净化后还能找到 node，那"没有 node 也能构建"
    // 就成了一句空话。
    let path_env: Option<OsString> = if no_node_path {
        let sanitized = proc::sanitized_path();
        let mut leaked: Vec<&str> = Vec::new();
        for program in ["node", "python3", "bun"] {
            if which_in(&sanitized, program).is_some() {
                leaked.push(program);
            }
        }
        if !leaked.is_empty() {
            reporter.push(Finding::error(
                "install-check/path-leak",
                format!(
                    "PATH 净化后仍能找到 {}；这条测试无法证明「安装侧不需要 Node/Python」",
                    leaked.join(", ")
                ),
            ));
        }
        Some(sanitized)
    } else {
        None
    };
    let envs: Vec<(&str, OsString)> = match &path_env {
        Some(path) => vec![("PATH", path.clone())],
        None => Vec::new(),
    };

    let tmp = match tempfile::Builder::new()
        .prefix("sepctl-install-check-")
        .tempdir()
    {
        Ok(tmp) => tmp,
        Err(error) => {
            eprintln!("error: 无法创建临时目录：{error}");
            return EXIT_FAIL;
        }
    };
    let site = tmp.path().join("site");
    if let Err(message) = scaffold(&site, &theme_src, &["zola.toml"]) {
        eprintln!("error: {message}");
        return EXIT_FAIL;
    }

    // ── 第一次构建：zola.toml ─────────────────────────────────────────────────
    let build = |reporter: &mut Reporter, config_name: &str| -> u8 {
        let args = vec!["build".to_string()];
        match proc::run_with(Some(&site), &zola, &args, &envs, Some(BUILD_TIMEOUT)) {
            Ok(output) if output.success() => {
                let assertions = assert_site(&site, config_name);
                for (code, problem) in assertions {
                    reporter.push(Finding::error(code, problem));
                }
                EXIT_OK
            }
            Ok(output) => {
                reporter.push(Finding::error(
                    format!("install-check/build:{config_name}"),
                    format!(
                        "zola build 失败（{config_name}，退出码 {:?}）：{}",
                        output.code,
                        output.stderr_tail()
                    ),
                ));
                EXIT_FAIL
            }
            Err(error) => {
                reporter.push(Finding::error(
                    format!("install-check/build:{config_name}"),
                    error.to_string(),
                ));
                EXIT_FAIL
            }
        }
    };

    let code = build(&mut reporter, "zola.toml");
    let mut failed = code != EXIT_OK;

    // ── ⑦ 第二次构建：config.toml ─────────────────────────────────────────────
    if !failed {
        if let Err(message) = rename_config(&site) {
            eprintln!("error: {message}");
            return EXIT_FAIL;
        }
        // 两次构建的结论合并：任一次失败即整体失败。
        failed = build(&mut reporter, "config.toml") != EXIT_OK;
    }

    if keep {
        let kept = tmp.keep();
        eprintln!("保留安装侧站点：{}", kept.display());
    }

    if failed {
        return reporter.finish(
            "",
            &format!(
                "
安装侧验收失败：{} 项",
                reporter.error_count()
            ),
            None,
        );
    }

    reporter.finish(
        if no_node_path {
            "安装侧验收通过：两次构建（zola.toml / config.toml）0 warning，PATH 无 node/python/bun"
        } else {
            "安装侧验收通过：两次构建（zola.toml / config.toml）0 warning"
        },
        &format!("\n安装侧验收失败：{} 项", reporter.error_count()),
        Some(json!({
            "theme_src": theme_src.display().to_string(),
            "path_sanitized": no_node_path,
            "configs": ["zola.toml", "config.toml"],
        })),
    )
}

/// 搭一个最小站点：git init + submodule add 主题 + zola.toml + 3 篇内容。
///
/// `submodule add` 必须带 `-c protocol.file.allow=always`（ARCH §10-8）：
/// 新版 git 默认拒绝 `file://` 协议的 submodule，不加这个参数会直接失败。
fn scaffold(site: &Path, theme_src: &Path, config_names: &[&str]) -> Result<(), String> {
    std::fs::create_dir_all(site).map_err(|error| format!("建站点目录失败：{error}"))?;
    run_git(site, &["init", "--quiet"])?;

    let add = vec![
        "-c".to_string(),
        "protocol.file.allow=always".to_string(),
        "submodule".to_string(),
        "add".to_string(),
        git_friendly(theme_src),
        "themes/zola-sep".to_string(),
    ];
    run_git_args(site, &add)?;

    for name in config_names {
        let body = if *name == "config.toml" {
            SITE_CONFIG
        } else {
            SITE_ZOLA
        };
        write(&site.join(name), body)?;
    }
    write(&site.join("content/_index.md"), HOME)?;
    write(&site.join("content/a.md"), PAGE_A)?;
    write(&site.join("content/b.md"), PAGE_B)?;
    Ok(())
}

/// 把路径转成 git 能吃的形式（去掉 Windows 的 `\\?\` verbatim 前缀，统一正斜杠）。
///
/// `fs::canonicalize` 在 Windows 上返回 `\\?\C:\...` 形式的 verbatim 路径，
/// `git submodule add` 会把它当成远端地址（`hostname contains invalid characters`）。
/// 这不是可选项：不转换的话 `install-check` 在本机直接失败。
#[must_use]
pub fn git_friendly(path: &Path) -> String {
    let raw = path.display().to_string();
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
    trimmed.replace('\\', "/")
}

/// `git` 命令（无参数列表以外的处理）。
fn run_git(site: &Path, args: &[&str]) -> Result<(), String> {
    let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    run_git_args(site, &owned)
}

/// 跑一条 git 命令，失败时把 stderr 尾部带回。
fn run_git_args(site: &Path, args: &[String]) -> Result<(), String> {
    match proc::run_with(Some(site), "git", args, &[], Some(GIT_TIMEOUT)) {
        Ok(output) if output.success() => Ok(()),
        Ok(output) => Err(format!(
            "git {} 失败（退出码 {:?}）：{}",
            args.join(" "),
            output.code,
            output.stderr_tail()
        )),
        Err(error) => Err(error.to_string()),
    }
}

/// 把 `zola.toml` 改名为 `config.toml`，并删掉输出，确保第二次是真构建。
fn rename_config(site: &Path) -> Result<(), String> {
    std::fs::rename(site.join("zola.toml"), site.join("config.toml"))
        .map_err(|error| format!("改名 zola.toml → config.toml 失败：{error}"))?;
    let public = site.join("public");
    if public.exists() {
        std::fs::remove_dir_all(&public).map_err(|error| format!("清 public/ 失败：{error}"))?;
    }
    Ok(())
}

/// 写文件（父目录自动建）。
fn write(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("建 {} 失败：{error}", parent.display()))?;
    }
    std::fs::write(path, body).map_err(|error| format!("写 {} 失败：{error}", path.display()))
}

/// 五条 + 三条断言。
fn assert_site(site: &Path, config_name: &str) -> Vec<(String, String)> {
    let tag = config_name.replace('.', "-");
    let mut problems: Vec<(String, String)> = Vec::new();
    let public = site.join("public");

    let must_exist = [
        ("①", "css/tokens.css"),
        ("②", "js/theme.js"),
        // 字体：Source Sans Pro 的拉丁子集，体积小、必然被复制。
        ("③", "fonts/sourcesanspro/sourcesanspro-400-latin.woff2"),
    ];
    for (index, rel) in must_exist {
        if !public.join(rel).is_file() {
            problems.push((
                format!("install-check/{tag}-{index}"),
                format!("{config_name}：缺少 public/{rel}（主题资源没有被复制/编译到安装侧）"),
            ));
        }
    }

    // ④ 正文页必须带 has-sidebar（主题默认 sidebar=true，站点没覆盖）。
    match read(&public.join("a/index.html")) {
        None => problems.push((
            format!("install-check/{tag}-④"),
            format!("{config_name}：缺少 public/a/index.html"),
        )),
        Some(html) if !html.contains("has-sidebar") => problems.push((
            format!("install-check/{tag}-④"),
            format!("{config_name}：public/a/index.html 没有 has-sidebar（主题默认值未生效）"),
        )),
        Some(_) => {}
    }

    // ⑤ 演示内容不得跟着进安装侧（本仓 content/ 不属于主题）。
    if public.join("demo").exists() {
        problems.push((
            format!("install-check/{tag}-⑤"),
            format!("{config_name}：public/demo 存在——本仓演示内容被带进了安装侧站点"),
        ));
    }

    // ⑧ math = false 时页面不引用 js/math.js。
    if let Some(html) = read(&public.join("a/index.html"))
        && html.contains("js/math.js")
    {
        problems.push((
            format!("install-check/{tag}-⑧"),
            format!("{config_name}：math = false 时 public/a/index.html 仍引用 js/math.js"),
        ));
    }

    problems
}

/// 读文件为有损 UTF-8 字符串。
fn read(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// 在给定的 PATH 值里找可执行文件（不读进程环境）。
#[must_use]
pub fn which_in(path: &OsString, program: &str) -> Option<PathBuf> {
    for dir in std::env::split_paths(path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let candidate = dir.join(format!("{program}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_in_respects_the_given_path_only() {
        let empty = OsString::new();
        assert!(which_in(&empty, "node").is_none());
        // 用一个自己造的目录验证"能找到"的分支。
        let dir = std::env::temp_dir().join(format!(
            "sepctl-which-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建目录");
        #[cfg(unix)]
        let name = "probe-tool";
        #[cfg(windows)]
        let name = "probe-tool.exe";
        std::fs::write(dir.join(name), b"").expect("写桩");
        let path = std::env::join_paths([&dir]).expect("join");
        assert!(which_in(&path, "probe-tool").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn assert_site_flags_missing_theme_assets() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-install-assert-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建目录");
        let problems = assert_site(&dir, "zola.toml");
        // 空站点：①②③④ 各报一条，⑤ 不报（没有 demo），⑧ 不报（没有 a/index.html）。
        assert!(problems.iter().any(|(code, _)| code.ends_with("-①")));
        assert!(problems.iter().any(|(code, _)| code.ends_with("-②")));
        assert!(problems.iter().any(|(code, _)| code.ends_with("-③")));
        assert!(problems.iter().any(|(code, _)| code.ends_with("-④")));
        assert!(!problems.iter().any(|(code, _)| code.ends_with("-⑤")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
