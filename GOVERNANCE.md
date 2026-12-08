# 治理

## 决策方式

- 本仓由 `taophilosophy` 组织维护，`CODEOWNERS` 指定最终审阅人。
- 影响使用者的变更（配置键、数据契约、默认值、安全策略）走 Issue 讨论 → PR；
  破坏性变更须同时更新 `CHANGELOG.md` 与对应 `MIGRATION-*.md`，并按 SemVer 升主版本。
- 小修（拼写、注释、内部重构）可直接 PR。

## 版本与发布

- 版本号遵循 [SemVer 2.0.0](https://semver.org/spec/v2.0.0.html)。
- `CHANGELOG.md` 遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)。
- 发布即打 tag（`vX.Y.Z`），tag 必须与 `CHANGELOG.md` 顶部条目一致。
- 主题使用者以 git submodule 钉 tag；`main` 只保证通过 CI，不承诺稳定。

## 角色

| 角色 | 职责 |
| ---- | ---- |
| 维护者 | 合并 PR、发布版本、裁决争议、处理安全报告 |
| 贡献者 | 提交 PR/Issue，遵守 `CONTRIBUTING.md` 与行为准则 |
| 使用者 | 通过 submodule 或复制 `templates/` 使用；问题走 Issue |

## 变更类别与审批

| 类别 | 例子 | 审批 |
| ---- | ---- | ---- |
| 补丁 | 样式修正、文档、fixture | 一名维护者 |
| 次要 | 新配置键、新组件、新演示 | 一名维护者 + CI 全绿 |
| 主要 | 移除键、改默认值、改数据契约、改 URL 结构 | 维护者讨论 + 迁移文档 + CI 全绿 |

## 安全

见 `SECURITY.md`。安全修复可跳过常规讨论，直接修复并在 `CHANGELOG.md` 记 `Security` 条目。

## 冲突处理

技术分歧以“可复算的证据”为准：能通过 `zola build`、门禁脚本或产物审计验证的方案优先。
无法用证据裁决的，由维护者裁定并在 Issue 中记录理由。
