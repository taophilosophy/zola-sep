//! 子命令实现。
//!
//! 每个模块只做三件事：把 argparse/clap 的参数翻成 core 的入参、把 core 的
//! 诊断喂给 `format::Reporter`、把退出码返回去。**判定逻辑一律在 `sepctl-core` 里**，
//! 这样单测不需要起进程。

pub mod assets_sync;
pub mod audit;
pub mod browser;
pub mod cache;
pub mod docs;
pub mod fixtures;
pub mod gallery;
pub mod gates;
pub mod i18n;
pub mod install;
pub mod links;
pub mod lock;
pub mod merge;
pub mod metrics;
pub mod prune;
pub mod reuse;
pub mod root_dir;
pub mod site;
pub mod sitecheck;
pub mod sitecmd;
pub mod sitemetrics;
pub mod snapshot;
pub mod theme;
pub mod vendor_pins;
pub mod version;
pub mod visual;
pub mod weights;

use sepctl_core::exit::{EXIT_INTERNAL, EXIT_USAGE};

/// 未实现子命令的固定返回：stderr 一行 + `4`。
///
/// 为什么不是 `3`（跳过）：`3` 表示"环境缺失且有原因落盘"，而这些子命令是
/// **还没实现**，混进 `3` 会让 CI 把"没写"当成"跳过"从而永远绿。
pub fn not_implemented(name: &str) -> u8 {
    eprintln!("未实现：{name}");
    EXIT_INTERNAL
}

/// 该构建未编入所需 feature 时的固定返回：stderr 一行 + `2`。
///
/// 为什么是 `2` 而不是 `3`：ARCH §2.3 明确"没编进来"是配置错误，不是环境缺失。
pub fn feature_missing(feature: &str, command: &str) -> u8 {
    eprintln!(
        "error: 此构建未启用 {feature} 特性；请用 cargo run --locked --manifest-path tools/Cargo.toml -p sepctl --features {feature} -- {command}"
    );
    EXIT_USAGE
}
