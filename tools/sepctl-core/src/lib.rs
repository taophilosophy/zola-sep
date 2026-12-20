//! sepctl 的纯逻辑核心：不碰网络、不碰浏览器，全部可被 `cargo test` 覆盖。
//!
//! 每个模块对应一个被取代的脚本（ARCH §1.3 / §1.4）：
//!   site     ← scripts/check-site.py
//!   i18n     ← scripts/check-i18n.sh
//!   snapshot ← scripts/snapshot.py
//!   lock     ← scripts/verify-third-party-lock.py
//!   audit    ← tools/audit/src/main.rs（整 crate 并入）
//!   gates    ← 新增：tools/gates.toml 的解析与腿比对
//!   allowlist← 新增：tests/*/allowlist.toml 的解析与到期校验（T12 的依赖）
//!   vendor_pins← 新增：workflow/action 里第三方钉值的一致性守卫

pub mod allowlist;
pub mod audit;
pub mod exit;
pub mod fixtures;
pub mod format;
pub mod gates;
pub mod i18n;
pub mod lock;
pub mod metrics;
pub mod mime;
pub mod report_merge;
pub mod site;
pub mod sitecheck;
pub mod sitemetrics;
pub mod snapshot;
pub mod theme_contract;
pub mod vendor_pins;

pub use exit::Error;
