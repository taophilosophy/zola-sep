//! `cache`：主题 Rust workspace（`tools/target`）的构建缓存预算检查与安全清理。
//!
//! 契约见 `tools/cache-budget.toml`：
//!   * `check` 读取预算表，超出总占用、单目录或 `release` 单产物上限即输出
//!     `cache/budget:*` 错误并以 1 退出（口径对齐 SEP-CN ADR-0111 Q7 C 从宽档：
//!     target ≤ 4 GiB、release 二进制 ≤ 10 MiB；debug 产物只受目录预算约束）；
//!   * `clean` 默认 dry-run，只有显式 `--apply` 才删除；默认 profile 只清
//!     `debug`、`llvm-cov-target`、`tmp`，`release` 仅在显式
//!     `--profile release|all` 时纳入；
//!   * 当前正在运行的 `sepctl` 可执行文件所在目录永不删除（Windows 上删除运行中
//!     的 exe 会失败，Unix 上会留下已删除但仍占空间的 inode）；该目录标记为
//!     protected 并跳过，其余目录照常清理。

use clap::{Subcommand, ValueEnum};
use sepctl_core::exit::EXIT_INTERNAL;
use sepctl_core::format::{OutputFormat, Reporter};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const BUDGET_REL: &str = "tools/cache-budget.toml";
const TARGET_REL: &str = "tools/target";

/// 清理范围。`default`：清开发与覆盖率缓存，不动 `release`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CacheProfile {
    /// `debug`、`llvm-cov-target` 与 `tmp`（默认；不含 `release`）
    Default,
    /// 只清 `debug`、`llvm-cov-target` 与 `tmp`
    Dev,
    /// 只清 `llvm-cov-target`
    Coverage,
    /// 只清 `release`（仅在明确需要重建发布产物时使用）
    Release,
    /// `debug`、`llvm-cov-target`、`release` 与 `tmp`
    All,
}

impl CacheProfile {
    /// 人读标签（稳定输出，不依赖 `Debug` 大小写）。
    fn label(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Dev => "dev",
            Self::Coverage => "coverage",
            Self::Release => "release",
            Self::All => "all",
        }
    }
}

/// `sepctl cache` 的子命令。
#[derive(Debug, Subcommand)]
pub enum CacheAction {
    /// 按 `tools/cache-budget.toml` 检查 `tools/target` 占用；超限退出 1
    Check {
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<PathBuf>,
        /// 预算文件；默认 `<root>/tools/cache-budget.toml`。
        #[arg(long)]
        budget: Option<PathBuf>,
    },
    /// 清理 `tools/target` 下的可再生产物（默认 dry-run，`--apply` 才删除）
    Clean {
        /// 清理范围；默认 default（dev 与覆盖率缓存，不含 release）。
        #[arg(long, value_enum, default_value_t = CacheProfile::Default)]
        profile: CacheProfile,
        /// 真正删除；缺省只打印将清理的目录与字节数。
        #[arg(long)]
        apply: bool,
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<PathBuf>,
    },
}

/// 预算表（单位 MiB）。
#[allow(
    clippy::struct_field_names,
    reason = "字段都带 _mb 单位后缀，与 cache-budget.toml 键名和展示口径一致"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Budget {
    total_mb: u64,
    dev_mb: u64,
    release_mb: u64,
    llvm_cov_mb: u64,
    max_binary_mb: u64,
}

/// 顶层目录占用。
#[derive(Debug, Clone, PartialEq, Eq)]
struct DirSize {
    name: String,
    bytes: u64,
    files: u64,
}

/// 一条超限项。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Violation {
    subject: String,
    measured_mb: u64,
    limit_mb: u64,
}

