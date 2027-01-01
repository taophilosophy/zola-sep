//! `docs`：文档与门禁清单的一致性检查。
//!
//! 本轮的范围（T02）：
//!   * `--check-commands` 只校验 `gates.toml` 的**内部一致性**（条数、超时、
//!     可执行文件白名单、id 唯一、腿非空）。README 的命令集比对留到 T17，
//!     因为 README 现在还全是 `python3 scripts/…` 写法，此刻打开只会一直红。
//!   * `--check-no-legacy` 实现但**默认不严格**：仓库里还有 `scripts/`（D1 规定
//!     本轮不删），只有显式 `--strict` 才要求 `git ls-files '*.py' '*.sh'` 为空。
//!     T19 把 gate 的命令加上 `--strict` 即可开闸，不需要改代码。
//!   * `--check-links` 本轮未实现（返回 4）。

use crate::proc;
use sepctl_core::exit::{EXIT_OK, EXIT_USAGE};
use sepctl_core::format::{OutputFormat, Reporter};
use sepctl_core::gates::Manifest;
use serde_json::json;
use std::path::Path;

/// 执行 `sepctl docs …`。
#[allow(
    clippy::fn_params_excessive_bools,
    reason = "四个互斥的检查开关直接对应 clap 参数，保持扁平签名便于对照 CLI"
)]
pub fn run(
    check_commands: bool,
    check_links: bool,
    check_no_legacy: bool,
    strict: bool,
    format: OutputFormat,
) -> u8 {
    if check_links {
        return super::not_implemented("docs --check-links");
    }
    if check_commands {
        return check_command_consistency(format);
    }
    if check_no_legacy {
        return check_legacy(strict, format);
    }
    eprintln!("error: 需要 --check-commands、--check-links 或 --check-no-legacy");
    EXIT_USAGE
}

/// `--check-commands`：只做 `gates.toml` 内部一致性。
fn check_command_consistency(format: OutputFormat) -> u8 {
    let manifest = match Manifest::load(Path::new(super::gates::MANIFEST)) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let mut reporter = Reporter::new(format);
    reporter.extend(manifest.verify());
    // README 的"开发"段必须与清单同构：命令前缀正确、没有回到旧脚本。
    // 这是 T17 之后打开的检查——文档里写着 python3 而 CI 早已不用它，
    // 比门禁本身失效更难被发现，因为每条命令单独看都是对的。
    match std::fs::read_to_string("README.md") {
        Ok(readme) => {
            for forbidden in [
                "python3 scripts/",
                "bash scripts/",
                "tools/audit/Cargo.toml",
            ] {
                if readme.contains(forbidden) {
                    reporter.push(sepctl_core::format::Finding::error(
                        format!("docs/legacy:{forbidden}"),
                        format!("README.md 仍引用已删除的 {forbidden}"),
                    ));
                }
            }
            if !readme.contains("tools/Cargo.toml") {
                reporter.push(sepctl_core::format::Finding::error(
                    "docs/sepctl-prefix",
                    "README.md 没有 sepctl 的完整 cargo 调用前缀",
                ));
            }
        }
        Err(error) => reporter.push(sepctl_core::format::Finding::error(
            "docs/readme-missing",
            format!("读不到 README.md：{error}"),
        )),
    }
    reporter.finish(
        &format!(
            "文档命令校验通过：{} 条门禁内部一致，README 无旧脚本引用",
            manifest.gate.len()
        ),
        &format!("\n文档命令校验失败：{} 项", reporter.error_count()),
        Some(json!({ "gate_total": manifest.gate.len(), "readme_checked": true })),
    )
}

/// `--check-no-legacy`：仓库里是否还有 Python/Bash 门禁。
fn check_legacy(strict: bool, format: OutputFormat) -> u8 {
    let args = vec![
        "ls-files".to_string(),
        "--".to_string(),
        "*.py".to_string(),
        "*.sh".to_string(),
    ];
    // 20 s 上限照 ARCH §2.2 的 `docs` 超时；大仓库里 `git ls-files` 也不该跑这么久。
    let output = match proc::run_with_timeout(
        Path::new("."),
        "git",
        &args,
        std::time::Duration::from_secs(20),
    ) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    if output.code != Some(0) {
        eprintln!(
            "error: git ls-files 失败（退出码 {:?}）：{}",
            output.code,
            output.stderr_tail()
        );
        return sepctl_core::exit::EXIT_INTERNAL;
    }
    let files: Vec<String> = output
        .stdout
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();

    let mut reporter = Reporter::new(format);
    if strict {
        for file in &files {
            reporter.error(
                "docs/legacy-script",
                format!("仓库里仍有 Python/Bash 门禁：{file}"),
            );
        }
        return reporter.finish(
            "零遗留脚本：git ls-files '*.py' '*.sh' 为空",
            &format!("\n零遗留脚本检查失败：{} 个文件", reporter.error_count()),
            Some(json!({ "legacy_files": files, "strict": true })),
        );
    }

    if format == OutputFormat::Human {
        println!(
            "非严格模式：仓库里仍有 {} 个 Python/Bash 文件（T19 删 scripts/ 后改用 --strict）",
            files.len()
        );
        for file in &files {
            println!("  {file}");
        }
    } else {
        println!(
            "{}",
            json!({ "status": "ok", "strict": false, "legacy_files": files })
        );
    }
    EXIT_OK
}
