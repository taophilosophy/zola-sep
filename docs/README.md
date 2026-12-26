# docs 目录说明

这里是主题的**历史审计与设计档案**，不是当前使用文档。

- 当前使用文档随站点构建，源码在 [`../content/docs/`](../content/docs/)：
  快速开始、配置参考、部署、GitBook 布局、参考手册、标准基线（含工具链与版本说明）。
- [`2026-12-12-audit/`](2026-12-12-audit/) 是 2026-12-12 全量审计的
  ARCH/PRD/TASKS/QA 原始记录，其中不少条目已在后续版本完成或改写（例如
  Python 脚本已全部迁入 Rust `sepctl`）；引用前请以当前代码与 `CHANGELOG.md` 为准。
- 根目录的 `SECURITY-AUDIT-2026-12-08.md`、`SECURITY-AUDIT-2026-12-09.md`
  同样是历史记录；最新处置见 `SECURITY.md` 与 `SECURITY-AUDIT-2026-12-23.md`。
- [`performance/2026-12-23/`](performance/2026-12-23/) 是线上 `taophilosophy.github.io`
  修复前后的聚合火焰图、采样汇总与全量扫描摘要，对应根目录的 `SECURITY-AUDIT-2026-12-23.md`。

新增使用文档请写进 `content/docs/`，不要再往本目录堆叠临时设计稿。
