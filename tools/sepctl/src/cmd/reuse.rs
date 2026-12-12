//! `reuse`：REUSE 许可覆盖检查（P1-04 挂点）。
//!
//! 本轮只定死参数与退出码。真正的检查（`REUSE.toml` 的 annotation 覆盖、
//! SPDX 标识是否在允许清单内、`NOTICE` 行数与依赖清单一致）留到 T12/T19：
//! axe-core 的 MPL-2.0 标注与 `NOTICE` 追加是 T12 的一部分，那时才有完整输入。

use sepctl_core::exit::{EXIT_INTERNAL, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
use serde_json::json;
use std::path::{Path, PathBuf};

/// 默认 `REUSE.toml` 路径。
pub const DEFAULT_REUSE: &str = "REUSE.toml";

/// 执行 `sepctl reuse`。
pub fn run(reuse: Option<PathBuf>, spdx_allow: Option<PathBuf>, format: OutputFormat) -> u8 {
    let reuse_path = reuse.unwrap_or_else(|| PathBuf::from(DEFAULT_REUSE));
    // 参数合法性先定死：文件必须存在，否则是用法错误（`2`）而不是内部错误。
    if !Path::new(&reuse_path).is_file() {
        eprintln!("error: 找不到 {}", reuse_path.display());
        return EXIT_USAGE;
    }
    if let Some(allow) = &spdx_allow {
        if !allow.is_file() {
            eprintln!("error: 找不到 {}", allow.display());
            return EXIT_USAGE;
        }
    }

    eprintln!(
        "未实现：reuse 的覆盖检查（T12/T19 填）；已确认 {} 存在",
        reuse_path.display()
    );
    if format == OutputFormat::Json {
        println!(
            "{}",
            json!({
                "status": "unimplemented",
                "reuse": reuse_path.display().to_string(),
                "spdx_allow": spdx_allow.as_ref().map(|path| path.display().to_string()),
            })
        );
    }
    EXIT_INTERNAL
}
