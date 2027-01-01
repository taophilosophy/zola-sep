//! `root_dir`：仓库根目录白名单（specs/086 复核追加的治理检查）。
//!
//! 为什么需要它：根目录是"默认倾倒场"——审计报告、调试日志、一次性脚本都会先落在
//! 这里，因为它们"暂时"还没想好放哪。实际后果是仓库首屏从"项目是什么"退化成
//! 18 个 `SECURITY-AUDIT-*.md` 与一个 `debug.log`：读者找不到入口，`ls` 也看不出
//! 哪些文件是发布面必需的。
//!
//! 规则写在 `CONTRIBUTING.md` 的「根目录纪律」一节（人读），本模块是它的机器镜像
//! （CI 读）。两处必须一起改——这就是 [`WHITELIST_FILES`]／[`WHITELIST_DIRS`] 与文档重复的唯一理由：机器不能
//! 解析自然语言，但**白名单必须显式**，否则"禁止散件"会退化成"看起来像散件才禁"。
//!
//! 判定只做两件事：
//!   1. 根目录的**文件**必须逐字命中白名单；
//!   2. 根目录的**目录**必须在允许集内（目录名同样是约定，不能随意新增）。
//!
//! 不判定更深的层级：`docs/` 下面怎么分类是内容组织问题，不是"根目录是否整洁"。

use crate::Error;
use crate::format::Finding;
use std::path::Path;

/// 允许出现在仓库根目录的**文件**（逐字，含点文件）。
///
/// 分类顺序与 `CONTRIBUTING.md`「根目录纪律」一致；改这里必须同步改文档。
pub const WHITELIST_FILES: &[&str] = &[
    // 开源与治理固定件
    "README.md",
    "LICENSE",
    "NOTICE",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "GOVERNANCE.md",
    "CODE_OF_CONDUCT.md",
    "CITATION.cff",
    "COMPATIBILITY.md",
    // Zola 与主题运行必需
    "theme.toml",
    "zola.toml",
    // 工具与合规数据
    "REUSE.toml",
    "THIRD-PARTY.lock",
    "budgets.toml",
    // Rust 工具链（Rust stable 滚动 + components/targets；仓库根才能被 cwd 向上发现）
    "rust-toolchain.toml",
    // 画廊要求（官方 generate_docs.py 断言 2000×1000）
    "screenshot.png",
    // 点文件
    ".gitattributes",
    ".gitignore",
    ".sonarcloud.properties",
    ".editorconfig",
];

/// `MIGRATION-<版本>.md` 前缀（每个破坏性版本一份，只追加，所以不能逐字列）。
pub const MIGRATION_PREFIX: &str = "MIGRATION-";

/// 允许出现在仓库根目录的**目录**。
pub const WHITELIST_DIRS: &[&str] = &[
    ".github",
    "content",
    "contracts",
    "docs",
    "sass",
    "static",
    "templates",
    "tests",
    "tools",
];

/// 根目录里允许存在但**不入库**的目录（`.gitignore` 已忽略；本地工作区可出现）。
pub const IGNORED_DIRS: &[&str] = &["public", "reports", "themes", "script"];

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 根目录扫到的文件数（不含目录）。
    pub files: usize,
    /// 根目录扫到的目录数。
    pub dirs: usize,
    /// 诊断。
    pub findings: Vec<Finding>,
}

impl Report {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == crate::format::Level::Error)
    }
}

/// 判断一个根目录文件名是否在白名单内。
#[must_use]
pub fn file_allowed(name: &str) -> bool {
    if WHITELIST_FILES.contains(&name) {
        return true;
    }
    // MIGRATION-x.y.md：前缀 + 非空版本号 + .md，防止 `MIGRATION-notes.txt` 混进来。
    let Some(rest) = name.strip_prefix(MIGRATION_PREFIX) else {
        return false;
    };
    let Some(version) = rest.strip_suffix(".md") else {
        return false;
    };
    !version.is_empty()
        && version
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '_' || c == '-')
}