fn load_budget(path: &Path) -> Result<Budget, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("无法读取缓存预算文件 {}：{error}", path.display()))?;
    let parsed: toml::Value = toml::from_str(&text)
        .map_err(|error| format!("缓存预算 TOML 解析失败 {}：{error}", path.display()))?;
    let table = parsed
        .get("budget")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("{} 缺少 [budget] 表", path.display()))?;
    let read = |key: &str| -> Result<u64, String> {
        table
            .get(key)
            .and_then(toml::Value::as_integer)
            .and_then(|value| u64::try_from(value).ok())
            .ok_or_else(|| format!("{} 缺少非负整数键 budget.{key}", path.display()))
    };
    Ok(Budget {
        total_mb: read("total_mb")?,
        dev_mb: read("dev_mb")?,
        release_mb: read("release_mb")?,
        llvm_cov_mb: read("llvm_cov_mb")?,
        max_binary_mb: read("max_binary_mb")?,
    })
}

/// 递归统计目录占用（不跟随符号链接，避免把链接目标算进来或死循环）。
fn dir_size(path: &Path) -> Result<(u64, u64), String> {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir)
            .map_err(|error| format!("无法读取目录 {}：{error}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("遍历 {} 失败：{error}", dir.display()))?;
            let meta = fs::symlink_metadata(entry.path())
                .map_err(|error| format!("读取元数据失败 {}：{error}", entry.path().display()))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                bytes = bytes
                    .checked_add(meta.len())
                    .ok_or_else(|| format!("统计 {} 的字节数溢出", entry.path().display()))?;
                files = files
                    .checked_add(1)
                    .ok_or_else(|| format!("统计 {} 的文件数溢出", entry.path().display()))?;
            }
        }
    }
    Ok((bytes, files))
}

/// 顶层目录占用与超过阈值的大产物清单。
type ScanResult = (Vec<DirSize>, Vec<(String, u64)>);

/// 汇总 `tools/target` 顶层目录与 `release` 顶层的大产物文件。
///
/// 单产物上限只约束 `release` 顶层可执行产物（`sepctl.exe`/`sepctl`）：debug 的
/// `.exe`/`.pdb`、`release/build/` 的构建脚本输出与 `release/deps/` 的中间件按设计
/// 就可能很大，套用发布产物的 strip/lto 体积上限会让正常构建恒红；这些由目录预算
/// 约束。
fn scan_target(target: &Path) -> Result<ScanResult, String> {
    let mut dirs = Vec::new();
    let mut big_binaries = Vec::new();
    if !target.is_dir() {
        return Ok((dirs, big_binaries));
    }
    let entries = fs::read_dir(target)
        .map_err(|error| format!("无法读取目录 {}：{error}", target.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("遍历 {} 失败：{error}", target.display()))?;
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|error| format!("读取元数据失败 {}：{error}", entry.path().display()))?;
        if meta.is_dir() && !meta.file_type().is_symlink() {
            let (bytes, files) = dir_size(&entry.path())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "release" {
                collect_release_binaries(&entry.path(), &mut big_binaries)?;
            }
            dirs.push(DirSize { name, bytes, files });
        }
    }
    dirs.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(&b.name)));
    big_binaries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok((dirs, big_binaries))
}

/// 收集 `release` 顶层的可执行产物（不含 `build/`、`deps/` 与 `.pdb` 符号文件）。
fn collect_release_binaries(dir: &Path, out: &mut Vec<(String, u64)>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("无法读取目录 {}：{error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("遍历 {} 失败：{error}", dir.display()))?;
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|error| format!("读取元数据失败 {}：{error}", entry.path().display()))?;
        if !meta.is_file() {
            continue;
        }
        let is_binary = match entry.path().extension().and_then(|ext| ext.to_str()) {
            Some(ext) => ext.eq_ignore_ascii_case("exe"),
            None => true,
        };
        if is_binary {
            out.push((entry.path().to_string_lossy().into_owned(), meta.len()));
        }
    }
    Ok(())
}

/// 字节数是否严格超过 `limit_mb`（按精确字节比较，避免 MiB 向下取整漏报）。
fn exceeds(bytes: u64, limit_mb: u64) -> bool {
    bytes > limit_mb.saturating_mul(1024 * 1024)
}

