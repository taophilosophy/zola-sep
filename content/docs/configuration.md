+++
title = "配置参考"
description = "zola.toml 的站点身份、主题选项、base_url 与搜索配置。"
weight = 2
date = 2026-11-02
+++

原则：**新站点只用一份 `zola.toml`**。

工具链与版本：Zola 0.23.6；维护工具链 Rust stable 滚动（edition 2024 / resolver 3），Windows 为
LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw（不用 MSVC、不引入 GNU 工具；见
[参考手册](@/docs/reference.md) 的“工具链与版本”）。

- `[extra.sep]`：主题行为选项（全部默认值来自 `theme.toml`，站点只写需要覆盖的键）。
- `[extra.sep.site]`：站点身份（品牌、导航、仓库、编辑入口、分享图、语言显示名、
  构建器显示文案），键集与原 `site.toml` 相同。

## base_url 与子路径部署

`base_url` 是站点最终地址，也是主题输出站内链接的基址：

- 根域名或用户站点：`https://taophilosophy.github.io/`；
- Project Pages 子路径：`https://taophilosophy.github.io/zola-sep/`（仓库名即子路径）；
- 自定义域名按实际根地址写，**末尾保留斜杠**。

主题的页/分区 `permalink` 是根相对路径（如 `/demo/entry/`），模板统一经 `sep.href`
拼上 `base_url` 输出绝对 URL；因此 `base_url` 必须包含部署子路径。`sepctl site build --check`
在 `base_url` 带子路径时会拒绝缺少该前缀的根相对站内链接（否则浏览器会解析到域名根 404）。

## 兼容层（旧站点无需修改）

读取优先级（高 → 低）：

1. `zola.toml` 的 `[extra.sep.site]`（非空时生效）
2. 站点根目录 `site.toml`（2.x）
3. 站点根目录 `sep-site.toml`（1.x）
4. 无身份配置：品牌回退 `config.title`、描述回退 `config.description`，零配置可构建

新旧并存时 `sepctl check-site` 告警，实际以 `[extra.sep.site]` 为准。
`[build]` 表（构建器显示文案）同样可写在 `[extra.sep.site.build]` 或旧 `site.toml`。
新站点不要再创建 `site.toml`；把身份直接写进 `zola.toml`（本仓库演示站即是范例）。

## 站点身份示例

```toml
base_url = "https://taophilosophy.github.io/zola-sep/"
title = "My Docs"
theme = "zola-sep"

[extra.sep]
pagefind = true          # 安装 Pagefind 后开启搜索
math = true              # 含 .sep-math 或 $...$ 时按需加载 MathJax

[extra.sep.site]
github = "https://github.com/you/repo"
license = "CC BY-SA 4.0"
license_url = "https://creativecommons.org/licenses/by-sa/4.0/"  # 可选：输出 <link rel="license">
author = "Your Name"          # 可选：meta author（缺省回退 config.author）
logo = "logo.svg"             # static/ 内路径或绝对 URL
logo_dark = "logo-dark.svg"   # 可选，暗色主题用
logo_alt = "Site logo"
og_image = "og-cover.png"
edit_base = "https://github.com/you/repo/edit/main/"
# 可选：站点图标组与主题色（缺省不输出任何标签；路径走 get_url，子路径部署不丢前缀）
favicon = "favicon.ico"
icon_svg = "logo.svg"
apple_touch_icon = "apple-touch-icon.png"
manifest = "site.webmanifest"
theme_color = { light = "#ffffff", dark = "#18181b" }  # 也可写单个字符串

[extra.sep.site.brand]
zh = "我的文档"
en = "My Docs"

[extra.sep.site.tagline]
zh = "副标题"
en = "Tagline"

[extra.sep.site.description]
zh = "分享与搜索描述"
en = "Description for meta"

[extra.sep.site.language_labels]
zh = "简体中文"
en = "English"

# 顶部导航；<48rem 自动进导航屏；items 生成下拉分组
[[extra.sep.site.nav]]
key = "nav_home"
path = "@/_index.md"                 # 站内页/分区
labels = { zh = "首页", en = "Home" }

[[extra.sep.site.nav]]
key = "nav_docs"
path = "@/docs/_index.md"
labels = { zh = "文档", en = "Docs" }

[[extra.sep.site.nav]]
key = "nav_repo"
url = "https://github.com/you/repo"  # 外链
langs = ["zh"]                        # 语言过滤；旧名 langs 等价
labels = { zh = "仓库", en = "Repo" }
```

`[extra.sep.site]` 的图标组与站点元数据都是**可选键**：`favicon`／`icon_svg`／`apple_touch_icon`／
`manifest` 只写有文件的那几个；`theme_color` 写字符串（单值）或 `{ light, dark }`（按系统配色输出两条
`meta name="theme-color"`）；`license`＋`license_url` 同时给出时 head 输出 `<link rel="license">`。
`author` 写入 `<meta name="author">`，缺省回退 `config.author`；head 另输出
`<meta name="generator" content="Zola v…">`，非 noindex 页显式输出 `<meta name="robots" content="index, follow">`。

