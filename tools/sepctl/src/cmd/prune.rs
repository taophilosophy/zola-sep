//! `prune`：清理构建产物里用不到的大件（D4 / P1-07）。
//!
//! 现状：主题分发 `static/mathjax/`（17 MB）与两份 CJK 字体（各 ~2 MB）。不用数学、
//! 也不用霞鹜文楷的站点没必要把它们部署上去——但**默认不删**，因为删错了代价很高
//! （数学公式变空白、中文回退到系统字体）。
//!
//! 三条安全设计：
//!   1. 默认 `--dry-run`：只打印"将删除多少文件、多少字节"，一个都不动；
//!   2. `--yes` 才真删；
//!   3. **在仓库根执行一律拒绝**（退出 1）——那里的 `static/` 是主题源，
//!      删掉就是不可逆的素材损失，而用户的意图几乎必然是"清理某个站点的 public/"。

use sepctl_core::exit::EXIT_USAGE;
use sepctl_core::format::{OutputFormat, Reporter};
use serde_json::json;
use std::path::Path;
use walkdir::WalkDir;

/// 待清理的一个目标。
#[derive(Debug, Clone)]
struct Target {
    /// 相对 `--target` 的路径。
    rel: &'static str,
    /// 人读说明。
    label: &'static str,
}

/// `--mathjax` 删除的目录。
const MATHJAX: Target = Target {
    rel: "mathjax",
    label: "MathJax（17 MB；关掉数学的站点用不到）",
};

/// `--cjk-fonts` 删除的目录。
const CJK_FONTS: &[Target] = &[
    Target {
        rel: "fonts/lxgwwenkaigb",
        label: "霞鹜文楷 GB（正文 CJK 字体）",
    },
    Target {
        rel: "fonts/lxgwwenkaimonogb",
        label: "霞鹜文楷等宽 GB（代码中 CJK 字体）",
    },
];

/// 执行 `sepctl prune`。
#[allow(
    clippy::fn_params_excessive_bools,
    reason = "mathjax/cjk-fonts/dry-run/yes 四个开关直接对应 clap 参数与安全语义"
)]
pub fn run(
    target: &Path,
    mathjax: bool,
    cjk_fonts: bool,
    dry_run: bool,
    yes: bool,
    format: OutputFormat,
) -> u8 {
    if !mathjax && !cjk_fonts {
        eprintln!("error: 需要 --mathjax、--cjk-fonts 或两者都给");
        return EXIT_USAGE;
    }
    if !target.is_dir() {
        eprintln!("error: {} 不是目录", target.display());
        return EXIT_USAGE;
    }
    if looks_like_repo_root(target) {
        // 主题源的 static/ 是素材本身，不是产物；在这里删等于自毁。
        let mut reporter = Reporter::new(format);
        reporter.error(
            "prune/repo-root",
            format!(
                "拒绝在仓库根执行 prune（{} 下有 theme.toml 与 templates/）；请指向站点的 public/ 等构建产物目录",
                target.display()
            ),
        );
        return reporter.finish(
            "",
            &format!("\nprune 已拒绝：{} 项", reporter.error_count()),
            None,
        );
    }
    // `--dry-run` 与 `--yes` 同时出现时以 `--dry-run` 为准：宁可多问一次，不可误删。
    let actually_delete = yes && !dry_run;

    let mut targets: Vec<&Target> = Vec::new();
    if mathjax {
        targets.push(&MATHJAX);
    }
    if cjk_fonts {
        targets.extend(CJK_FONTS.iter());
    }

    let mut reporter = Reporter::new(format);
    let mut plan: Vec<serde_json::Value> = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut total_files: u64 = 0;

    for target_entry in targets {
        let path = target.join(target_entry.rel);
        let (files, bytes) = measure(&path);
        total_files = total_files.saturating_add(files);
        total_bytes = total_bytes.saturating_add(bytes);
        plan.push(json!({
            "path": target_entry.rel,
            "label": target_entry.label,
            "files": files,
            "bytes": bytes,
            "exists": path.exists(),
            "deleted": actually_delete && path.exists(),
        }));
        if format == OutputFormat::Human {
            println!(
                "{} {:<28} {} 个文件 / {}（{}）",
                if actually_delete {
                    "删除"
                } else {
                    "将删除"
                },
                target_entry.rel,
                files,
                human_bytes(bytes),
                target_entry.label
            );
        }
        if actually_delete
            && path.exists()
            && let Err(error) = std::fs::remove_dir_all(&path)
        {
            reporter.error(
                format!("prune/remove:{}", target_entry.rel),
                format!("删除 {} 失败：{error}", path.display()),
            );
        }
    }

    let summary = format!(
        "{}共 {} 个文件 / {}",
        if actually_delete { "" } else { "dry-run：" },
        total_files,
        human_bytes(total_bytes)
    );

    // 末行由 `finish` 统一打（human 打 stdout、json 进对象），这里不再重复打印。
    reporter.finish(
        &format!("prune 完成：{summary}"),
        &format!("\nprune 失败：{} 项", reporter.error_count()),
        Some(json!({
            "target": target.display().to_string(),
            "dry_run": !actually_delete,
            "total_files": total_files,
            "total_bytes": total_bytes,
            "plan": plan,
        })),
    )
}

/// 递归统计文件数与字节数；目录不存在时返回 `(0, 0)`。
fn measure(path: &Path) -> (u64, u64) {
    if !path.is_dir() {
        return (0, 0);
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    for entry in WalkDir::new(path) {
        let Ok(entry) = entry else {
            continue;
        };
        if entry.file_type().is_file() {
            files = files.saturating_add(1);
            if let Ok(meta) = entry.metadata() {
                bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    (files, bytes)
}

/// 是否看起来像主题/站点仓库根（`theme.toml` + `templates/` 同时存在）。
#[must_use]
pub fn looks_like_repo_root(path: &Path) -> bool {
    path.join("theme.toml").is_file() && path.join("templates").is_dir()
}

/// 人读字节数。
#[must_use]
pub fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = super::u64_to_f64(bytes);
    if value >= KB * KB * KB {
        format!("{:.1} GB", value / (KB * KB * KB))
    } else if value >= KB * KB {
        format!("{:.1} MB", value / (KB * KB))
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_bytes_is_readable() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
        assert_eq!(human_bytes(17 * 1024 * 1024), "17.0 MB");
    }

    #[test]
    fn repo_root_detection_needs_both_markers() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-prune-root-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("templates")).expect("建 templates");
        assert!(!looks_like_repo_root(&dir), "只有 templates/ 不算仓库根");
        std::fs::write(dir.join("theme.toml"), b"name = \"x\"\n").expect("写 theme.toml");
        assert!(looks_like_repo_root(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn measure_counts_files_and_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-prune-measure-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("sub")).expect("建目录");
        std::fs::write(dir.join("a.js"), b"12345").expect("写 a");
        std::fs::write(dir.join("sub/b.js"), b"123").expect("写 b");
        assert_eq!(measure(&dir), (2, 8));
        assert_eq!(measure(&dir.join("nope")), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
