//! `theme-contract`：`theme.toml` ⇄ `templates/` ⇄ `README.md` 一致性（P0-05），
//! guest 扩展契约段（block／component 清单，E16）也在这里生成／校验。
//!
//! 判定全在 `sepctl_core::theme_contract`；这里只打 E01–E16 的首跑结果与末行。

use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::theme_contract::{self, Paths};
use serde_json::json;
use std::path::Path;
use std::path::PathBuf;

/// 显式路径覆盖。`None` 表示按仓库根推导。
#[derive(Debug, Default)]
pub struct Overrides {
    /// `--theme`
    pub theme: Option<PathBuf>,
    /// `--templates`
    pub templates: Option<PathBuf>,
    /// `--readme`
    pub readme: Option<PathBuf>,
    /// `--update-extension-contract`
    pub update_extension_contract: bool,
}

impl Overrides {
    fn resolve(&self) -> Paths {
        let mut paths = Paths::under(Path::new("."));
        if let Some(theme) = &self.theme {
            paths.theme.clone_from(theme);
        }
        if let Some(templates) = &self.templates {
            paths.templates.clone_from(templates);
        }
        if let Some(readme) = &self.readme {
            paths.readme.clone_from(readme);
        }
        paths
    }
}

/// 执行 `sepctl theme-contract`。
///
/// 三个路径旗标是**真生效**的：QA 抓到过它们被解构成 `_` 丢弃，于是传一个
/// 不存在的路径也能 exit 0——校验的是默认文件，绿的是"你没指定"。
pub fn run(overrides: &Overrides, format: OutputFormat) -> u8 {
    let paths = overrides.resolve();
    // 生成模式：只重写文档里的扩展契约段，随后照常跑一遍校验（生成后应当全绿）。
    if overrides.update_extension_contract {
        let root = paths.theme.parent().unwrap_or_else(|| Path::new("."));
        match theme_contract::update_extension_contract(root, &paths.templates) {
            Ok(message) => println!("{message}"),
            Err(error) => {
                eprintln!("error: {error}");
                return error.exit_code();
            }
        }
    }
    let report = match theme_contract::check_paths(&paths) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut reporter = Reporter::new(format);
    reporter.extend(report.findings.clone());
    let counts = report.counts();
    let ok_line = format!(
        "主题契约通过：{} 个模板，{} 个键，{} 个默认值，README {} 个键",
        report.stats.templates,
        report.stats.theme_keys,
        report.stats.defaults,
        report.stats.readme_keys
    );
    let fail_line = format!(
        "\n主题契约失败：{} 项（{}）",
        reporter.error_count(),
        counts
            .iter()
            .map(|(code, count)| format!("{code}={count}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    reporter.finish(
        &ok_line,
        &fail_line,
        Some(json!({
            "templates": report.stats.templates,
            "theme_keys": report.stats.theme_keys,
            "read_keys": report.stats.read_keys,
            "defaults": report.stats.defaults,
            "readme_keys": report.stats.readme_keys,
            "rule_counts": counts,
        })),
    )
}
