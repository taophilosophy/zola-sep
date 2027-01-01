//! `eager-first-image` / `smoke` / `linkcheck`：主题提供的站点产物检查。

use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
use sepctl_core::sitecheck;
use std::path::Path;

/// 执行 `sepctl eager-first-image [DIR]`。
pub fn run_eager(dir: &Path, _format: OutputFormat) -> u8 {
    match sitecheck::eager_first_image(dir) {
        Ok((pages, changed)) => {
            println!("eager-first-image: {changed} 个页面已更新（共 {pages} 页）");
            EXIT_OK
        }
        Err(error) => {
            eprintln!("{error}");
            EXIT_USAGE
        }
    }
}

/// 执行 `sepctl smoke [DIR] [--cases FILE]`。
pub fn run_smoke(dir: &Path, cases: &Path, _format: OutputFormat) -> u8 {
    if !dir.is_dir() {
        eprintln!("error: 找不到产物目录 {}", dir.display());
        return EXIT_USAGE;
    }
    match sitecheck::check_smoke(dir, cases) {
        Ok((count, errors)) => {
            for error in &errors {
                eprintln!("smoke: {error}");
            }
            if errors.is_empty() {
                println!("smoke 通过：{count} 条用例");
                EXIT_OK
            } else {
                eprintln!("smoke 失败：{} 条", errors.len());
                EXIT_FAIL
            }
        }
        Err(error) => {
            eprintln!("error: {error}");
            EXIT_FAIL
        }
    }
}

/// 执行 `sepctl linkcheck [DIR] [--ignore FILE]`。
pub fn run_linkcheck(dir: &Path, ignore: &Path, _format: OutputFormat) -> u8 {
    if !dir.is_dir() {
        eprintln!("找不到目录: {}", dir.display());
        return EXIT_USAGE;
    }
    let root = match std::fs::canonicalize(dir) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("无法解析目录 {}: {error}", dir.display());
            return EXIT_USAGE;
        }
    };
    match sitecheck::linkcheck(&root, ignore) {
        Ok(report) => {
            println!(
                "pages={} links={} broken={} ignored={}",
                report.pages,
                report.links,
                report.broken.len(),
                report.ignored
            );
            if report.broken.is_empty() {
                return EXIT_OK;
            }
            let mut reasons: Vec<(&str, usize)> = Vec::new();
            for (_, _, reason) in &report.broken {
                match reasons.iter_mut().find(|(r, _)| r == reason) {
                    Some((_, n)) => *n = n.saturating_add(1),
                    None => reasons.push((reason, 1)),
                }
            }
            println!(
                "按原因: {{{}}}",
                reasons
                    .iter()
                    .map(|(r, n)| format!("'{r}': {n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for (page, raw, reason) in report.broken.iter().take(40) {
                println!("  [{reason}] {page} -> {raw}");
            }
            if report.broken.len() > 40 {
                println!("  … 其余 {} 条", report.broken.len().saturating_sub(40));
            }
            EXIT_FAIL
        }
        Err(error) => {
            eprintln!("{error}");
            EXIT_FAIL
        }
    }
}
