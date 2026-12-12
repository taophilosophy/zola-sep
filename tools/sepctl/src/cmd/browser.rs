//! `browser`：浏览器子系统入口（T10–T13）。
//!
//! 两种情形必须区分清楚（ARCH §2.3）：
//!   * **没编进来**（默认构建）→ `error: 此构建未启用 browser 特性；…` + `2`。
//!   * **编进来了但还没实现**（本轮）→ `未实现：browser` + `4`。
//!
//! 混为一谈会让 CI 把"忘记带 --features browser"当成"跳过"而永远绿。

use sepctl_core::format::OutputFormat;

/// 执行 `sepctl browser …`。
pub fn run(format: OutputFormat) -> u8 {
    #[cfg(not(feature = "browser"))]
    {
        let _ = format;
        super::feature_missing("browser", "browser")
    }
    #[cfg(feature = "browser")]
    {
        // 连一下 sepctl-browser，证明 feature 接线通；实现留给 T10。
        let _ = format;
        eprintln!(
            "未实现：browser 子系统（T10–T13）；已确认 sepctl-browser 已链接（placeholder = {}）",
            sepctl_browser::placeholder()
        );
        sepctl_core::exit::EXIT_INTERNAL
    }
}
