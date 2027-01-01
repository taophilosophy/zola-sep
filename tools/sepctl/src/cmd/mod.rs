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
pub mod sitemap;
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

/// 把 `u64` 转成 `f64`，与 `value as f64` 的单次舍入结果一致。
///
/// 拆成高、低 32 位后各自经 `f64::from` 无损转换，再用 `mul_add` 组合；
/// 这样既不触发 `cast_precision_loss`，也避免超大值在展示时出现额外误差。
pub(super) fn u64_to_f64(value: u64) -> f64 {
    let high = u32::try_from(value >> 32).unwrap_or_default();
    let low = u32::try_from(value & 0xFFFF_FFFF).unwrap_or_default();
    f64::from(high).mul_add(4_294_967_296.0, f64::from(low))
}

/// 把 `f64` 饱和截断为 `u64`，语义与 Rust 的 `value as u64` 相同。
///
/// NaN 与负数返回 `0`，正无穷或超过 `u64` 上限的值返回 `u64::MAX`；
/// 其余值向零截断。实现按 IEEE 754 位布局拆解，全程不使用 `as` 转换。
pub(super) fn f64_to_u64(value: f64) -> u64 {
    const SIGN_MASK: u64 = 0x8000_0000_0000_0000;
    const EXPONENT_MASK: u64 = 0x7FF0_0000_0000_0000;
    const MANTISSA_MASK: u64 = 0x000F_FFFF_FFFF_FFFF;
    const IMPLICIT_BIT: u64 = 0x0010_0000_0000_0000;

    let bits = value.to_bits();
    if value.is_nan() || bits & SIGN_MASK != 0 {
        return 0;
    }
    let exponent = (bits & EXPONENT_MASK) >> 52;
    if exponent == 0x7FF {
        // 正无穷；NaN 已在上方排除。
        return u64::MAX;
    }
    if exponent < 1023 {
        // 小于 1（含 0 与次正规数），向零截断为 0。
        return 0;
    }
    let unbiased = exponent.saturating_sub(1023);
    if unbiased >= 64 {
        return u64::MAX;
    }
    let significand = (bits & MANTISSA_MASK) | IMPLICIT_BIT;
    if unbiased >= 52 {
        let shift = unbiased.saturating_sub(52);
        let shift = u32::try_from(shift).unwrap_or(0);
        significand.checked_shl(shift).unwrap_or(0)
    } else {
        let shift = 52u64.saturating_sub(unbiased);
        let shift = u32::try_from(shift).unwrap_or(64);
        significand.checked_shr(shift).unwrap_or(0)
    }
}