/// 向上取整的 MiB（用于违规项展示，8 MiB + 1 B 显示为 9 MiB）。
fn mb_ceil(bytes: u64) -> u64 {
    bytes.div_ceil(1024 * 1024)
}

/// 按预算计算违规项。
fn evaluate(budget: &Budget, dirs: &[DirSize], big_binaries: &[(String, u64)]) -> Vec<Violation> {
    let mut violations = Vec::new();
    let total: u64 = dirs.iter().map(|dir| dir.bytes).sum();
    if exceeds(total, budget.total_mb) {
        violations.push(Violation {
            subject: "tools/target 总占用".to_string(),
            measured_mb: mb_ceil(total),
            limit_mb: budget.total_mb,
        });
    }
    for dir in dirs {
        let limit = match dir.name.as_str() {
            "debug" => Some(budget.dev_mb),
            "release" => Some(budget.release_mb),
            "llvm-cov-target" => Some(budget.llvm_cov_mb),
            _ => None,
        };
        if let Some(limit) = limit
            && exceeds(dir.bytes, limit)
        {
            violations.push(Violation {
                subject: format!("tools/target/{}", dir.name),
                measured_mb: mb_ceil(dir.bytes),
                limit_mb: limit,
            });
        }
    }
    for (path, bytes) in big_binaries {
        if exceeds(*bytes, budget.max_binary_mb) {
            violations.push(Violation {
                subject: path.clone(),
                measured_mb: mb_ceil(*bytes),
                limit_mb: budget.max_binary_mb,
            });
        }
    }
    violations
}

/// 解析 profile 对应的待清理目录名（相对 `tools/target` 的顶层名）。
fn profiles_for(profile: CacheProfile) -> Vec<&'static str> {
    match profile {
        CacheProfile::Default | CacheProfile::Dev => vec!["debug", "llvm-cov-target", "tmp"],
        CacheProfile::Coverage => vec!["llvm-cov-target"],
        CacheProfile::Release => vec!["release"],
        CacheProfile::All => vec!["debug", "llvm-cov-target", "release", "tmp"],
    }
}

/// 当前可执行文件是否位于待删除目录内。
fn current_exe_inside(dir: &Path, current_exe: &Path) -> bool {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let exe = current_exe
        .canonicalize()
        .unwrap_or_else(|_| current_exe.to_path_buf());
    exe.starts_with(&dir)
}

/// 执行 `sepctl cache <action>`。
pub fn run(action: CacheAction, format: OutputFormat) -> u8 {
    match action {
        CacheAction::Check { root, budget } => {
            let root = root.unwrap_or_else(|| PathBuf::from("."));
            let budget_path = budget.unwrap_or_else(|| root.join(BUDGET_REL));
            run_check(&root, &budget_path, format)
        }
        CacheAction::Clean {
            profile,
            apply,
            root,
        } => {
            let root = root.unwrap_or_else(|| PathBuf::from("."));
            run_clean(&root, profile, apply, format)
        }
    }
}

