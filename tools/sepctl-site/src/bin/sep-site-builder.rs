#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        reason = "测试中对固定坐标做算术检查没有意义"
    )
)]
//! 向后兼容的 `sep-site-builder` 入口（逻辑与 `sepctl site build` 共用 `sepctl_site` 库）。
fn main() {
    sepctl_site::main();
}
