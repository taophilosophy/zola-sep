# MIGRATION 3.0：从 2.x 升级

| 项 | 值 |
| --- | --- |
| 目标版本 | 3.0.0 |
| 日期 | 2026-12-25 |
| 适用 | 使用 2.0–2.2.x 的站点与 CI |

3.0.0 是**契约收敛 + 发布链硬化**，不是视觉重做：视觉、布局令牌、`[extra.sep]` 的
大部分选项与内容钩子（`contracts/hooks.md`）保持 2.x 语义。破坏性变化集中在
「配置键收敛」「站点产物洁净」「结构化数据语义」「抓取策略」四处。

> 本文件此前误存 2.0 的迁移稿（与 `MIGRATION-2.0.md` 同文）。2.x 的破坏性变更
> 以 `MIGRATION-2.0.md` 为准；本文件只描述 3.0。

## 1. 破坏性变更

### 1.1 移除 `outline_level`（1.x 遗留别名）

3.0 起只认 `[extra.sep].outline` 与页面／父分区 `[extra].outline`。`outline_level`
已从模板、`theme.toml`、`sepctl` 的 schema 白名单与 README 配置表全部移除。

- **装成主题**的站点：仍写 `outline_level` 会被 `sepctl theme-contract`（E06/E10）
  判为未知键，`sepctl check-site` 也会告警。请改为 `outline`。
- **只复制 `templates/`** 的站点：模板不再读 `outline_level`，旧键静默失效
  （大纲回退 `[2, 3]`）。

```toml
[extra.sep]
outline = [2, 3]      # 原 outline_level = [2, 3]
```

### 1.2 构建期数据不再进入站点产物

`sepctl site build` 在 `zola build` 之后、Pagefind 之前删除产物里的 `toc.*.json`
与 `sidebar*.json`。这些文件只服务构建期 `load_data`，此前会被 GitHub Pages 原样
公开（线上实测 `toc.doc.a.zh.json` 58 KB、全站 115 个约 11 MB 可匿名读取），并计入
部署体积预算。

- 依赖「抓取站点上的 TOC JSON」的外部脚本会失效；改读内容仓 `zh/SUMMARY.md` /
  `baseline/`，或让构建步骤在清理前导出。
- `[extra.sep].sidebar_source` 指向的**运行时片段**（如 `/nav/<lang>.html`）不受影响。

### 1.3 `metrics.json` 不再写入 `public/`

`sepctl site-metrics` 改为写 `--out`（默认 `reports/metrics.json`）。此前默认写
`<public>/metrics.json`，公开暴露内部体积指标（线上 200 可达）。

- `tests/site-budgets.toml` 的预算判定不变。
- CI 需要归档指标时改读 `reports/metrics.json`。

### 1.4 结构化数据：区分学术页与普通页，日期改机器格式

- JSON-LD 的 `@type`：带 `[extra.version]` 或显式 `[extra].scholarly = true` 的页面
  输出 `ScholarlyArticle`；其余页面（目录页、术语表、人名表、进度页）输出 `WebPage`。
  此前所有 `page.html` 一律 `ScholarlyArticle`，把索引页误标为学术文章。
- `datePublished` / `dateModified` / `citation_publication_date` 只取机器可读日期。
  构建器新增 `first_published_iso` / `substantive_revision_iso`（`YYYY-MM-DD`），与
  展示用 `first_published` / `substantive_revision` 并列；模板优先取 `*_iso`，
  没有时回退展示文本（无构建器的站点行为不变）。
- `citation_publication_date` 按 Google Scholar 口径输出 `YYYY/MM/DD`。

### 1.5 抓取策略：`noindex` 与 `stub`

新增 `[extra].noindex`（任意页面）与构建器写入的 `[extra].stub`（正文恰好一行 H1 的
骨架词条）。命中任一项时 `head.html` 输出
`<meta name="robots" content="noindex, follow">`。SEP-CN 站上 1865 条骨架词条因此
不进索引，但保留站内链接与导航。

- 判据由构建器计算（`body_is_stub`），模板只读真值、不提供反向开关。
- 若希望骨架页被索引，请在内容仓补正文，或在该页 `[extra]` 显式覆盖 `stub = false`
  并在站点二次确认（主题不替站点做决定）。

### 1.6 别名页输出 `noindex` 与 `canonical`

Zola 0.23.6 的内置 `internal/alias.html` 只能由**站点层**覆盖（主题层无法覆盖，
已实测）。`sepctl site build` 在站点 `templates/internal/alias.html` 缺失时写入
脚手架（已存在则不覆盖），让 `/zh/...` 等旧地址跳转页带 `noindex, follow` 与
`canonical`，不再被当成重复入口索引。

## 2. 新增能力（非破坏）

- **自引用 `hreflang`**：每个语言版本都输出指向自己的 `hreflang`；`x-default` 仍取
  默认语言版本。
- **标题品牌去重**：内容标题已含站点品牌时不再追加站点名（英文首页此前得到
  「A — B — A — B」式重复长标题）。
- **词条级描述回退**：正文无 `description` 时使用站点描述（不伪造摘要）。
- **部署链质量前置**：注册工作流 `deploy-pages.yml` 的调用方把质量门禁作为部署前置
  （失败即不发布），部署构建写入 `build-info.json`（仅含公开提交哈希）以便追溯。
- **产物清洁断言**：部署链断言 `public/` 不含 `toc.*.json`、`sidebar*.json`、
  `metrics.json`。

## 3. 工具链边界（不变）

生产与部署只依赖 `cargo` / `zola` / `pagefind` / `git`，没有 Node、npm、Bun、Python。
本地跑浏览器套件需要 Chrome/Chromium；`pagefind` 必须是 extended 构建：

```sh
cargo install pagefind --features extended --locked
```

`pagefind --version` **不暴露**构建风味，不能用它判断是否 extended；升级版本时按 README
的步骤解压一个中文分片，确认里面有词级切分。

## 4. 升级检查清单

1. 全局搜索 `outline_level`，改为 `outline`。
2. 若有脚本读取站点上的 `toc.*.json` / `metrics.json`，改为读内容仓或 `reports/`。
3. 若下游站点自行实现 JSON-LD，确认非学术页不再声明 `ScholarlyArticle`。
4. 复跑：`sepctl theme-contract`、`sepctl check-site zola.toml`、`sepctl i18n`、
   `sepctl site build --check`。
5. CI 若直接调用 `deploy-pages.yml@v2`，升级到 `@v3`；确认主题子模块仍是
   `git submodule add -b main`（`.gitmodules` 有 `branch = main`）。