/// 判断一个根目录目录名是否在所有允许集内。
#[must_use]
pub fn dir_allowed(name: &str) -> bool {
    WHITELIST_DIRS.contains(&name) || IGNORED_DIRS.contains(&name) || name.starts_with('.')
}

/// 检查仓库根目录。
///
/// 返回 `Report`；IO 失败走 `Error`（目录读不到是环境问题，不是"根目录脏"）。
///
/// # Errors
///
/// 目录不可读或遍历条目失败时返回 IO 错误。
pub fn check(root: &Path) -> Result<Report, Error> {
    let mut report = Report::default();
    let entries = std::fs::read_dir(root).map_err(|error| Error::io(root, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Error::io(root, error))?;
        let name = entry.file_name().to_string_lossy().to_string();
        // 跳过 .git：它不是仓库内容，且在部分配置下是文件（worktree）。
        if name == ".git" {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| Error::io(entry.path(), error))?;
        if file_type.is_dir() {
            report.dirs = report.dirs.saturating_add(1);
            if !dir_allowed(&name) {
                report.findings.push(
                    Finding::error(
                        format!("root-dir/unknown-dir:{name}"),
                        format!(
                            "根目录新增了目录 `{name}/`：目录名是约定的一部分，先看 CONTRIBUTING.md 的「根目录纪律」。\
                             内容类放 docs/、工具类放 tools/、站点数据放 content/ 或 static/"
                        ),
                    )
                    .at_path(&name),
                );
            }
        } else {
            report.files = report.files.saturating_add(1);
            if !file_allowed(&name) {
                report.findings.push(
                    Finding::error(
                        format!("root-dir/unlisted-file:{name}"),
                        format!(
                            "根目录出现未列入白名单的文件 `{name}`：按日期产生的审计／日志放 docs/ 的分类子目录，\
                             临时产物放 reports/（已忽略）。确属发布面必需件时，先改 CONTRIBUTING.md 的\
                             「根目录纪律」与 root_dir::WHITELIST_FILES，再提交"
                        ),
                    )
                    .at_path(&name),
                );
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelisted_files_pass() {
        for name in WHITELIST_FILES {
            assert!(file_allowed(name), "{name} 应在白名单内");
        }
    }

    #[test]
    fn migration_files_pass_by_prefix() {
        assert!(file_allowed("MIGRATION-3.0.md"));
        assert!(file_allowed("MIGRATION-3.2.md"));
        assert!(!file_allowed("MIGRATION-.md"), "空版本号不该通过");
        assert!(!file_allowed("MIGRATION-notes.md"), "非版本号不该通过");
        assert!(!file_allowed("MIGRATION-3.0.txt"), "只认 .md");
    }

    #[test]
    fn dated_records_are_rejected() {
        // 这正是本轮要清掉的那类：按日期产生的审计记录。
        assert!(!file_allowed("SECURITY-AUDIT-2026-12-08.md"));
        assert!(!file_allowed("debug.log"));
        assert!(!file_allowed("notes.md"));
        assert!(!file_allowed("tmp.sh"));
    }

    #[test]
    fn ignored_and_dot_dirs_pass() {
        for name in WHITELIST_DIRS {
            assert!(dir_allowed(name));
        }
        for name in IGNORED_DIRS {
            assert!(dir_allowed(name));
        }
        assert!(dir_allowed(".mimosa"), "点目录不该报");
        assert!(!dir_allowed("assets"), "随意新增目录该报");
        assert!(!dir_allowed("security"), "分类子目录应放 docs/ 下，不在根");
    }

    #[test]
    fn check_reports_unlisted_file() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-rootdir-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(dir.join("README.md"), "ok").expect("写白名单文件");
        std::fs::write(dir.join("SECURITY-AUDIT-2026-12-08.md"), "x").expect("写散件");
        let report = check(&dir).expect("检查");
        assert_eq!(report.files, 2);
        assert!(report.has_errors(), "散件必须报红");
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "root-dir/unlisted-file:SECURITY-AUDIT-2026-12-08.md"),
            "错误码要点名具体文件"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