fn run_check(root: &Path, budget_path: &Path, format: OutputFormat) -> u8 {
    let budget = match load_budget(budget_path) {
        Ok(budget) => budget,
        Err(message) => {
            eprintln!("error: {message}");
            return EXIT_INTERNAL;
        }
    };
    let target = root.join(TARGET_REL);
    let (dirs, big) = match scan_target(&target) {
        Ok(scan) => scan,
        Err(message) => {
            eprintln!("error: {message}");
            return EXIT_INTERNAL;
        }
    };
    let total: u64 = dirs.iter().map(|dir| dir.bytes).sum();
    if format == OutputFormat::Human {
        println!(
            "cache budget ({}, total {:.1} MiB / limit {} MiB):",
            target.display(),
            super::u64_to_f64(total) / (1024.0 * 1024.0),
            budget.total_mb
        );
        for dir in &dirs {
            println!(
                "  {:<18} {:>8.1} MiB  {:>6} files",
                dir.name,
                super::u64_to_f64(dir.bytes) / (1024.0 * 1024.0),
                dir.files
            );
        }
    }
    let violations = evaluate(&budget, &dirs, &big);
    let mut reporter = Reporter::new(format);
    for violation in &violations {
        reporter.error(
            format!("cache/budget:{}", violation.subject),
            format!(
                "{}：{} MiB 超过上限 {} MiB",
                violation.subject, violation.measured_mb, violation.limit_mb
            ),
        );
    }
    let payload = Some(json!({
        "target": target.display().to_string(),
        "total_bytes": total,
        "budget_mb": budget.total_mb,
        "dirs": dirs.iter().map(|dir| json!({
            "name": dir.name,
            "bytes": dir.bytes,
            "files": dir.files,
        })).collect::<Vec<Value>>(),
        "violations": violations.iter().map(|violation| json!({
            "subject": violation.subject,
            "measured_mb": violation.measured_mb,
            "limit_mb": violation.limit_mb,
        })).collect::<Vec<Value>>(),
    }));
    reporter.finish(
        &format!(
            "缓存预算通过：total {:.1} MiB / limit {} MiB，{} 个顶层目录",
            super::u64_to_f64(total) / (1024.0 * 1024.0),
            budget.total_mb,
            dirs.len()
        ),
        &format!("\n缓存预算超限：{} 项", reporter.error_count()),
        payload,
    )
}

/// 待清理目录与受保护目录（包含当前运行中 `sepctl`，永不删除）。
struct CleanPlan {
    planned: Vec<(PathBuf, u64, u64)>,
    protected: Vec<PathBuf>,
}

fn plan_clean(
    target: &Path,
    profile: CacheProfile,
    exe: Option<&Path>,
) -> Result<CleanPlan, String> {
    let mut plan = CleanPlan {
        planned: Vec::new(),
        protected: Vec::new(),
    };
    for name in profiles_for(profile) {
        let dir = target.join(name);
        if !dir.is_dir() {
            continue;
        }
        if let Some(exe) = exe
            && current_exe_inside(&dir, exe)
        {
            plan.protected.push(dir);
            continue;
        }
        let (bytes, files) = dir_size(&dir)?;
        plan.planned.push((dir, bytes, files));
    }
    Ok(plan)
}

fn run_clean(root: &Path, profile: CacheProfile, apply: bool, format: OutputFormat) -> u8 {
    let exe = std::env::current_exe().ok();
    run_clean_with_exe(root, profile, apply, format, exe.as_deref())
}

