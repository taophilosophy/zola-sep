//! `links`：外链检查（P1-10 挂点）。
//!
//! 本轮只交付三样东西（T20）：
//!   1. 参数与退出码定死（避免下游先写 CI 再改 CLI）；
//!   2. allowlist 的解析与到期校验**真的可用**（`AllowlistKind::Links`）；
//!   3. 真正的抓取留空返回 `4`，并在 stderr 写明后续任务。
//!
//! feature 门：默认构建里 `links` 必须打 feature 提示并以 `2` 退出（ARCH §2.3），
//! 因为"没编进来"是配置错误，不能用 `3` 伪装成"环境缺失跳过"。

use sepctl_core::allowlist::{self, AllowlistKind};
use sepctl_core::format::{OutputFormat, Reporter};
use serde_json::json;
use std::path::{Path, PathBuf};

/// 默认 allowlist 路径（与 ARCH §6.5 一致）。
pub const DEFAULT_ALLOWLIST: &str = "tests/links/allowlist.toml";

/// 执行 `sepctl links`。
pub fn run(
    allowlist_path: Option<PathBuf>,
    concurrency: u8,
    timeout: u8,
    format: OutputFormat,
) -> u8 {
    if !cfg!(feature = "net") {
        return super::feature_missing("net", "links");
    }

    let path = allowlist_path.unwrap_or_else(|| PathBuf::from(DEFAULT_ALLOWLIST));
    let mut reporter = Reporter::new(format);
    let mut entries = 0usize;
    if path.is_file() {
        match allowlist::load(Path::new(&path), AllowlistKind::Links) {
            Ok(list) => {
                entries = list.entries.len();
                reporter.extend(list.findings);
            }
            Err(error) => {
                // 解析失败按 ARCH §6.5 一律 `4`（"不允许匿名豁免"）。
                eprintln!("error: {error}");
                return error.exit_code();
            }
        }
    }

    // 有 schema 违规（缺 reason / 过期 / 日期非法）也按 `4` 退出：
    // 这是"工具无法信任自己的输入"，与门禁结论（`1`）不是一回事。
    if reporter.has_errors() {
        reporter.emit();
        eprintln!("\nallowlist 不可用：{} 项", reporter.error_count());
        return sepctl_core::exit::EXIT_INTERNAL;
    }

    eprintln!(
        "未实现：links 的抓取逻辑（T12/T16 填）；已解析 allowlist {entries} 条，并发 {concurrency}，超时 {timeout}s"
    );
    if format == OutputFormat::Json {
        println!(
            "{}",
            json!({
                "status": "unimplemented",
                "allowlist_entries": entries,
                "concurrency": concurrency,
                "timeout_sec": timeout,
            })
        );
    }
    sepctl_core::exit::EXIT_INTERNAL
}
