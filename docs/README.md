# docs 目录说明

这里是主题的**历史审计与设计档案**，不是当前使用文档。

- 当前使用文档随站点构建，源码在 [`../content/docs/`](../content/docs/)：
  快速开始、配置参考、部署、GitBook 布局、参考手册、标准基线（含工具链与版本说明）。
- [`2026-12-12-audit/`](2026-12-12-audit/) 是 2026-12-12 全量审计的
  ARCH/PRD/TASKS/QA 原始记录，其中不少条目已在后续版本完成或改写（例如
  Python 脚本已全部迁入 Rust `sepctl`）；引用前请以当前代码与 `CHANGELOG.md` 为准。
- [`security/`](security/) 是历次安全审计的原始记录（`SECURITY-AUDIT-2026-12-08/09/23/24/25.md`）；
  最新处置口径见 `../SECURITY.md`。
- [`performance/2026-12-23/`](performance/2026-12-23/) 是线上 `taophilosophy.github.io`
  修复前后的聚合火焰图、采样汇总与全量扫描摘要，对应
  [`security/SECURITY-AUDIT-2026-12-23.md`](security/SECURITY-AUDIT-2026-12-23.md)。

**根目录白名单**（见 `../CONTRIBUTING.md` 的「根目录纪律」）：仓库根只放
发布面复用的固定文件（README／LICENSE／NOTICE／CHANGELOG／CONTRIBUTING／
SECURITY／GOVERNANCE／CODE_OF_CONDUCT／CITATION／COMPATIBILITY／MIGRATION-*／
theme.toml／zola.toml／REUSE.toml／THIRD-PARTY.lock／budgets.toml／
screenshot.png／点文件）。任何**按日期产生的记录**（审计、性能、复盘、临时日志）
一律落 `docs/` 下的分类子目录，不得堆在根目录；新增根目录条目必须先改白名单
并在提交信息里说明理由。
