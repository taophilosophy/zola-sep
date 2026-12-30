# 安全策略（SECURITY.md）

## 支持版本

| 版本 | 支持 |
| ---- | ---- |
| 3.x  | ✅   |
| 2.x  | ✅（维护；v2 标签） |
| 1.x  | ❌（仅保留旧 `site.toml`/`sep-site.toml` 读取兼容） |
| 0.4.x | ❌   |

## 报告漏洞

- 请通过 GitHub 的 **Security → Advisories**（私密）提交，不要开公开 issue，以免在修复前暴露。
- 说明：复现步骤、影响版本、可能的利用路径；如涉及部署链（`zola build`／GitHub Pages 工作流），说明运行环境（Pages / 本地）。
- 我们会在收到后 7 天内确认，并在修复后于 `CHANGELOG.md` 与安全公告致谢。

## 安全相关设计要点

- 模板默认开启 Tera 自动转义；`| safe` 仅用于内容层与已登记的站点身份字段（见 README「信任边界」）。
- CSP 由 `[extra.sep].csp` 控制；GA 由自托管 `static/js/analytics.js` 加载，无内联脚本。
- 站点身份 URL 字段（`github`/`edit_base`/`logo`/`og_image`/`nav.url`）由 `sepctl check-site` 限定 scheme，并拒绝控制字符与首尾空白；导航与数据侧栏模板另有 scheme 允许清单作为二次防线。`[extra.sep]` 的安全相关值由 `theme-contract` E12–E15 拦截（`allowed_schemes` token 白名单、`csp_extra` 字符、`sidebar_source` 路径、`preset` 名与预词典存在性）。
- 随主题分发的第三方产物由 `THIRD-PARTY.lock` + `sepctl lock` 钉版。
- CI 全程 `permissions: contents: read`，actions 全 SHA 钉版。
- 工具链供应链：Windows 构建使用 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw
  （钉版 `20261104`，下载后校验 SHA-256），不使用 MSVC 工具链、不引入 GNU 工具；
  Rust 工具链滚动 stable（不钉版，见 SEP-CN 仓 ADR-0134）。

## 已知非漏洞

- 主题不读取内容仓的 `zh/`/`en/`/`baseline/`；内容由站点构建器注入 front matter。
- 演示内容为自写占位文本，不含 SEP 原文。
- `githubactions:S7631`（`.github/workflows/pages.yml` 的 `workflow_run` 作业 checkout）：该作业仅 `build` 工作流 `conclusion=success && event=push` 才进入，`pull_request`/fork 运行进不来；checkout 固定 `ref: main`、`persist-credentials: false`，作业权限仅 `contents: read`/`pages: read`，不执行任何 PR 代码。SonarCloud 规则按模式报警，经审计确认不可利用，已通过 SonarCloud 项目级设置 `sonar.issue.ignore.multicriteria`（`ruleKey=githubactions:S7631`，`resourceKey=.github/workflows/pages.yml`）排除（2026-12-30）。
