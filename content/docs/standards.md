+++
title = "标准基线"
description = "可验证、可复现、不过度声明的标准与合规边界。"
weight = 6
date = 2026-11-06
+++

本仓库以“可验证、可复现、不过度声言”为原则采用下列标准。**不宣称任何认证或
等级测评结论**；条款级对标与偏离记录在项目的 `rules/standards.json` 与各规格任务书中。

| 领域 | 采用基线 | 落地位置 |
| ---- | ---- | ---- |
| Zola 主题 | Zola 0.23.6（Tera 2）；`theme.toml` 官方字段、`[extra]` 默认合并、模板可覆盖 | `theme.toml`、`templates/`、`min_version` |
| HTML | WHATWG HTML Living Standard 结构约束；每页单一 `main` 与合理标题层级 | `sepctl browser` 的 DOM/axe 门禁、`sepctl audit` |
| 无障碍 | WCAG 2.2 AA 目标（对比度、键盘可达、焦点可见、跳过链接、reduced-motion、forced-colors） | 模板、`sass/css/a11y.scss`、axe/浏览器测试 |
| 安全 | CSP Level 3 语义（meta 可表达部分：`default-src`/`script-src`/`style-src`…）；SRI sha384；外链 scheme 白名单与控制字符拒绝；不可信内容 fail-closed | `templates/partials/csp.html`、模板 `allowed_schemes`、fixtures |
| 供应链 | GitHub Actions 全 40 位 SHA 钉版（pins 周核验）；Pagefind 资产 SHA-256 钉值；主题/字体/脚本许可清单；注册工作流/action 以移动主版本标签 `@v3` 钉版 | `.github/workflows`、`.github/actions/site-build`、`release.yml`、`THIRD-PARTY.lock` |
| 版本与变更 | SemVer 2.0.0；Keep a Changelog 1.1.0；旧配置兼容读取与 `MIGRATION-*.md` | `CHANGELOG.md`、`COMPATIBILITY.md`、`MIGRATION-*.md` |
| 开源与许可 | BSD-2-Clause；REUSE 元数据 | `LICENSE`、`REUSE.toml`、`NOTICE` |
| 工具链与版本 | Rust stable 滚动（当前 1.101.0；MSRV 1.101.0 由 `ci.yml` 的 msrv 作业校验）；edition 2024／resolver 3；Windows 为 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw（不用 MSVC、不引入 GNU 工具） | `tools/Cargo.toml`、`rust-toolchain.toml`、`.cargo/config.toml`、`.github/workflows/gates.yml` |

## 已知边界

- GitHub Pages 不提供自定义响应头：`frame-ancestors`、HSTS 之外的响应头策略只能由
  前置代理提供；主题的 meta CSP 覆盖其余可在文档内表达的指令。
- 数学公式依赖 MathJax 4（自托管）；Pagefind 搜索需要 extended 构建才支持中日韩分词。
- 外部链接（含上游归档 URL）的失效不属站内构建错误，由链接检查的忽略表登记。
- Windows 本地维护依赖 llvm-mingw（钉版 `20261104`，SHA-256 校验）；CI 的 Windows 腿使用
  `stable-x86_64-pc-windows-gnullvm` + 同一 llvm-mingw 版本，Linux 腿使用默认 stable。
