//! sepctl 的浏览器子系统。
//!
//! 本轮（T01）只交付 crate 边界与 feature 隔离：整个 crate 零依赖，只暴露一个
//! `placeholder` 让 `sepctl` 在 `--features browser` 下有东西可连。
//! T10–T13 会在这里补齐 `launch` / `server` / `collect` / `ready` / `axe` /
//! `perf` / `report` / `matrix`，并引入 chromiumoxide 0.9.1 + tokio + tiny_http。
//!
//! 边界为什么是独立 crate 而不是 `#[cfg(feature)]`：见 ARCH §1.2 —— 依赖列表与
//! 测试面都干净得多，且默认构建必然是零浏览器依赖。

/// 存在性标记：证明 `sepctl --features browser` 能连上本 crate。
///
/// 返回值刻意选一个与浏览器无关的常量，任何断言它的测试都只是在测「feature 接线通」，
/// 不会因为后续 T10 的实现变化而失效。
pub fn placeholder() -> &'static str {
    "sepctl-browser"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_is_stable() {
        assert_eq!(placeholder(), "sepctl-browser");
    }
}
