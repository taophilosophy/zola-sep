#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(clippy::arithmetic_side_effects, reason = "测试代码允许算术副作用")
)]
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
//!   `vendor_pins`← 新增：workflow/action 里第三方钉值的一致性守卫
//!   assets   ← 新增：模板与 CSS `里引用的静态资源是否真实存在（get_url` 不会报错）
//!   weights  ← 新增：开关 → 页面下载量（从模板的 `_enabled` 条件推导归属）
//!   languages← 新增：`config.languages` 每种语言都要有 `*.<code>.md`（Zola 的空壳页守卫）
//!   gallery  ← 新增：官方主题画廊的收录条件自检（README、截图尺寸、theme.toml 必需字段）
//!   `root_dir` ← 新增：仓库根目录白名单（按日期产生的散件不许堆在根目录）

pub mod allowlist;
pub mod assets;
pub mod audit;
pub mod exit;
pub mod fixtures;
pub mod format;
pub mod gallery;
pub mod gates;
pub mod i18n;
pub mod languages;
pub mod lock;
pub mod metrics;
pub mod mime;
pub mod report_merge;
pub mod root_dir;
pub mod site;
pub mod sitecheck;
pub mod sitemap;
pub mod sitemetrics;
pub mod snapshot;
pub mod theme_contract;
pub mod vendor_pins;
pub mod weights;

pub use exit::Error;