## 主题行为选项

全部键与默认值以 `theme.toml` 的 `[extra.sep]` 为准（[主题 README 的选项表](https://github.com/taophilosophy/zola-sep#extrasep-选项默认值以-themetoml-为准)与
[参考手册](@/docs/reference.md) 的配置表同步列出）；常用键：`preset`、`nav_mode`、`toc_per_doc`、
`outline`、`sidebar`、`aside`、`site_title`、`breadcrumbs`、`catalog_switch`、`footer_meta`、
`edit_link`、`last_updated`、`og_image`、`sidebar_source`、`math`、`lightbox`、`copy_code`、
`integrity`、`pagefind`、`backlinks`、`backlinks_limit`、`reading_time`、`csp`、
`allowed_schemes`、`search_result_limit`、`search_max_pages`、`csp_extra`、`i18n.<lang>`。
逐页/逐分区覆盖用页面 front matter `[extra]`（如 `sidebar = false`、`outline = [2, 4]`、
`math = false`、`edit_link = false`），优先级：页面 → 父分区 → `[extra.sep]` → 内置默认。

完整说明（侧栏数据契约、i18n 合并、页面组件、提示块、分析、安全边界、工具链与开发命令等）
在[参考手册](@/docs/reference.md)。

## 未发布变更（3.2.x）

- **Sass 样式源**：`static/css/*.css` 迁入 `sass/css/*.scss`（新增 `_mixins.scss` 断点与通用 mixin），
  `compile_sass = true`；Zola 内置 grass 以压缩模式输出 `public/css/`，无 Node／npm 打包。
  站点仍可用 `static/css/<同名>.css` 覆盖（Zola 最后复制 static，静态文件优先于 Sass 编译产物）。
- **Atom / RSS 双 feed**：主题新增 `templates/rss.xml`（RSS 2.0，摘要版，作者用 `<dc:creator>`；
  channel `<description>` 缺失时回退站点标题/base_url）；`feed_filenames = ["atom.xml", "rss.xml"]`
  同时产出两种格式，head 按该列表逐个输出自动发现（显式空数组不输出任何 feed 链接）。
  非默认语言的 `feed_filenames` 不继承顶层，须在 `[languages.xx]` 再写一次。演示站也开启 feed，
  演示正文页补 `date`（Zola 只收录带 `date` 的页面）。
- **阅读时长行并入字数**：`reading_time` 开启时标题下输出 `page.word_count`，如
  “约 3 分钟 · 1200 字”／“3 min read · 1200 words”；i18n 新增 `word_count` 键。
- **官方翻译层**：站点可用 Zola `[translations]`（默认语言）与 `[languages.<code>.translations]`
  覆盖界面文案——作为 i18n 合并链的 L4 最高优先层。主题只消费主题词典已知键（值不得含引号/反斜杠/换行；
  未知键由 `sepctl i18n` 报 warn，不阻断站点自有翻译）；Zola 0.23.6 不允许默认语言同时写
  `[translations]` 与 `[languages.<default>.translations]`（会报重复定义）。
- **sitemap 阈值预警**：`sepctl sitemap-budget` 与 `sepctl site build --check` 按内容目录 `content/`
  条目数（与 Zola 拆分判据一致；无内容目录时退回 sitemap `<loc>`）在 ≥24,000 报 warn、≥30,000 或
  出现 `sitemap1.xml` 报 error。

## 3.2 变更（行为差异）

迁移步骤见 `MIGRATION-3.2.md`；影响配置与产物的变更：

- **配置 fail-fast**：未知 `preset`、非法 `outline`（不是 `false`／数字／`[min,max]`／
  `"deep"`）、`csp_extra` 含双引号或换行会让构建直接失败并点名键名，不再静默回退。
- **`hidden` 双读与索引**：原生 `hidden = true` 与旧写法 `[extra].hidden = true` 等价，
  都不进分区列表／侧栏／sitemap；隐藏页与 `noindex`／`stub` 页统一 `noindex, follow`
  且不送 Pagefind（无 `data-pagefind-body`）。`[extra].hidden` 保留到 4.0。
- **两个新块的默认值**：`backlinks` 与 `reading_time` 默认 `"auto"`——`preset = "sep-cn"`
  的站点默认开启（标题下阅读时长、文末「被以下条目引用」），通用站点默认关闭；显式
  `false`／`true` 覆盖。
- **Atom feed**：`templates/atom.xml` 覆盖 Zola 内置模板（作者优先读 `[extra].authors`，
  条目为纯文本摘要而非整页 HTML）；head 在 `section.generate_feeds`（卷分区 feed，卷内页
  继承）或 `config.generate_feeds`（站点 feed）时输出
  `<link rel="alternate" type="application/atom+xml">`。构建器为卷分区写
  `generate_feeds = true`、为词条页写 `date`（实质修订日优先）、为骨架／目录／辅助页写
  `include_in_feeds = false`；全站条数由 `zola.toml` 的 `feed_limit` 限制。
- **作者索引 `/authors/`**：构建器聚合 `content/authors.json`（zh 词条 `extra.authors`＋
  `zh/ren-ming-biao.md` 归一）并写 `content/authors.md`（`template = "authors.html"`），
  主题按姓氏 A–Z 分节渲染；`authors.json` 属构建期数据（`ignored_content` + 产物清理）。
- **CSP 分档**：提示块标题改为静态 CSS（`:lang(zh)` 中文、默认英文兜底），`head.html`
  不再输出内联 `<style>`；`csp.html` 的 `style-src` 在 `math = false` 时只有 `'self'`，
  `math = true` 时保留 `'unsafe-inline'`（MathJax 写内联样式）。i18n 词典的 `alert_*`
  五个键随静态化移除（站点覆盖文案改由自定义 CSS 提供）。

## 3.1 变更（行为差异）

- **sitemap 与抓取策略一致**：主题新增 `templates/sitemap.xml`，按与 `head.html` 相同的
  判据排除 `[extra].stub` 与 `[extra].noindex = true` 的页面，避免骨架词条与别名页仍通过
  sitemap 暴露给爬虫；正常页面仍输出 `<loc>` 与 `<lastmod>`。若站点自行覆盖
  `templates/sitemap.xml`，需自行保留该过滤。
- **smoke 支持非 HTML 产物**：`sepctl smoke` 的 `path` 可直接指向 `sitemap.xml` 等已存在
  的文本文件，不再强制按目录拼接 `index.html`。

## 3.0 变更（行为差异）

逐条的迁移步骤见 `MIGRATION-3.0.md`；这里只列影响配置与产物语义的六处：

- **`outline_level` 已移除**：3.0 只认 `[extra.sep].outline` 与页面／父分区
  `[extra].outline`；旧键不再被读取，大纲回退默认 `[2, 3]`。
- **构建期数据不进产物**：`zola.toml` 写
  `ignored_content = ["**/toc.*.json", "**/sidebar*.json"]`，`static/` 侧另写
  `ignored_static = ["**/toc.*.json", "**/toc.json", "**/sidebar*.json"]`（两处都必须
  带 `**/`：Zola 以完整路径匹配 glob，裸 `toc.*.json` 命不中带点号的完整文件名）。
  3.2 起 `sepctl site build` 把 TOC JSON 主写到站点 `static/`（`load_data` 优先读这里），
  同时仍写一份到 `content/` 作过渡，因此两行都要配。`sepctl site build` 在 `zola build`
  后、Pagefind 前还会再清理一遍（第三层保险），所以用 `zola build` 直出的站点需自己配置这两行。
- **体积指标出产物**：`sepctl site-metrics` 写 `--out`（默认 `reports/metrics.json`），
  拒绝把输出放进 `public/`；此前默认写 `<public>/metrics.json` 会公开内部指标。
- **抓取策略**：`[extra].noindex = true` 或构建器写入的 `[extra].stub`（正文恰为一行的
  骨架词条）会让页面输出 `<meta name="robots" content="noindex, follow">`；判据在构建期
  计算，模板只读真值，不提供反向开关。
- **结构化数据分型**：带 `[extra.version]` 或显式 `[extra].scholarly = true` 的页面输出
  `ScholarlyArticle`，其余页面（目录页、术语表、进度页等）输出 `WebPage`；
  `citation_*` meta 只在学术页输出。
- **机器可读日期**：`datePublished` / `dateModified` / `citation_publication_date` 优先取
  `[extra.version].first_published_iso` / `substantive_revision_iso`（`YYYY-MM-DD`），
  缺省回退展示文本；`citation_publication_date` 按 Google Scholar 口径输出 `YYYY/MM/DD`。

## 搜索与 Pagefind

- `pagefind = true` 时主题渲染搜索按钮；构建后必须对 `public/` 运行 Pagefind extended：
  推荐 `cargo install pagefind --features extended --locked`，或下载官方
  `pagefind_extended-*` 资产并按仓库钉值校验 sha256。
- `sepctl site build` 在 `pagefind` 位于 PATH 时自动生成索引；未安装时跳过并告警。
- 中文、日文、泰文必须用 extended 构建：标准版不切分无空格文本，搜索会静默缺词。
- `pagefind --version` 只打印 `pagefind x.y.z`，**不暴露构建风味**；是否 extended
  以安装的资产名（`pagefind_extended-*`）与钉值校验为准。

## 主题预设

`preset = "sep-cn"` 启用 SEP 词条语义（作者/版次/pubinfo/JSON-LD 结构化数据/预设文案）：
带 `[extra.version]` 或 `[extra].scholarly` 的词条页输出 `ScholarlyArticle`，目录页等输出
`WebPage`。通用文档站保持默认空字符串。
