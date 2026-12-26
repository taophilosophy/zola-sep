# 贡献指南

感谢参与 `zola-sep`。本仓是 Zola 主题（含 SEP-CN 预设），不包含 SEP 正文或译文。

## 环境

- Zola 0.23.6（预编译二进制即可）
- Rust stable（维护 `tools/sepctl` 门禁、浏览器套件与产物审计）
- Windows 本地构建：LLVM 原生工具链（见 SEP-CN 仓 ADR-0134）——`rustup set default-host x86_64-pc-windows-gnullvm`、
  仅保留滚动 stable 工具链，并安装 [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)（钉版 `20261104`，
  SHA-256 `552191b5754c49a5a20723276a6fc56541ea1922c4c50b7b669022333fc1b40f`）后把其 `bin` 加入 `PATH`。
  **不使用 MSVC 工具链，不引入 GNU 工具**（不装 gcc/binutils/MSYS2；llvm-mingw 的 gcc/ar 等名字是 LLVM 工具别名）
- **不需要 Node.js、npm 或 Bun**；请勿引入依赖它们的构建步骤

## 本地验证（提交前必跑）

```sh
zola build
zola check --skip-external-links
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- site build --check
cargo test --locked --manifest-path tools/Cargo.toml --workspace
cargo fmt --all --manifest-path tools/Cargo.toml -- --check
cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets -- -D warnings -D unsafe_code
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- check-site zola.toml
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- i18n
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- fixtures
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- jsonld
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- snapshot
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- lock
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- theme-contract
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- audit public --expect-integrity
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg linux --run --except browser
```

全部通过后再提交。CI 会复跑同一组门禁。

## 模板与配置约定

- 行为默认值只写在 `theme.toml` 的 `[extra.sep]`；站点只写覆盖键。
- 核心模板不得出现 SEP 词条语义（作者、版次、pubinfo、`ScholarlyArticle`）；
  这些只放 `templates/presets/sep-cn/`，由 `preset = "sep-cn"` 触发。
- 侧栏数据契约见 `specs/079-theme-generalization/contracts/toc.md`（SEP-CN 仓）与 README。
- 外部链接只允许 `http:`、`https:`、`mailto:`、`tel:` 或站内绝对路径；
  `javascript:`/`data:`/`vbscript:`/`file:`/`blob:`/`about:` 一律拒绝。
- 新增第三方静态资源必须登记 `THIRD-PARTY.lock` 并附许可全文。

## 提交

- 中文一行提交信息；小步提交。
- 破坏性改动先改 `MIGRATION-*.md` 与 `CHANGELOG.md`，并按 SemVer 升主版本。
- 不要提交 `public/`、`tools/target/`、编辑器临时文件。

## 报告问题

请附：Zola 版本、站点配置片段（脱敏）、最小复现站点结构、`zola build` 输出。
安全问题请走 `SECURITY.md` 的私下渠道。
