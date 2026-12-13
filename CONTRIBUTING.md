# 贡献指南

感谢参与 `zola-sep`。本仓是 Zola 主题（含 SEP-CN 预设），不包含 SEP 正文或译文。

## 环境

- Zola 0.23.6（预编译二进制即可）
- Rust stable（仅维护 `tools/audit` 与产物审计时需要）
- Python 3.11+（仅 `scripts/` 下的契约校验需要）
- **不需要 Node.js、npm 或 Bun**；请勿引入依赖它们的构建步骤

## 本地验证（提交前必跑）

```sh
zola build
zola check --skip-external-links
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- check-site sep-site.toml
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- i18n
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- fixtures
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- jsonld
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- snapshot
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- lock
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- theme-contract
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg linux --run --except browser
cargo run --locked --manifest-path tools/audit/Cargo.toml -- public --expect-integrity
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
- 不要提交 `public/`、`tools/audit/target/`、编辑器临时文件。

## 报告问题

请附：Zola 版本、站点配置片段（脱敏）、最小复现站点结构、`zola build` 输出。
安全问题请走 `SECURITY.md` 的私下渠道。