fn run_clean_with_exe(
    root: &Path,
    profile: CacheProfile,
    apply: bool,
    format: OutputFormat,
    exe: Option<&Path>,
) -> u8 {
    let target = root.join(TARGET_REL);
    let plan = match plan_clean(&target, profile, exe) {
        Ok(plan) => plan,
        Err(message) => {
            eprintln!("error: {message}");
            return EXIT_INTERNAL;
        }
    };
    let mut reporter = Reporter::new(format);
    if plan.planned.is_empty() && plan.protected.is_empty() {
        return reporter.finish(
            &format!("没有可清理的缓存目录（profile={}）", profile.label()),
            "",
            Some(json!({
                "profile": profile.label(),
                "dry_run": !apply,
                "total_bytes": 0,
                "planned": [],
                "protected": [],
            })),
        );
    }
    let total: u64 = plan.planned.iter().map(|(_, bytes, _)| *bytes).sum();
    if format == OutputFormat::Human {
        for dir in &plan.protected {
            println!(
                "skip   {:<48}（包含当前运行中 sepctl，受保护）",
                dir.display()
            );
        }
        for (dir, bytes, files) in &plan.planned {
            println!(
                "{} {:<48} {:>8.1} MiB  {:>6} files",
                if apply { "remove" } else { "would remove" },
                dir.display(),
                super::u64_to_f64(*bytes) / (1024.0 * 1024.0),
                files
            );
        }
        println!(
            "total: {:.1} MiB（{}）",
            super::u64_to_f64(total) / (1024.0 * 1024.0),
            if apply {
                "已清理"
            } else {
                "dry-run，加 --apply 才删除"
            }
        );
    }
    if apply {
        for (dir, _, _) in &plan.planned {
            if let Err(error) = fs::remove_dir_all(dir) {
                reporter.error(
                    "cache/remove",
                    format!("删除缓存目录失败 {}：{error}", dir.display()),
                );
            }
        }
    }
    let skipped = if plan.protected.is_empty() {
        String::new()
    } else {
        format!(
            "；跳过 {} 个受保护目录（含当前运行中 sepctl）",
            plan.protected.len()
        )
    };
    reporter.finish(
        &format!(
            "cache clean 完成：profile={}，共 {:.1} MiB（{}）{}",
            profile.label(),
            super::u64_to_f64(total) / (1024.0 * 1024.0),
            if apply {
                "已删除"
            } else {
                "dry-run"
            },
            skipped
        ),
        &format!("\ncache clean 失败：{} 项", reporter.error_count()),
        Some(json!({
            "profile": profile.label(),
            "dry_run": !apply,
            "total_bytes": total,
            "planned": plan.planned.iter().map(|(dir, bytes, files)| json!({
                "path": dir.display().to_string(),
                "bytes": bytes,
                "files": files,
            })).collect::<Vec<Value>>(),
            "protected": plan.protected.iter().map(|dir| dir.display().to_string()).collect::<Vec<String>>(),
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> Budget {
        Budget {
            total_mb: 100,
            dev_mb: 60,
            release_mb: 50,
            llvm_cov_mb: 20,
            max_binary_mb: 8,
        }
    }

    fn dir(name: &str, mb: u64) -> DirSize {
        DirSize {
            name: name.to_string(),
            bytes: mb * 1024 * 1024,
            files: 1,
        }
    }

    #[test]
    fn budget_flags_total_per_profile_and_binary() {
        let dirs = vec![dir("debug", 70), dir("llvm-cov-target", 40)];
        let big = vec![("tools/target/release/sepctl".to_string(), 9 * 1024 * 1024)];
        let violations = evaluate(&budget(), &dirs, &big);
        let subjects: Vec<_> = violations.iter().map(|v| v.subject.as_str()).collect();
        assert!(subjects.iter().any(|s| s.contains("总占用")));
        assert!(subjects.iter().any(|s| s.ends_with("debug")));
        assert!(subjects.iter().any(|s| s.ends_with("llvm-cov-target")));
        assert!(subjects.iter().any(|s| s.ends_with("sepctl")));
    }

    #[test]
    fn budget_flags_bytes_over_limit_even_below_next_mib() {
        let dirs = vec![dir("debug", 10)];
        let big = vec![(
            "tools/target/release/sepctl".to_string(),
            8 * 1024 * 1024 + 1,
        )];
        let violations = evaluate(&budget(), &dirs, &big);
        assert!(violations.iter().any(|v| v.subject.ends_with("sepctl")));
    }

    #[test]
    fn budget_passes_under_limits() {
        let dirs = vec![dir("debug", 10), dir("release", 5)];
        assert_eq!(evaluate(&budget(), &dirs, &[]), Vec::<Violation>::new());
    }

    #[test]
    fn default_profile_excludes_release() {
        let default = profiles_for(CacheProfile::Default);
        assert!(default.contains(&"debug"));
        assert!(default.contains(&"llvm-cov-target"));
        assert!(!default.contains(&"release"));
        assert!(profiles_for(CacheProfile::All).contains(&"release"));
    }

    #[test]
    fn current_exe_protection_matches_inside_only() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("debug");
        fs::create_dir_all(&dir).expect("mkdir");
        let inside = dir.join("sepctl.exe");
        fs::write(&inside, b"x").expect("write");
        let outside = temp.path().join("release").join("sepctl.exe");
        fs::create_dir_all(outside.parent().expect("parent")).expect("mkdir");
        fs::write(&outside, b"x").expect("write");
        assert!(current_exe_inside(&dir, &inside));
        assert!(!current_exe_inside(&dir, &outside));
    }

    #[test]
    fn dir_size_counts_files_without_following_symlinks() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(temp.path().join("a/b")).expect("mkdir");
        fs::write(temp.path().join("a/b/f.bin"), vec![0u8; 1024]).expect("write");
        let (bytes, files) = dir_size(temp.path()).expect("size");
        assert_eq!(files, 1);
        assert!(bytes >= 1024);
    }

    #[test]
    fn scan_target_reports_dirs_and_large_binaries() {
        let temp = tempfile::tempdir().expect("tempdir");
        let target = temp.path();
        for name in ["debug", "release", "llvm-cov-target"] {
            fs::create_dir_all(target.join(name)).expect("mkdir");
        }
        fs::write(target.join("debug/small.o"), vec![0u8; 2048]).expect("write");
        // debug 的大产物（exe/pdb/构建脚本输出）不受 release 单文件上限约束。
        fs::write(
            target.join("debug/big_debug.exe"),
            vec![0u8; 9 * 1024 * 1024],
        )
        .expect("write");
        fs::write(target.join("release/big.exe"), vec![0u8; 9 * 1024 * 1024]).expect("write");
        fs::write(target.join("release/sepctl"), vec![0u8; 9 * 1024 * 1024]).expect("write");
        // 构建脚本输出与 deps 中间件不属于发布顶层产物。
        fs::create_dir_all(target.join("release/build/foo/out")).expect("mkdir");
        fs::write(
            target.join("release/build/foo/out/build-script.exe"),
            vec![0u8; 9 * 1024 * 1024],
        )
        .expect("write");
        fs::create_dir_all(target.join("release/deps")).expect("mkdir");
        fs::write(
            target.join("release/deps/sepctl-abc.exe"),
            vec![0u8; 9 * 1024 * 1024],
        )
        .expect("write");
        fs::write(target.join("llvm-cov-target/prof.raw"), b"x").expect("write");

        let (dirs, big) = scan_target(target).expect("scan");
        let names: Vec<&str> = dirs.iter().map(|d| d.name.as_str()).collect();
        assert!(names.contains(&"debug"));
        assert!(names.contains(&"release"));
        assert!(names.contains(&"llvm-cov-target"));
        assert!(big.iter().any(|(path, _)| path.ends_with("big.exe")));
        assert!(big.iter().any(|(path, _)| path.ends_with("sepctl")));
        assert!(
            !big.iter().any(|(path, _)| path.ends_with("big_debug.exe")),
            "debug 产物不应进入单文件上限检查"
        );
        assert!(
            !big.iter()
                .any(|(path, _)| path.ends_with("build-script.exe")),
            "release 构建脚本输出不应进入单文件上限检查"
        );
        assert!(
            !big.iter().any(|(path, _)| path.ends_with("sepctl-abc.exe")),
            "release/deps 中间件不应进入单文件上限检查"
        );
    }

    #[test]
    fn scan_target_of_missing_directory_is_empty() {
        let temp = tempfile::tempdir().expect("tempdir");
        let (dirs, big) = scan_target(&temp.path().join("nope")).expect("scan");
        assert!(dirs.is_empty() && big.is_empty());
    }

    #[test]
    fn load_budget_reports_missing_and_invalid_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        assert!(load_budget(&temp.path().join("missing.toml")).is_err());
        let invalid = temp.path().join("invalid.toml");
        fs::write(&invalid, "[budget]\ntotal_mb = 1\n").expect("write");
        assert!(load_budget(&invalid).is_err());
    }

    #[test]
    fn check_fails_over_budget_and_clean_is_dry_run_by_default() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        fs::create_dir_all(root.join("tools/target/debug")).expect("mkdir");
        fs::write(
            root.join("tools/cache-budget.toml"),
            "[budget]\ntotal_mb = 1\ndev_mb = 1\nrelease_mb = 1\nllvm_cov_mb = 1\nmax_binary_mb = 1\n",
        )
        .expect("budget");
        let blob = root.join("tools/target/debug/blob.bin");
        fs::write(&blob, vec![0u8; 2 * 1024 * 1024]).expect("blob");

        assert_eq!(
            run_check(
                root,
                &root.join("tools/cache-budget.toml"),
                OutputFormat::Json
            ),
            1
        );
        assert_eq!(
            run_clean(root, CacheProfile::Dev, false, OutputFormat::Json),
            0
        );
        assert!(blob.exists(), "dry-run 不应删除文件");
    }

    #[test]
    fn clean_apply_removes_dev_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        fs::create_dir_all(root.join("tools/target/debug")).expect("mkdir");
        let blob = root.join("tools/target/debug/blob.bin");
        fs::write(&blob, vec![0u8; 1024]).expect("blob");
        assert_eq!(
            run_clean(root, CacheProfile::Dev, true, OutputFormat::Json),
            0
        );
        assert!(!blob.exists());
        assert_eq!(
            run_clean(root, CacheProfile::Dev, true, OutputFormat::Json),
            0
        );
    }

    #[test]
    fn clean_default_keeps_release_but_allows_explicit_release() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        for name in ["debug", "release"] {
            fs::create_dir_all(root.join("tools/target").join(name)).expect("mkdir");
            fs::write(root.join("tools/target").join(name).join("x.bin"), b"x").expect("write");
        }
        assert_eq!(
            run_clean(root, CacheProfile::Default, true, OutputFormat::Json),
            0
        );
        assert!(root.join("tools/target/release/x.bin").exists());
        assert!(!root.join("tools/target/debug/x.bin").exists());
        assert_eq!(
            run_clean(root, CacheProfile::Release, true, OutputFormat::Json),
            0
        );
        assert!(!root.join("tools/target/release/x.bin").exists());
    }

    #[test]
    fn clean_skips_protected_dir_and_removes_the_rest() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        for name in ["debug", "llvm-cov-target"] {
            fs::create_dir_all(root.join("tools/target").join(name)).expect("mkdir");
            fs::write(root.join("tools/target").join(name).join("x.bin"), b"x").expect("write");
        }
        let fake_exe = root.join("tools/target/debug/sepctl.exe");
        fs::write(&fake_exe, b"x").expect("write");

        // dry-run 仍列出可清理项与受保护项，且不删除任何文件。
        assert_eq!(
            run_clean_with_exe(
                root,
                CacheProfile::Dev,
                false,
                OutputFormat::Json,
                Some(&fake_exe)
            ),
            0
        );
        assert!(root.join("tools/target/debug/x.bin").exists());
        assert!(root.join("tools/target/llvm-cov-target/x.bin").exists());

        // --apply 只删除非受保护目录，debug 保持完整。
        assert_eq!(
            run_clean_with_exe(
                root,
                CacheProfile::Dev,
                true,
                OutputFormat::Json,
                Some(&fake_exe)
            ),
            0
        );
        assert!(root.join("tools/target/debug/x.bin").exists());
        assert!(root.join("tools/target/debug/sepctl.exe").exists());
        assert!(!root.join("tools/target/llvm-cov-target").exists());
    }

    #[test]
    fn check_with_valid_budget_passes() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        fs::create_dir_all(root.join("tools/target/debug")).expect("mkdir");
        fs::write(root.join("tools/target/debug/small.bin"), vec![0u8; 1024]).expect("write");
        fs::write(
            root.join("tools/cache-budget.toml"),
            "[budget]\ntotal_mb = 100\ndev_mb = 100\nrelease_mb = 100\nllvm_cov_mb = 100\nmax_binary_mb = 100\n",
        )
        .expect("budget");
        assert_eq!(
            run_check(
                root,
                &root.join("tools/cache-budget.toml"),
                OutputFormat::Json
            ),
            0
        );
    }
}
