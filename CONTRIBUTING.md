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

## 目录结构约定

### 根目录纪律（白名单制）

仓库根目录只放**发布面复用的固定文件**，不承担任何「按日期产生的记录」。白名单如下，
新增条目必须先改本节并在提交信息里写明理由（`sepctl check-site` 会校验这份清单）：

- 开源与治理固定件：`README.md`、`LICENSE`、`NOTICE`、`CHANGELOG.md`、`CONTRIBUTING.md`、
  `SECURITY.md`、`GOVERNANCE.md`、`CODE_OF_CONDUCT.md`、`CITATION.cff`、`COMPATIBILITY.md`
- Zola 与主题运行必需：`theme.toml`、`zola.toml`
- 工具与合规数据：`REUSE.toml`、`THIRD-PARTY.lock`、`budgets.toml`、`rust-toolchain.toml`
- 画廊要求：`screenshot.png`（官方要求 2000×1000）
- 版本迁移：`MIGRATION-<版本>.md`（每个破坏性版本一份，只追加）
- 点文件：`.gitattributes`、`.gitignore`、`.sonarcloud.properties`、`.editorconfig`

**根目录允许的目录**：`.github`、`content`、`contracts`、`docs`、`sass`、`static`、`templates`、
`tests`、`tools`（以及已忽略的 `public`、`reports`、`themes`、`script` 与任意点目录）。
这份清单由 `sepctl root-dir` 机器校验（门禁 `root-dir`），与本节逐字对应。

**禁止**在根目录新建的内容：

| 类型 | 正确落点 |
| ---- | ---- |
| 按日期产生的审计／复盘／性能记录（`SECURITY-AUDIT-YYYY-MM-DD.md`、`*-audit-*.md` 等） | `docs/<分类>/`（如 `docs/security/`） |
| 临时日志与调试产物（`*.log`、火焰图、采样 JSON） | `reports/`（已在 `.gitignore`）或 `docs/performance/<日期>/` |
| 设计稿、任务清单、执行记录 | `docs/` 下的分类子目录 |
| 脚本与一次性工具 | `tools/`（Rust）或 `script/`（本地临时，不入库） |

### 其他约定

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
