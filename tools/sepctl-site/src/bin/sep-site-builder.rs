//! 向后兼容的 `sep-site-builder` 入口（逻辑与 `sepctl site build` 共用 `sepctl_site` 库）。
fn main() {
    sepctl_site::main();
}
