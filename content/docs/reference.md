+++
title = "参考手册"
description = "zola-sep 主题完整参考：功能、目录结构、配置、i18n、侧栏数据、组件、安全边界与开发命令。"
weight = 5
date = 2026-11-05
+++

> 本文是主题的完整参考手册（3.x 权威版），覆盖功能、目录结构、配置、i18n、侧栏数据、
> 组件、安全边界与开发命令。快速上手与部署请看[快速开始](@/docs/quickstart.md)与
> [部署](@/docs/deployment.md)；3.0／3.1 的行为差异见[配置参考](@/docs/configuration.md)
> 的变更小节，迁移步骤见 `MIGRATION-3.0.md`。
>
> 站点身份的新规范写法是 `zola.toml` 的 `[extra.sep.site]`；旧的根目录 `site.toml`
> （1.x 兼容名 `sep-site.toml`）仍被自动读取。2.x 旧版 README 的细节已并入本文并随 3.x
> 更新，不再单独维护旧稿。

在线演示：<https://taophilosophy.github.io/zola-sep/>（`/generic/` 零数据、`/manual/` 手写目录、`/demo/` SEP 预设）。

Zola 版文档阅读主题：结构对齐三栏阅读站版式：**顶部导航 + 左侧目录 + 正文 + 右侧页内大纲**，
窄屏有本地导航条（打开目录、本页大纲下拉、回到顶部）与导航屏。配色与阅读功能按 SEP 实现，
版面尺寸取自 FreeBSD-ask 仓库阅读站主题的纯 rem 制。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。本仓库不包含 SEP 正文、译文或图片；
> 演示内容均为自写占位文本。

**1.0.0 起契约冻结**：模板层、`site.toml`（1.x 兼容名 `sep-site.toml` 仍回退读取）、i18n 与 front matter 开关按本文件执行；
破坏性改动走主版本号与 `MIGRATION-*.md`。

## 功能

| 功能 | 说明 |
| ---- | ---- |
| 三栏布局 | 固定侧栏（≥60rem）＋正文＋右栏大纲（≥80rem）；正文列 `min(68rem, 100%)`，版心 90/110/130rem 三档，侧栏 17/18rem、≥90rem 为 `clamp(18rem, 15vw, 22rem)` |
| 顶栏 | 品牌居侧栏列中线，品牌链接按当前语言回首页；搜索起于正文列盒左缘；导航贴右；动作组（语言/深浅色/GitHub）压角，≥90rem 让出右栏中线 |
| 站点身份 | 推荐写在 `zola.toml` 的 `[extra.sep.site]`；兼容根目录 `site.toml`/`sep-site.toml`。提供品牌、副标题、导航、仓库、编辑入口与分享图；本地化字段按语言取值；缺失时退 `config.title` / `config.description` |
| 404 | Zola 0.23.6 只生成根 404.html；`base-bare.html` 骨架复用同一套样式，页面静态列出全部配置语言；`pagefind` 开启时 404 额外输出搜索按钮（`data-search-open`）、搜索弹窗与 `search.js`，并补 `<meta name="sep-base">` 让脚本定位索引，关闭时这三样一律不出现 |
| 抓取与 sitemap | 原生 `hidden = true` 与旧写法 `[extra].hidden = true` 双读（不进分区列表／侧栏／sitemap，`[extra].hidden` 保留到 4.0）；`templates/sitemap.xml` 按与 `head.html` 相同判据排除 `[extra].stub`、`[extra].noindex`、`[extra].hidden` 的页面；隐藏页与 noindex／stub 页不送 Pagefind（无 `data-pagefind-body`，Pagefind 也认 `noindex` meta）；`sepctl smoke` 的 `path` 可直接指向 `sitemap.xml` 等文本产物。浏览器直接打开 `sitemap.xml` 时按 `static/sitemap.xsl` 渲染成表格（`<?xml-stylesheet?>` 只影响展示，爬虫读的仍是原始 XML；不想要就删那一行） |
| 配置 fail-fast | `base.html` 顶层对未知 `preset`、非法 `outline`、`csp_extra` 含双引号／换行直接 `throw`（构建失败并点名键名），不设逃生阀；见 `MIGRATION-3.2.md` |
| 侧栏分组折叠 | 当前页所在分组及祖先自动展开；`[extra] sidebar = "open"/"closed"` 控制其它分组；折叠状态记入 sessionStorage，同一标签页内翻页保持 |
| 侧栏数据 | `sidebar.<lang>.json` → `sidebar.json` 优先于 section 树：保留目录顺序、逐语言标题、外部链接与默认折叠；由构建器从类 `SUMMARY.md` 目录生成，缺失时行为不变。TOC JSON（`toc.<lang>.json`／`toc.doc.…`／`toc.catalog.…`）由 `sepctl site build` 主写到站点 `static/`（`load_data` 的搜索顺序是 static 优先于 content），同时双写一份到 `content/` 作过渡；两处分别靠 `ignored_static` 与 `ignored_content` 排除，两者都须带 `**/`——Zola 以完整路径匹配 glob |
| 代码块 | 每个 `<pre>` 追加复制按钮（`copy_code`，可逐页/分区关闭；围栏写 `copy=false` 时输出 `data-copy="false"`，脚本跳过该块）；语言标签读 `data-lang`、文件名条读 `data-name`（`name=mod.rs`），均需站点开 `[markdown.highlighting] data_attr_position = "pre"` 才挂在 `<pre>` 上 |
| 图片缩放 | medium-zoom 1.1.2（MIT）；链接图片与 `data-no-zoom` 不接管，`prefers-reduced-motion` 时不启用；`lightbox` 可逐页/分区关闭 |
| 资源完整性 | 本地 CSS/JS 输出 sha384 SRI（`integrity` 开关）；与 CSP、cachebust 并存 |
| 功能开关 | `math` / `lightbox` / `copy_code` / `breadcrumbs` 支持页面 → 父分区 → 站点三级覆盖；空串按未设置回落到默认，只有显式 `false` 才关闭；`pagefind` / `integrity` 为站点级 |
| 404 与首页标题 | 404 输出 `noindex, follow`，并在 `pagefind` 开启时给一条搜索入口（走错地址不必退回首页）；首页渲染视觉隐藏的 h1，保证每页恰好一个一级标题 |
| 顶部导航分组 | `[[extra.sep.site.nav]]`（或旧 `site.toml` 的 `[[nav]]`）带 `items` 即下拉（悬停展开、点击外部/Esc 收起）；<48rem 进导航屏（手风琴）；当前页高亮，子项命中时整组高亮 |
| 本地导航条 | <80rem 出现：左“目录”（<60rem 打开侧栏抽屉）、右“本页目录”下拉（原生 `<details>`），面板顶部即“回到顶部”；无大纲的页面直接给回到顶部链接 |
| 页内大纲 | `page.toc` 按 `[min, max]` 级过滤（默认 2–3）；右栏跟随滚动高亮，当前项滚入视野并带 `aria-current="location"` |
| 提示块 | Zola `[markdown] github_alerts = true` 解析 `> [!NOTE]` 等；主题给出与提示块容器等价的外观；标题文案为静态 CSS（`:lang(zh)` 中文，默认英文兜底，其它语言回退英文），不再输出内联 `<style>` |
| 正文组件 | `badge`、`image`、`figure` 三个 Tera 组件；图片宽高由 `get_image_metadata` 读取，深浅色双图各自取尺寸；`figure` 支持块形式 body 图注 |
| 响应式图片 | `image`／`figure` 支持 `widths={[480, 960, 1440]}` 与 `format="webp"`：逐档 `resize_image` 输出 `srcset`，WebP 另给 `<source>`（外层 `<picture>`）。**默认关闭**（不传 `widths` 即单图，行为与 3.1 一致）；超过原图宽度的档位自动跳过；SVG 与远端 URL 一律走单图——`resize_image` 对它们会**直接让构建失败**（实测）。多尺寸 × 大量图会显著拉长构建并放大磁盘，按需启用 |
| 外链图标 | 依赖 `[markdown] external_links_class = "external-link"`（Zola 官方选项）；纯 CSS `::after`＋mask 画图标 |
| 文末区 | 编辑此页、翻译项目最后更新、上一篇/下一篇（`page.lower`/`page.higher`），三项均可逐页关闭 |
| 被引用 | 文末「被以下条目引用」区块读 Zola 0.23 的 `page.backlinks`（空则不输出）；`backlinks` 取 `true`／`false`／`"auto"`（默认跟随预设），`backlinks_limit` 默认 50，超出显示「其余 N 条略」。SEP-CN 构建器把站内页面链接写成 `@/<staged>.md`（目标页不存在的锚点回退为原站内 URL，避免 `zola check` 锚点校验失败）；站点级导航/目录页（隐藏的 SUMMARY 与分类目录 `mu-lu-s.md`）不改写成 `@/`，不作为反链来源；只有 `@/` 链接计入反链 |
| 阅读时长与字数 | 标题下输出 `page.reading_time`（按语言语速）与 `page.word_count`（zh/ja 按字符数、其余按 unicode 词数），格式如“约 3 分钟 · 1200 字”/“3 min read · 1,200 words”；数字经 Zola 内置 `num_format` 加千分位（英文页显式 `locale="en"`，其余跟随站点默认语言）；`reading_time` 取 `true`／`false`／`"auto"`（默认跟随预设），文案 `reading_time`／`word_count` 用 `$NUMBER` 占位，英文 `word_count` 默认文案用可选 `$PLURAL` 占位（Tera `pluralize`：1 为单数） |
| Atom / RSS feed | 卷分区 `_index.md` 设 `generate_feeds = true` → 该卷 `/atom.xml` 与 `/rss.xml`，卷首页与卷内页的 head 输出两条 `<link rel="alternate">`（卷分区 feed 优先）；站点 `generate_feeds = true` → 全站 feed（`feed_limit` 限流）。`feed_filenames = ["atom.xml", "rss.xml"]` 同时产出两种格式（非默认语言的 `feed_filenames` 不继承顶层，须在 `[languages.xx]` 也写一次）。`templates/atom.xml` 与 `templates/rss.xml` 覆盖内置模板：作者优先读 `[extra].authors`（SEP-CN 构建器写法），回退顶层 `authors` 与 `config.author`（RSS 用 `<dc:creator>` 承载作者名，避免 RSS 2.0 `<author>` 要求邮箱的规范冲突）；link/id 用绝对 URL；条目用纯文本摘要（去标签截断 280 字；有 `<!-- more -->` 时用其 HTML 摘要）而非整页 HTML，控制 feed 体积 |
| 样式（Sass） | 样式源在 `sass/css/*.scss`（tokens/base/layout/components/a11y/print/fonts/littlefoot + `_mixins.scss` 断点与通用 mixin）；Zola 内置 grass 构建期以 `OutputStyle::Compressed` 输出 `public/css/*.css`，无 Node／npm 打包；`compile_sass` 只控制站点自身 `sass/`，主题 `sass/` 总会被 Zola 无条件编译；站点仍可用 `static/css/<同名>.css` 覆盖（Zola 最后复制 static，静态文件优先于编译产物） |
| sitemap 阈值预警 | `sepctl sitemap-budget [DIR] [--content content]` 统计内容条目数（解析 front matter 的 hidden/render/draft，与 Zola 拆分判据一致；无内容目录时退回 `sitemap.xml` 的 `<loc>`，注意主题模板会过滤 stub 导致低估）：≥24,000 报 warn、≥30,000 或出现 `sitemap1.xml`（Zola 拆分态）报 error；独立 gate（带 `--content content`）与 `sepctl site build --check` 都会跑 |
| 作者索引 | 单页 `/authors/`（对齐 SEP 上游 `authors.html`，不启 taxonomy、不建 per-author 页）：`templates/authors.html` 读构建器聚合的 `content/authors.json`（zh 词条 `extra.authors`＋`zh/ren-ming-biao.md` 归一/中文译名），按姓氏 A–Z 分节（26 节锚点齐全）、每作者列其词条；数据缺失时给空状态提示 |
| 搜索 | Pagefind 按需加载；`data-pagefind-body` 限定索引范围，语言按 `<html lang>` 自动分索引；结果列表 `aria-live="polite"`，↑↓ 选择、回车打开、Esc 关闭 |
| 深浅色 | `data-theme` 切换并记忆；演示站与站点共用令牌 |
| 原生多语言 | 依赖 Zola `[languages]`；侧栏/导航/搜索按当前语言取内容，缺译文的导航项与分区回退默认语言；`<html dir>` 由 `text_direction()` 输出，RTL 语言开箱可用 |
| 无障碍 | 跳过链接、导航屏 `role="dialog"`＋焦点陷阱、TOC `aria-current`、搜索 `aria-live`、宽表格 `tabindex` 可键盘横向滚动、`prefers-reduced-motion`、`forced-colors` 边框 |
| 结构化数据 | preset `sep-cn` 开启时，带 `[extra.version]` 或 `[extra].scholarly` 的页面输出 schema.org `ScholarlyArticle` 的 JSON-LD（headline/author/inLanguage/datePublished/dateModified/description），其余页面输出 `WebPage`；`<` 转义为 `\u003c` |
| 内置资源 | MathJax **4.1.3** `tex-svg.js`＋SRE（语音/盲文）＋自托管 `@mathjax/mathjax-newcm-font@4.1.3` 字形分片（`static/mathjax/fonts/`，`loader.paths.fonts` 指本地，零 CDN）、霞鹜文楷 GB／等宽 GB、Source Sans Pro（均为 unicode-range 子集）、littlefoot 全部在 `static/`，不依赖 CDN |
| 字体 | 简体中文正文与界面用霞鹜文楷 GB，代码等宽用霞鹜文楷等宽 GB；英文正文与界面用 SEP 同款 Source Sans Pro |

### 每开关体积

关掉某个开关能省下多少下载量，下表给的是**该开关控制的那几个文件**的体积（原始 / gzip）。
表由 `sepctl weights` 从模板里的 `{% raw %}{% if <开关>_enabled %}`{% endraw %} 结构与
`static/` 的实际文件读出来，手改会被 `theme-contract` 的 E17 判红；重生成用
`sepctl weights --update-docs`。

口径说明：只算**每个页面都会加载的脚本与样式**。MathJax 的 `tex-svg.js` 与字形分片由
`math.js` 在页面真有公式时才加载，不进这张表（它们的体积见 `budgets.toml` 的 `mathjax_mb`
与「内置资源」一行的说明）。

<!-- switch-weights:start -->
| 开关 | 控制的 JS（原始 / gzip，KB） | 控制的 CSS（原始 / gzip，KB） | 文件 |
| ---- | ---- | ---- | ---- |
| **基础**（不可关） | 40.4 / 16.4 | 189.7 / 55.9 | `js/a11y.js`、`js/catalog.js`、`js/footnotes.js`、`js/nav.js`、`js/theme-init.js`、`js/theme.js`、`js/toc.js`、`css/a11y.css`、`css/base.css`、`css/components.css`、`css/fonts.css`、`css/layout.css`、`css/littlefoot.css`、`css/print.css`、`css/tokens.css` |
| `math` | 8.9 / 4.0 | 0.0 / 0.0 | `js/math.js` |
| `lightbox` | 10.0 / 3.9 | 0.0 / 0.0 | `js/medium-zoom.min.js`、`js/zoom.js` |
| `copy_code` | 2.3 / 1.2 | 0.0 / 0.0 | `js/copy-code.js` |
| `pagefind` | 15.4 / 5.4 | 0.0 / 0.0 | `js/search.js` |

<!-- switch-weights:end -->

## 目录结构

```text
zola-sep/
├─ theme.toml                  # 主题元数据与 [extra.sep] 默认值
├─ zola.toml                   # 引擎配置 + [extra.sep] 主题选项 + [extra.sep.site] 站点身份
├─ templates/
│  ├─ base.html                # 有导航骨架；布局开关计算与扩展 block
│  ├─ base-bare.html           # 无导航骨架（404 等独立页）
│  ├─ index.html  page.html  section.html  authors.html  404.html  anchor-link.html  atom.xml  rss.xml
│  ├─ components/              # Tera 组件库
│  │  ├─ util.html             # rel_path / nav_label / nav_href / nav_active
│  │  ├─ nav.html              # menu_items / nav_bar / nav_screen
│  │  ├─ sidebar.html          # sidebar / sidebar_items
│  │  ├─ sidebar-data.html     # sidebar_data / sidebar_data_group / sidebar_data_items
│  │  ├─ setting.html          # setting：页面 → 父分区 → 站点三级解析
│  │  ├─ toc.html              # toc_items
│  │  ├─ content.html          # badge / image / figure
│  │  └─ error.html            # not_found
│  └─ partials/                # head/head-assets/scripts/header/local-nav/sidebar/toc/
│                              # entry-meta/doc-footer/footer/search
├─ sass/
│  └─ css/                     # SCSS 源（构建期由 Zola 内置 grass 压缩输出 public/css/）
│     ├─ {tokens,base,layout,components,a11y,print,fonts,littlefoot}.scss
│     └─ _mixins.scss          # 断点令牌与通用 mixin（partial，不单独编译）
├─ static/
│  ├─ js/{theme,a11y,nav,toc,search,math,footnotes,littlefoot,copy-code,zoom}.js
│  ├─ js/medium-zoom.min.js    # 图片缩放（medium-zoom 1.1.2，MIT）
│  ├─ fonts/                   # 霞鹜文楷 GB／等宽 GB、Source Sans Pro 子集 + OFL.txt
│  └─ mathjax/tex-svg.js
├─ contracts/hooks.md          # 主题内容钩子契约（构建器输出的类/属性）
├─ tools/Cargo.toml            # Rust 工具链 workspace（sepctl）
├─ .cargo/config.toml          # 仓库根 Cargo 配置：Windows LLVM 原生 linker / Brepro / CFG / Linux Full RELRO / CC·CXX·AR（ADR-0134）
├─ rust-toolchain.toml         # stable 滚动 + components + gnullvm target
├─ tools/sepctl/               # check-site/i18n/theme-contract/fixtures/snapshot/
│                              # audit/metrics/budgets/site-metrics/browser 等子命令
├─ tests/                      # 浏览器 allowlist、夹具与 vendor axe
├─ content/docs/               # 主题文档（随演示站构建与部署）
├─ content/                    # 演示站内容（安装主题时不复制）
├─ .github/workflows/          # CI（gates 双平台腿）、Pages 部署与发布
└─ zola.toml                   # 演示站引擎配置
```

## 安装

```sh
# 必须指定 -b main：省略会让子模块跟随远端默认 HEAD，更新后可能落在 detached HEAD
git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep
```

```toml
# zola.toml —— Zola 引擎配置与主题行为
theme = "zola-sep"          # 任意目录名均可；主题不依赖自己的目录名
default_language = "zh"

[markdown]
bottom_footnotes = true
lazy_async_image = true
insert_anchor_links = "right"
external_links_class = "external-link"   # 外链图标
github_alerts = true                     # 提示块

# 语法高亮：Zola 在产物根生成 giallo-light.css / giallo-dark.css；主题 head 引用它们。
[markdown.highlighting]
style = "class"
light_theme = "github-light-high-contrast"
dark_theme = "github-dark"

# 主题行为：下面是全部选项的写法；未写的键取 theme.toml 的默认值。
[extra.sep]
outline = [2, 3]        # false、数字、[min, max] 或 "deep"
sidebar = true
aside = true            # "left" 放到正文左侧
site_title = true
edit_link = true
last_updated = true
og_image = ""
sidebar_source = ""
csp = false
```

站点身份（品牌、导航、仓库、编辑入口、分享图）写在 `zola.toml` 的 `[extra.sep.site]`；
旧的根目录 `site.toml`（2.x）与 `sep-site.toml`（1.x）仍由 `load_data` 回退读取；
三者都没有时退到 `config.title` / `config.description`。

主题使用不需要 Node、npm 或 Bun：CSS 与 JS 都是原生静态文件，没有打包步骤，站点只需要
Zola 0.23.6。主题的校验与浏览器测试都在 `tools/sepctl`（Rust），只在维护主题或站点 CI 时运行。
Windows 上维护工具链使用 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw（clang 驱动 + lld），
不使用 MSVC 工具链，也不引入 GNU 工具；仓库根 `.cargo/config.toml` 已固定 linker、`/Brepro`、
`-C control-flow-guard` 与 Linux Full RELRO，`rust-toolchain.toml` 声明 stable 滚动通道。

搜索框在构建后读取 Pagefind 索引。在 `zola build` 之后运行 Pagefind 二进制即可：

```sh
pagefind --site public
```

**必须用 extended 构建（`pagefind_extended`）**：它带中日韩分词，标准版没有——中文站点
用标准版会"能索引、搜不到词"。extended 与标准版的命令名在发布资产里不同：

```sh
# 下载的资产名是 pagefind_extended，解压出的可执行文件也叫 pagefind_extended；
# 安装到 PATH 时可以重命名为 pagefind，之后的调用保持一致即可。
curl -fsSL -o pagefind_extended.tar.gz \
  https://github.com/Pagefind/pagefind/releases/download/v1.6.0/pagefind_extended-v1.6.0-x86_64-unknown-linux-musl.tar.gz
echo "20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07  pagefind_extended.tar.gz" | sha256sum -c -
tar -xzf pagefind_extended.tar.gz
install -m 0755 pagefind_extended /usr/local/bin/pagefind
pagefind --version        # 只打印版本号，不暴露构建风味（见下文校验方式）
```

Pagefind 是 Rust 程序，不依赖 Node 或 Python。两条获取路径都行：

- GitHub Releases 下 `pagefind_extended-*` 资产（**推荐**，可校验 sha256）；
- `cargo install pagefind --features extended --locked`（本仓本地验证用的就是这条）。

⚠ 两条路径都必须带 extended：`cargo install pagefind`（不带 `--features extended`）装的是
**标准版，不支持中日韩分词**，中文站点的搜索结果会缺词。

⚠ `pagefind --version` 只输出 `pagefind x.y.z`，**不暴露构建风味，不能用来判断是否 extended**
（extended 构建与标准版打印同一行）。所以"是不是 extended"只能靠两件事：

1. **安装层面**：下载资产名必须是 `pagefind_extended-…`，并用仓库内钉值校验 sha256；
   `sepctl vendor-pins --check` 会同时检查"资产名含 `pagefind_extended-`"与"两份
   workflow 的钉值一致"，任一被改成标准版都会红。
2. **行为层面（人工验收，升级版本时做一次）**：在中文站点上生成索引，解压一个 zh 分片
   看里面是不是**分词后**的中文词：

```sh
pagefind --site public
f=$(ls public/pagefind/fragment/zh_*.pf_fragment | head -1)
python3 -c "import gzip,sys,re; t=gzip.decompress(open(sys.argv[1],'rb').read()).decode('utf-8','replace'); print(re.findall(r'[\u4e00-\u9fff]{2,}', t)[:8])" "$f"
# 期望输出形如：['资料', '展示', '默认', '折叠', '展开', '记忆', '分组', '参考资料一']
# 若为空或只有 ASCII，说明装的是标准版（不支持中日韩分词）。
```

这条只做人工验收、**不进 CI**：分片的内容格式属 Pagefind 内部实现，拿它做门禁会在
Pagefind 升级时碎掉，而碎掉的守卫比没有守卫更糟（会训练人忽略红色）。

本仓的 CI 走第一条，并把安装收进 `.github/actions/install-pagefind/action.yml`
（下载 → sha256 校验 → 解压 → 安装 → 断言版本与钉值一致）；版本与钉值只写在两份
workflow 的 `env:` 里，由 `sepctl vendor-pins --check` 守着不许漂移。

## 站点身份（[extra.sep.site]，兼容 site.toml）

品牌、导航、仓库、编辑入口与分享图属于站点身份，不写进主题。规范位置是 `zola.toml`
的 `[extra.sep.site]` 表；旧站点可继续把同名键放在根目录 `site.toml`。
文件按键分组：单值键在前，本地化表其次，导航数组最后；未写的可选键取主题内置缺省。
本地化字段写成表，导航标签写 `labels`：

```toml
github = "https://github.com/taophilosophy/SEP-CN"
license = "CC BY-NC-SA 4.0"
license_url = "https://creativecommons.org/licenses/by-nc-sa/4.0/"
author = "斯坦福哲学百科全书简体中文翻译项目"
logo = "logo.svg"
logo_dark = "logo-dark.svg"
logo_alt = "斯坦福哲学百科全书"
og_image = "og-cover.png"
edit_base = "https://github.com/taophilosophy/SEP-CN/edit/main/"
favicon = "favicon.ico"
icon_svg = "logo.svg"
apple_touch_icon = "apple-touch-icon.png"
manifest = "site.webmanifest"
theme_color = { light = "#ffffff", dark = "#18181b" }

[brand]
zh = "斯坦福哲学百科全书"
en = "Stanford Encyclopedia of Philosophy"

[tagline]
zh = "斯坦福哲学百科全书简体中文翻译项目"
en = "English source text mirrored for the SEP-CN translation project"

[description]
zh = "……"
en = "……"

[[nav]]
key = "nav_home"
path = "@/_index.md"
labels = { zh = "首页", en = "Home" }

[[nav]]
key = "nav_catalog"
url = "/mu-lu-s/"
langs = ["zh"]
labels = { zh = "分类目录" }
```

| 键 | 说明 |
| ---- | ---- |
| `brand` / `tagline` / `description` | 本地化表 `{ zh = "…", en = "…" }`；缺当前语言回退 `default_language`，再缺回退 `config` |
| `github` / `license` / `license_url` / `logo` / `logo_dark` / `logo_alt` / `og_image` / `edit_base` / `author` | 站点级单值；`logo` 与 `logo_dark` 同时存在时按明暗主题切换；`logo`／`og_image` 是 `static/` 内路径或绝对 URL；`logo_alt` 是 logo 图的 alt 文本（缺省为空）；`license` 显示在页脚，同时给出 `license_url` 时 head 输出 `<link rel="license">`；`author` 写入 `<meta name="author">`（缺省回退 `config.author`） |
| `favicon` / `icon_svg` / `apple_touch_icon` / `manifest` / `theme_color` | 可选站点图标组：分别输出 `<link rel="icon">`／`<link rel="icon" type="image/svg+xml">`／`<link rel="apple-touch-icon">`／`<link rel="manifest">`／`<meta name="theme-color">`；`theme_color` 可写单值或 `{ light, dark }`（按 `prefers-color-scheme` 输出两条）；缺省不输出任何标签 |
| `language_labels` | 可选表：语言码 → 该语言自称（如 `zh = "简体中文"`）；缺省回退 i18n 的 `lang_<code>`，再缺回退语言码本身 |
| `[[nav]]` | `labels`（本地化表）、`key`（翻译键兜底）或 `text`；`path`（`@/` 页）或 `url`；`langs` 限定语言；`items` 下拉分组（可嵌套、可给子项 `target` / `active_match`） |
| `[build]` | 站点构建器显示文案（`summary_title`、`home_fallback_title`、`supplement_suffix`、`date_formats`、`reference_note_marker`）；主题不消费，供站点构建器 `--site` 读取 |

`[[nav]]` 每项至少要有 `path` 或 `url`；找不到页面且没有回退时该项不渲染。

## i18n 契约

主题默认词典在 `theme.toml` 的 `[extra.sep.i18n_defaults.zh]` 与 `[extra.sep.i18n_defaults.en]`；
预设专属文案在 `[extra.sep.preset_i18n_defaults.<preset>.{zh,en}]`，只在 `[extra.sep].preset`
非空时加载。3.2 之前这两层是 `static/sep-i18n/**/*.toml`，会被 Zola 当作主题 static 无条件
发布到下游站点根的 `/sep-i18n/*.toml`，故迁入主题配置；模板文档缺失时回退到
`templates/partials/i18n-defaults.html` 的内嵌副本。
站点在根目录 `i18n/<lang>.toml` **只写需要改的键**即可，不用整份复制。

合并顺序（低 → 高，每种语言内）：

1. `theme.toml` 的 `[extra.sep.i18n_defaults.<lang>]`（主题核心词典）
2. `[extra.sep.preset_i18n_defaults.<preset>.<lang>]`（预设词典，`preset` 非空时）
3. 站点旧 `sep-i18n/<lang>.toml`／`static/sep-i18n/<lang>.toml`（1.x 兼容）
4. 站点旧 `sep-i18n/presets/<preset>/<lang>.toml`（1.x 兼容）
5. 站点 `i18n/<lang>.toml`
6. 站点 `i18n/presets/<preset>/<lang>.toml`
7. `[extra.sep.i18n.<lang>]`
8. **Zola 官方 `[translations]`（默认语言）与 `[languages.<lang>.translations]`（最高优先覆盖层）**

语言链固定为 `en → default_language → 语言主标签 → 完整语言码`，按此顺序逐层合并。
第 8 层按 Zola 配置语义取值：顶层 `[translations]` 只作用于默认语言，各语言取自己的
`[languages.<code>.translations]`。注意 Zola 0.23.6 不允许默认语言同时写顶层 `[translations]`
与 `[languages.<default>.translations]`（构建会报 `specified twice`）；模板层同时读取两者仅作防御性合并。
模板仍消费本 helper 合并后的词典，不裸调 `trans()`——Zola 的 `trans()` 缺键直接报错、无回退，
主题也无法通过 `theme.toml` 随包携带默认译文（Zola 只合并 `[extra]`）。
`anchor-link.html` 的上下文没有 `config`，但它从站点根 `zola.toml`（缺失时回退 `config.toml`）
读到同一份 `[extra.sep]` 与 `[translations]`／`[languages.*.translations]`。

约束：与主题词典同名的文案值（含官方 `[translations]` 层）不得含双引号、反斜杠或换行（沿用旧
CSS 注入防线；模板输出由 Tera 转义）；官方层中不属于主题词典的键允许存在（Zola 官方层是通用
翻译表，站点自有模板可用），`sepctl i18n` 只报 warn 不阻断。`sepctl i18n` 会校验主题词典的
键集完整性、值约束与官方层类型（`translations` 必须是表），并同时支持 `zola.toml` 与 `config.toml` 回退。
提示块标题已改静态 CSS（`components.css` 的 `:lang(zh)` 与默认英文），不再读取 i18n 词典的
`alert_*` 键（3.2 移除）。

## 配置

写法与 `zola-vitepress-theme` 一致：主题把全部行为选项的默认值托管在 `theme.toml` 的
`[extra.sep]`，Zola 会把主题的 `[extra]` 与站点 `zola.toml` 的 `[extra]` 递归合并，
站点只写要改的键即可。演示站的 `zola.toml` 按同一写法列出全部选项，可直接对照；
把 `templates/` 复制进站点时 `theme.toml` 不参与合并，模板内置回退取同一组默认值。

| 键 | 类型 | 默认值 | 说明 |
| ---- | ---- | ------ | ---- |
| `[extra.sep].preset` | 字符串 | `""` | `""` 纯通用文档主题；`"sep-cn"` 启用 SEP 词条语义（作者/版次/JSON-LD）；非空时须在 `theme.toml` 有 `[extra.sep.preset_i18n_defaults.<preset>.{zh,en}]` 词典（E15） |
| `[extra.sep].site` | 表 | `{}` | 站点身份（brand、nav、github、license、analytics、[build] 等）；新站点写在 zola.toml，旧 site.toml/sep-site.toml 仍兼容回退 |
| `[extra.sep].nav_mode` | 字符串 | `"auto"` | 侧栏数据源：`auto`（有目录数据用数据，否则 section 树）／`data`／`section` |
| `[extra.sep].toc_per_doc` | 布尔 | `true` | 优先按顶层目录读 `toc.doc.<doc_key>[.<lang>].json`；`false` 只用全站文件 |
| `[extra.sep].doc_key_pattern` | 字符串 | `^[A-Za-z0-9][A-Za-z0-9_-]*$` | 顶层目录名推导 `doc_key` 的正则；需要中文等非 ASCII 目录名时改为 `^[^/]+$` |
| `[extra.sep].toc_skip_key` | 字符串 | `"summary"` | 侧栏序言组在该 `current_key` 页面跳过（`""` 关闭跳过） |
| `[extra.sep].breadcrumbs` | 布尔 | `true` | 面包屑（由 `page.ancestors` 生成）；逐页 `[extra].breadcrumbs = false` 关闭 |
| `[extra.sep].catalog_switch` | 布尔 | `true` | 侧栏存在第二套目录数据（`toc.catalog.<doc_key>`）时显示"原版/分类"切换按钮 |
| `[extra.sep].footer_meta` | 布尔 | `true` | 页脚附加信息（GitHub／问题反馈／许可）；`false` 只留 tagline |
| `[extra.sep].backlinks` | 布尔/字符串 | `"auto"` | 文末「被以下条目引用」区块（Zola 0.23 的 `page.backlinks`，空则不输出）；`true` 开、`false` 关、`"auto"` 跟随预设（`sep-cn` 开、通用站关） |
| `[extra.sep].backlinks_limit` | 整数 | `50` | 被引用列表最多列几条；超出部分只显示「其余 N 条略」（i18n 键 `backlinks_more`） |
| `[extra.sep].reading_time` | 布尔/字符串 | `"auto"` | 标题下阅读时长与字数（`page.reading_time` + `page.word_count`，数字千分位格式化；i18n 键 `reading_time`／`word_count`，`$NUMBER` 与英文可选 `$PLURAL` 占位）；`"auto"` 跟随预设 |
| `[extra.sep].outline` | 布尔/整数/数组/字符串 | `[2, 3]` | 页内大纲级别：`false`、数字、`[min, max]` 或 `"deep"`；逐页 `[extra].outline` 优先 |
| `[extra.sep].sidebar` | 布尔 | `true` | 全站关闭左栏目录；逐页 `[extra].sidebar = false` 关闭单页 |
| `[extra.sep].aside` | 布尔/字符串 | `true` | 右栏页内大纲；`"left"` 放到正文左侧，`false` 关闭 |
| `[extra.sep].site_title` | 布尔 | `true` | `false` 只显示 logo，不显示品牌文字 |
| `[extra.sep].edit_link` | 布尔 | `true` | 编辑此页链接；逐页 `[extra].edit_link = false` 关闭 |
| `[extra.sep].last_updated` | 布尔 | `true` | 更新时间；逐页 `[extra].last_updated = false` 关闭 |
| `[extra.sep].og_image` | 字符串 | `""` | 页面级分享图缺省值；优先页面 `[extra].image`，其次 `site.toml` 的 `og_image` |
| `[extra.sep].sidebar_source` | 字符串 | `""` | 侧栏全树片段目录前缀（如 `"nav"`，取 `/nav/<lang>.html`）；留空回退同语言首页；只允许 `[A-Za-z0-9_-]` 相对路径（E14） |
| `[extra.sep].csp` | 布尔 | `false` | `true` 在 `<head>` 最前输出 meta CSP；GitHub Pages 不能设响应头，meta 不支持 `frame-ancestors` |
| `[extra.sep].sitemap_stylesheet` | 布尔 | `true` | `sitemap.xml` 输出 `<?xml-stylesheet?>` 指向站点 `static/sitemap.xsl`；`false` 关闭且无需覆盖模板 |
| `[extra.sep].allowed_schemes` | 字符串 | `"https?,mailto,tel"` | 导航/TOC 链接允许的 scheme 正则片段（逗号分隔）；token 只允许 `http`／`https`／`https?`／`mailto`／`tel`（`theme-contract` E12 校验） |
| `[extra.sep].search_result_limit` | 整数 | `20` | 搜索页最多展示的结果数 |
| `[extra.sep].search_max_pages` | 整数 | `10` | 单次查询最多向 Pagefind 取多少页数据 |
| `[extra.sep].csp_extra` | 字符串 | `""` | 追加到 meta CSP content 末尾的指令（可信站点配置）；不得含双引号、反斜杠或控制字符（E13） |
| `[extra.sep].math` | 布尔 | `false` | 数学：`math.js` 检测到 `.sep-math` 或 `$...$` 后才加载 MathJax；页面/分区可覆盖 |
| `[extra.sep].lightbox` | 布尔 | `true` | 图片缩放（medium-zoom）；链接图片与 `data-no-zoom` 不接管；页面/分区可覆盖 |
| `[extra.sep].copy_code` | 布尔 | `true` | 代码块复制按钮；页面/分区可覆盖 |
| `[extra.sep].integrity` | 布尔 | `true` | 本地 CSS/JS 的 SRI（sha384）；CDN 或反代改写资源时设为 `false` |
| `[extra.sep].pagefind` | 布尔 | `false` | 未生成 Pagefind 索引的站点设为 `false`，不渲染搜索框与搜索脚本 |
| `[extra.sep].i18n.<lang>` | 表 | — | 词典之上的最高优先文案层；键必须是词典已知键（`sepctl i18n` 校验） |
| `[languages.<code>].title/description` | 字符串 | — | 每语言站点名与描述；**不要再设顶层 `title`**，否则与默认语言冲突 |
| `i18n/<code>.toml` | 文件 | — | 站点差量覆盖；不用整份复制，缺键自动取主题词典 |
| `[translations]`／`[languages.<code>.translations]` | 表 | — | Zola 官方翻译层（可选）：默认语言写顶层，其余写各自语言段；作为最高优先覆盖层合并。主题只消费词典已知键（同名键值不得含引号/反斜杠/换行，`sepctl i18n` 校验；未知键仅 warn）；默认语言不要同时写顶层与语言段（Zola 会报重复定义） |

主题自带翻译键见 `theme.toml` 的 `[extra.sep.i18n_defaults.zh]`（与 `en` 同键集）。
新增语言时在该表加一份 `<code>` 子表并整份翻译（主题层必须完整；站点层可只写差量）。

### 与 zola-vitepress-theme 写法的对照

采纳的写法：

- 默认值集中在 `theme.toml`，站点只写覆盖；演示站列出全部选项（上游 `configuration.md` 的契约）。
- 主题元数据、`[author]`、`min_version` 与分节注释的组织方式。
- 站点身份文件按键分组：单值在前，本地化表其次，导航数组最后（对应上游 `presets/*.json`）。

保留的差异（均为有意设计）：

- 命名空间用 `[extra.sep]` 而不是裸 `[extra]`：Zola 官方文档建议主题的 `extra` 使用前缀或嵌套，
  避免与站点自有键冲突；上游用裸 `[extra]` 是因为它的键集就是主题契约。
- 界面文案用主题配置里的 `i18n_defaults` 词典表而不是 `[extra.i18n.<lang>]`：词典支持主题默认、
  预设与站点多层差量合并，且 `anchor-link.html` 的上下文没有 `config`，只有 `load_data`
  读到的 `zola.toml` 与内嵌回退能提供默认词典；上游的 `[extra.i18n.*]` 依赖 `config`，
  标题锚点文案只能写死。
- 站点身份 2.2 起推荐并入 `zola.toml` 的 `[extra.sep.site]`（一份配置即可部署）；旧的独立
  `site.toml`/`sep-site.toml` 继续兼容读取，文件缺失时主题可回退 `config.title` / `config.description`。
- 已引入上游的 `math` / `lightbox` / `copy_code` / `integrity` / `pagefind` 开关，语义按本地实现：
  数学仍由 `math.js` 运行期检测后按需加载，`math` 只控制是否允许加载；`pagefind` 控制搜索
  界面与脚本是否渲染；`integrity` 只覆盖静态资源（动态加载的 MathJax 无法带 SRI）。

## 侧栏数据（sidebar.json）

侧栏来源优先级：`sidebar.<lang>.json` → `sidebar.json` → `[extra.sep].sidebar_source` 片段 →
同语言首页的 section 树。数据文件放站点根（或任一 `load_data` 搜索路径），由构建器从
`SUMMARY.md` 一类目录生成；没有数据文件时主题行为不变。

```json
{
  "groups": [
    { "title": "目录", "items": [
      { "title": "首页", "path": "@/_index.md", "key": "_index" },
      { "title": "分区", "path": "@/demo/_index.md", "key": "demo", "children": [
        { "title": "示例", "path": "@/demo/page.md", "titles": { "en": "Example" } },
        { "title": "外部", "href": "https://example.com/" }
      ] }
    ] }
  ]
}
```

字段：`title` / `titles`（逐语言）、`path`（`@/` 站内页）或 `href`（外链）、`key`
（当前页匹配，缺省由 `path` 推导）、`collapsed`（非活跃分组默认折叠）、`children`。
当前页所在分组与祖先展开，其余分组只给分区链接；首页展开全树；
`javascript:/data:/vbscript:/file:` 的 `href` 不渲染。

## 分析（Google Analytics 4）

默认关闭，未配置时不向 Google 发任何请求。在 `zola.toml` 的 `[extra.sep.site]`（或旧 `site.toml`）增加：

```toml
[extra.sep.site.analytics]
service = "google"          # 省略时按 google 处理
id = "G-XXXXXXXXXX"         # 只接受 GA4 的 G- 前缀格式
respect_dnt = true          # 可选：尊重 Do Not Track / Global Privacy Control
send_page_view = true       # 可选：false 关闭自动 page_view
```

也兼容 Zola 生态常见的 `zola.toml` `[extra.analytics]`（`service` / `id`）；`site.toml` 优先。
主题输出 `meta[name="sep-analytics"]` 与自托管 `static/js/analytics.js`，**不输出内联脚本**；
`analytics.js` 读取该 meta 后加载官方 gtag.js（`preconnect` + `async` + `gtag("config", id)`）。
ID 格式不合法时整段不输出，未配置时不向 Google 发任何请求。
`respect_dnt = true` 时 `analytics.js` 先检查 DNT / GPC，命中则不加载 gtag，也不发 `preconnect`。
启用后浏览器会向 `googletagmanager.com` 发请求；是否合规（隐私政策、同意管理、地区法律）由站点自行负责。
`respect_dnt` 只是“不追踪”信号，不构成用户同意；在 ePrivacy / GDPR 法域建议先接入同意管理（CMP），
用户同意后再启用本配置（或在站点模板里用 `head_extra` 做延迟加载）。
404 页（`base-bare.html`）不加载分析脚本。同时启用主题 CSP（`[extra.sep].csp = true`）时，
`csp.html` 会按同一份 analytics 配置自动在 `script-src` / `connect-src` / `img-src` 追加
`https://www.googletagmanager.com` 与 `*.google-analytics.com` / `*.analytics.google.com`；
GA 由自托管脚本加载，没有内联脚本，因此 CSP 不需要 `'unsafe-inline'` 或内联哈希。
CSP 由主题在 `<head>` 最前输出；`head_start` 仍可用于其它前置 meta。
本地 `zola serve`（`config.mode == "serve"`）**不输出** meta CSP：Zola 热重载会注入内联
`<script>` 并连 WebSocket，与 `script-src 'self'`／`connect-src 'self'` 冲突；浏览器级测试以
构建产物为准（`sepctl browser --build`）。

## 页面开关（页面级 front matter）

写在页面的 `[extra]` 里；键名随 Zola 用 snake_case。不写则取主题配置或内置默认。

| 键 | 取值 | 说明 |
| ---- | ---- | ---- |
| `layout` | `"doc"`（默认）／`"page"`／`"wide"` | `page`：无侧栏、无右栏、无文末区；`wide`：无侧栏、无右栏、无页内大纲，正文列与首页同宽（≥48rem 为 80vw） |
| `navbar` | `false` | 隐藏顶栏与本地导航条 |
| `sidebar` | `false` | 隐藏侧栏 |
| `aside` | `true`／`false`／`"left"` | 右栏（或左栏）大纲 |
| `outline` | `false`／`2`／`[2, 4]`／`"deep"` | 大纲级别 |
| `prev` / `next` | `false`／字符串／`{ text, link, target }` | 上/下一篇：隐藏、只换文案、整个自定义 |
| `edit_link` | `false` | 隐藏“编辑此页” |
| `last_updated` | `false` | 隐藏更新时间 |
| `page_class` | 字符串 | 追加到 `<body>` 的类名 |
| `image` | URL 或 `static/` 路径 | 本页分享卡片图 |
| `hidden` | `true` | 隐藏页：仍渲染可达，但不进分区列表／侧栏／sitemap，且 `noindex`；旧写法 `[extra].hidden` 等价（保留到 4.0） |
| `noindex` | `true` | 不进 sitemap 与 Pagefind，`noindex, follow`；仍留在分区列表／侧栏（可访问可导航） |

分区可在 `_index.md` 的 `[extra]` 用 `sidebar = "open"` / `"closed"` 控制该分组在侧栏里的默认展开/折叠。
原生 `hidden = true` 可写在页面或分区的 front matter（不是 `[extra]`）；分区 hidden 时其子页同样视为隐藏。

## 正文约定与组件

- 题名由题区统一渲染，正文**不要写一级标题**（一级标题留给分区内的大结构，如分类目录的分区标题）。
- 提示块用 Zola 原生的 GitHub alerts：`> [!NOTE]`、`> [!TIP]`、`> [!IMPORTANT]`、
  `> [!WARNING]`、`> [!CAUTION]`；`::: details` 用原生 `<details><summary>`。
  主题不解析 `:::` 语法（那需要预处理器，Zola 没有对应机制）。
- 组件（内容启用 Tera 模板时可用；`skip_content_templating` 的正文不可用）：

```markdown
行内徽标：{% raw %}{{<badge text="新" type="tip" />}}{% endraw %}（type：note/tip/important/warning/caution/danger/info）

{% raw %}{{<figure src="assets/pic.png" alt="说明" caption="图注写入 figcaption" />}}{% endraw %}

{% raw %}{{<image src="assets/light.png" alt="说明" dark="assets/dark.png" light="assets/light.png" />}}{% endraw %}

大图启用响应式（多尺寸＋WebP；数组参数必须用 {…} 表达式语法）：
{% raw %}{{<figure src="assets/pic.png" alt="说明" caption="图注" widths={[480, 960, 1440]} format="webp" />}}{% endraw %}
```

- 正文外链由站点配置的 `external_links_class` 自动加类名并显示图标。
- 代码块围栏（Zola 原生属性，主题只加样式）：
  ````markdown
  ```rust,name=mod.rs          # 文件名条（data-name）
  ```rust,copy=false           # 不显示复制按钮（data-copy="false"）
  ```rust,linenos,hl_lines=2   # 行号与高亮行
  ```
  ````
  语言标签与文件名条依赖站点在 `[markdown.highlighting]` 设 `data_attr_position = "pre"`
  （演示站 `zola.toml` 已设）；未设时属性落在 `<code>` 上，复制按钮仍按块工作，但标签不显示。
- **行号与高亮行**（`linenos`／`linenostart`／`hl_lines`，specs/086 T-36）：

  Zola 0.23.6 的 giallo 在 `linenos` 时**已原生输出行号**——每行是
  `<span class="giallo-l"><span aria-hidden="true" class="giallo-ln"> 98</span>…</span>`，
  且**自带前导空格补齐宽度**（实测 `linenostart=98` 输出 `" 98"`／`" 99"`／`"100"`，右缘对齐）。
  主题侧不重造行号，只补三件事：`user-select: none`（复制代码时行号不跟着进剪贴板）、
  右侧一道 hairline（行号与代码之间有可见的界）、行号颜色取 `--sep-text-muted`（与正文次要文字同色）。
  行号由 giallo 标了 `aria-hidden="true"`，读屏不念。

  两条使用注意：

  1. **行号随行横向滚动**：行号是行内元素，长行横向滚动时它随行一起滚出视野（不是固定在左侧）。
     需要"行号固定"的阅读体验应把该块放进 `<div>` 里自行改造，主题不做这件事。
  2. **`hl_lines` 的行号与 `linenostart` 无关**：`hl_lines=3` 指的是**块内第 3 行**，
     在 `linenostart=98` 的块里高亮的显示行号是 100（实测）。改这两项时按"块内序号"数。
- 组件属性：`image`/`figure` 支持少量透传属性（`fetchpriority`、`sizes`、`role`、`aria-label` 等）；
  `zoom={false}` 退出图片缩放（输出 `data-no-zoom`）；
  `figure` 的块形式 body 会作为 HTML 图注输出，调用方需确保内容可信。
- **组件的 markdown-safe 约束**（调用方须知，非主题缺陷）：

  组件调用**先于 Markdown 求值**：`{% raw %}{{<figure … />}}{% endraw %}` 的输出会作为正文的一部分交给
  CommonMark 解析，而不是像普通 shortcode 那样在渲染后才拼进 HTML。由此有两条实测结论
  （specs/086 T-30，夹具 F27）：

  1. **行首缩进 ≤3 空格安全，4 空格起行会变代码块**。实测这些写法都正常渲染：
     多行参数调用（参数行缩进不影响）、调用行首缩进 2 空格、列表项内 4 空格续行
     （那是列表续行的合法缩进，输出留在 `<li>` 里）、句中行内调用。真正会坏的是
     把调用放在**顶格的 4 空格缩进块**里——那等于自己写了一个缩进代码块。
  2. **围栏代码块里的组件调用照样求值**。实测 ```` ```markdown ```` 里写
     `{% raw %}{{<badge … />}}{% endraw %}`，页面上显示的是**求值后**的 `<span class="sep-badge">` 源码，
     而不是调用语法本身。要展示调用语法，必须用 `{% raw %}…{% endraw %}` 包住
     （本文档的示例就是这么写的）。

  对主题二次开发者的要求是另一半：**组件自身输出的第一行不得是空行，也不得带 4 空格
  缩进**——否则组件会在调用处凭空造出一个代码块。本主题的组件都用
  `{% raw %}{%- … -%}{% endraw %}` 掐掉了这些空白，新增组件时照此处理。

## 覆盖与扩展

内容构建器与主题之间的 DOM 钩子（数学公式隔离、文献标记、`data-pagefind-body`、TOC 分组 key 本地化）见 [contracts/hooks.md](https://github.com/taophilosophy/zola-sep/blob/main/contracts/hooks.md)。

Zola 按站点 `templates/` → 主题 `templates/` 的顺序解析，站点同名文件即可覆盖。
优先用 `base.html` 提供的 block，而不是复制整份骨架。下面的清单由
`sepctl theme-contract` 从模板生成（手改会让 E16 判红；重新生成用
`sepctl theme-contract --update-extension-contract`）：

<!-- extension-contract:start -->
{% raw %}
**block**（子模板可用 `{{ super() }}` 保留父内容）：

| block | 定义位置 |
| ---- | ---- |
| `body_end` | `base.html` |
| `content` | `404.html`、`authors.html`、`base-bare.html`、`base.html`、`index.html`、`page.html`、`section.html` |
| `content_after` | `base.html` |
| `content_before` | `base.html` |
| `head_extra` | `404.html`、`base-bare.html`、`base.html` |
| `head_start` | `base-bare.html`、`base.html` |
| `scripts` | `base-bare.html`、`base.html` |
| `title` | `404.html`、`base-bare.html` |
| `toc` | `base.html` |

**component**（Tera 2 组件，模板内以组件调用语法 `{{< … />}}` 使用）：

| 组件 | 定义位置 |
| ---- | ---- |
| `badge` | `components/content.html` |
| `figure` | `components/content.html` |
| `image` | `components/content.html` |
| `sep.default` | `partials/sep-defaults.html` |
| `sep.href` | `components/util.html` |
| `sep.menu_items` | `components/nav.html` |
| `sep.merge_maps` | `partials/i18n-merge-maps.html` |
| `sep.nav_active` | `components/util.html` |
| `sep.nav_bar` | `components/nav.html` |
| `sep.nav_href` | `components/util.html` |
| `sep.nav_label` | `components/util.html` |
| `sep.nav_screen` | `components/nav.html` |
| `sep.not_found` | `components/error.html` |
| `sep.rel_path` | `components/util.html` |
| `sep.setting` | `components/setting.html` |
| `sep.sidebar` | `components/sidebar.html` |
| `sep.sidebar_data` | `components/sidebar-data.html` |
| `sep.sidebar_data_group` | `components/sidebar-data.html` |
| `sep.sidebar_data_has` | `components/sidebar-data.html` |
| `sep.sidebar_data_items` | `components/sidebar-data.html` |
| `sep.sidebar_href` | `components/sidebar-data.html` |
| `sep.sidebar_items` | `components/sidebar.html` |
| `toc_items` | `components/toc.html` |
{% endraw %}

<!-- extension-contract:end -->

子模板覆盖时可用 `{% raw %}{{ super() }}{% endraw %}` 保留父内容。改主题样式改 `sass/css/*.scss`
（`_mixins.scss` 是断点/mixin 抽象）；站点级覆盖优先在站点加 `static/css/site.css`
并在覆盖后的 `templates/partials/head.html` 里引入，不要直接改主题子模块。

## 已知取舍

- 不解析 `:::` 容器语法（改用 GitHub alerts 与原生 `<details>`，见上）。
- 没有隐式的“图片下一行 `*说明*`”图注语法（用 `figure` 组件或原生 `<img>`＋`<figcaption>`）。
- 结构化数据用 JSON-LD：Zola 0.23.6 提供 `json_encode`，逐字段输出并把 `<` 写成
  `\u003c`，避免 `</script>` 提前闭合。
- 搜索的 `Ctrl+P` / `Ctrl+N` 选择只在 Mac 上生效（与旧站相同）；↑↓ 在所有平台可用。
- 不做 SPA 路由与预取（Zola 是多页应用）。
- 侧栏只内联“当前分组”的子项（旧站 2026-10-30 裁定沿用）：大站每页不必背整本目录；
  其它分组为指向分区页的链接。顺序与逐语言标题由 `sidebar.json` 提供（见上），
  需要默认折叠的分组可在数据里写 `collapsed: true`，或在分区 `_index.md` 写 `[extra] sidebar = "closed"`。
- 提示块标题为静态 CSS 文案（`components.css`：`:lang(zh)` 中文，默认英文兜底）；
  `math = false` 时 CSP 的 `style-src` 只有 `'self'`，`math = true` 才带 `'unsafe-inline'`。

### Zola 内置能力取舍（2027-01-01 审计）

| 内置能力 | 状态 | 理由 |
| ---- | ---- | ---- |
| Sass（`compile_sass`） | 启用 | 样式源迁到 `sass/css/*.scss`，构建期由 Zola 内置 grass 以压缩模式输出 `public/css/`；无 Node／npm 打包 |
| Atom / RSS（`generate_feeds`、`feed_filenames`） | 启用 | 主题覆盖 `atom.xml` 与 `rss.xml`（摘要版，不输出全文）；演示站与生产站都开；演示正文补 `date` 让 feed 有真实条目 |
| Zola 官方 `[translations]` / `trans()` | 接收配置层，不裸调 `trans()` | 保留自建分层词典（默认值／预设／回退链），官方翻译表作 L4 最高优先覆盖层；`trans()` 缺键直接报错、无回退，主题也无法随包携带默认译文 |
| 内置搜索索引（`build_search_index`／`[search]`／`in_search_index`） | 关闭 | 官方预编译二进制无中文分词；Pagefind extended 已覆盖 CJK 分词、按语言分索引与按需加载 |
| Taxonomies（`taxonomies`／`taxonomy_root`／分类模板／`get_taxonomy*`） | 不启用 | 内容无分类数据；作者索引保持 SEP 上游单页 `authors.html`，不生成 per-author 页 |
| 分页（`paginate_by`／`paginator`） | 不启用 | 阅读站靠目录／侧栏／上下一篇导航；分页拆 URL 并需 sitemap 排除 |
| `smart_punctuation` | 关闭 | 生产 SEP-CN 暂存内容（非本仓演示内容）约 122 万 ASCII 双引号、700 处省略号/破折号；开启属全站排印迁移，需独立对比、快照、视觉、预算与 roundtrip 回归 |
| `render_emoji`／`definition_list` | 关闭 | 内容未使用，无收益 |
| `external_links_target_blank`／`no_follow`／`no_referrer` | 关闭 | 同页打开 + 外链图标 + 默认 `rel="external"`；符合可访问性与学术引用语义 |
| `extra_grammars`／`extra_themes` | 空 | Giallo 内置语言覆盖（`error_on_missing_language = true` 已开）；配色固定双主题 |
| 内置外链检查 | CI 不跑 | `zola check --skip-external-links`；外链由 SEP-CN 的 lychee 月任务负责 |
| `load_data` 远程读取、`now()`、`get_env()`、`get_random` | 不用 | 保持可复现构建与供应链边界 |
| 资源共置（asset colocation） | 不用 | 图片集中在 `static/`；`@/` 仅用于内容内部链接（并用于计算反链） |
| 未用 front matter 与函数/滤镜/CLI | 不用 | `draft`、`render=false`、`redirect_to`、`transparent`、`page_template`、`slug`、分区 `insert_anchor_links`、`in_search_index`、`get_taxonomy*`、`before`/`after`、`--drafts`/`--output-dir`/`--force` 等按 2027-01-01 审计逐条确认无场景，需要时再启用 |
| shortcodes | 不存在 | Zola 0.23.0 已移除，由 Tera components 替代；archive 页也非 Zola 内置 |

## 从旧版本迁移：0.23 常见错

下面八类是真机普查的失败原因（32 款画廊主题在 0.23.6 上逐款构建，14 款失败，见
specs/086 §10.2）。它们的共同点是**报错信息不指向真原因**，所以按"症状 → 真因 → 改法"排。

| 症状（zola 报错摘录） | 真因 | 改法 |
| ---- | ---- | ---- |
| `unknown field generate_feed` | 0.19 起改名，0.23 已移除旧键 | `generate_feed` → `generate_feeds`（站点顶层与每个 `[languages.*]` 都要） |
| `unknown field generate_rss` | 同上，RSS 并入 feed | `generate_rss` → `generate_feeds`；模板名用 `atom.xml`／`rss.xml` |
| `unknown field highlight_code` | 0.22 起高亮配置迁进 `[markdown.highlighting]` | 顶层 `highlight_code`／`highlight_theme` → `[markdown.highlighting]` 的 `style`／`light_theme`／`dark_theme` |
| `unknown field extra_syntaxes_and_themes` | 0.22 改名 | → `extra_grammars`／`extra_themes`（本主题用 giallo，通常不需要） |
| `error: Unknown filter filter` | Tera 2 移除了 `filter` 过滤器 | 改用 `{% raw %}{% if %}{% endraw %}`／`selectattr`；本主题不依赖该过滤器 |
| `Found string but expected identifier` | Tera 2 的测试函数要求**命名参数** | `is starting_with("/")` → `is starting_with(pat="/")`；`ending_with` 同理 |
| `could not resolve URL for link @/…` | `@/` 指向的内容文件不存在（常见于"配了 7 种语言、只写默认语言内容"） | 补齐该语言文件，或删掉该 `[languages.*]`；本主题的 `site build` 会**先**报「语言没有内容」（见 `languages:` 行） |
| `load_data: … doesn't exist` | `load_data` 的路径基准是**站点根**，不是模板所在目录 | 路径按站点根写（`toc.zh.json` 而非 `../toc.zh.json`）；`static/` 侧的文件也能被 `load_data` 读到（且优先于 `content/`） |

两条与本主题直接相关的补充：

- **`@/` 只用于内容内部链接**：它能让 Zola 计算 `page.backlinks`。写成 `/a/b/` 或
  `../b.md` 的普通站内链接**不会**产生反链——实测（3 页最小站点）只有 `@/b.md` 出现在
  `page.backlinks` 里。若你需要反链，链接就得用 `@/` 写法。
- **Zola 的多语言只认文件名后缀**：`a.en.md`，不是 `content/en/a.md`，也不是
  front matter 里的 `lang`（实测：后者不影响渲染语言）。声明了语言却没有对应文件时，
  Zola **不会失败**，而是给该语言生成一份 `<h1>` 为空的空壳页——`sepctl site build`
  的语言完整性检查就是为挡这个而加的。

## 工具链与版本

| 项 | 值 |
| ---- | ---- |
| 站点引擎 | Zola **0.23.6**（Tera 2；`theme.toml` 的 `min_version`） |
| 维护工具链 | Rust stable 滚动（当前 1.101.0）；edition 2024、workspace resolver 3 |
| Windows 工具链 | **LLVM 原生**：`x86_64-pc-windows-gnullvm` + llvm-mingw（clang 驱动 + lld）；**不使用 MSVC 工具链，不引入 GNU 工具**（gcc／binutils／MSYS2） |
| 链接器与复现 | 仓库根 `.cargo/config.toml` 固定 `x86_64-w64-mingw32-clang`、`-Wl,/Brepro`、`-C control-flow-guard`、Linux `-Wl,-z,relro,-z,now` 与 `CC/CXX/AR_x86_64_pc_windows_gnullvm`；`rust-toolchain.toml` 声明工具链/组件/target |
| 构建与 lint | release：`lto = "fat"`、`codegen-units = 1`、`overflow-checks = true`、`trim-paths = "all"`、`strip = "symbols"`；dev：`debug = "line-tables-only"`、`incremental = false`；workspace.lints 启用 `unsafe_code = "forbid"` 与 clippy `all`/`pedantic`/`cargo` 及 5 项安全 lint（测试豁免见 `tools/clippy.toml` 与 crate 根属性） |
| 搜索 | Pagefind **1.6.0** extended（SHA-256 钉值由 `sepctl vendor-pins --check` 守） |
| 产物 | 零 Node／零 Python 依赖：只依赖 `cargo`、`zola`、`pagefind`、`git`（Windows 另需 llvm-mingw 的 `bin` 在 `PATH`） |
| 可复现构建 | 模板**不调用** `Tera` 的 `now()`（`grep -R "now()" templates/` 为空），产物里没有构建时间戳；配合 `SOURCE_DATE_EPOCH` 与 `minify_html` 的确定性规则，**同一提交两次构建逐字节一致**（实测：整树文件 SHA-256 汇总哈希相同） |
| CI 附加巡检 | `assets-pins.yml`（每周一查 `THIRD-PARTY.lock` 上游版本，有新版开 issue；只通知，不阻断）；`pins.yml`（每周一核 action 钉版↔上游 tag）；`visual.yml`（每周一跑视觉回归＋性能预算，只报告） |

Windows 本地准备：

```sh
rustup set default-host x86_64-pc-windows-gnullvm
rustup toolchain install stable --profile minimal --component clippy,rustfmt,llvm-tools
# 把 llvm-mingw 的 bin 加入 PATH（钉版 20261104；SHA-256 校验见 CI）
```

CI 在 Linux 与 Windows 两腿跑同一份 `tools/gates.toml` 门禁清单（Windows 腿用
`stable-x86_64-pc-windows-gnullvm` + llvm-mingw；见 `.github/workflows/gates.yml`）。

## 开发

```sh
# 下面所有命令从仓库根执行；SEPCTL_ROOT 可把执行目录指到别的站点根。
zola build                       # 演示站
zola check --skip-external-links # 站内链接

S='cargo run --locked --manifest-path tools/Cargo.toml -p sepctl --'
$S site build --check            # 一站式：GitBook/SEP-CN 暂存 → zola build → Pagefind → 链接/烟雾检查
$S site init                     # 在站点仓库生成最小 zola.toml 与 Pages 薄调用工作流
$S check-site zola.toml          # 站点身份契约（[extra.sep.site] 优先，回退 site.toml/sep-site.toml）
$S i18n                          # 核心+预设词典键集与模板引用
$S eager-first-image public      # 每页正文首图 loading=lazy → eager（幂等）
$S smoke public --cases tests/deploy-smoke.toml   # 数据驱动烟雾断言（path 支持 HTML 页与 sitemap.xml 等文本产物）
$S linkcheck public --ignore tools/linkcheck-ignore.txt  # 渲染后链接与锚点检查（同时应用站点 zola.toml [link_checker] 的 skip_prefixes）
$S site-metrics --public public --theme themes/zola-sep --budgets tests/site-budgets.toml --out reports/metrics.json  # 站点内容级体积指标（禁止写进 public/）
$S snapshot                      # 结构片段快照（--update 重写）
$S fixtures                      # 改名/无身份/单语/RTL/开关/数据侧栏/sitemap/head 元数据/代码块属性等 32 个用例（200 断言 / 43 次构建）
$S jsonld                        # JSON-LD 转义
$S theme-contract                # theme.toml ⇄ 模板 ⇄ README 单一真源（含 E16 扩展契约、E17 开关体积表、E18 @/ 字面量）
$S assets-sync                   # 模板与 sass/css 引用的静态资源存在性（get_url 不报错，故需旁证）
$S sitemap-budget public --content content  # sitemap 内容条目数 → Zola 30k 拆分阈值预警（2.4 万 warn、3 万 error）
$S gallery-check                 # 官方画廊收录条件（README、2000×1000 截图、theme.toml 必需字段）
$S weights                       # 开关 → 页面下载量表（--update-docs 写回本文件的标记段）
$S install-check                 # 临时站点装主题并构建两次（安装侧验收）
$S docs                          # 文档与门禁清单一致性检查
# doc 门禁：cargo doc --locked --manifest-path tools/Cargo.toml --workspace --no-deps --features sepctl/browser
# （.cargo/config.toml 的 rustdocflags = ["-D", "warnings"] 让文档告警即红）
$S version-check                 # CHANGELOG / CITATION / tag 三处版本一致
$S audit public --expect-integrity
$S lock                          # 第三方产物完整性
$S budgets                       # 产物体积预算
$S vendor-pins --check           # pagefind 版本/钉值一致性与 Zola 版本 ↔ theme.toml min_version 断言
$S gates --leg linux --run --except browser   # 一次跑完整条文本门禁链
$S gates --leg windows --run --except browser # Windows 腿（gnullvm + llvm-mingw）
$S visual                                     # 视觉回归＋性能预算（只报告，需 --features browser）
```

### 本地预览（`zola serve`）

主题不做前端打包：JS 源文件在 `static/js`，样式源文件在 `sass/css/*.scss`（构建期由 Zola
内置 grass 压缩输出到 `public/css/*.css`），改动后 `zola serve` 会重新编译并刷新。
需要留意的是 `zola serve` 与 `zola build` 的**两处行为差异**：

```sh
zola serve                       # 默认：HTML 只在内存里，不落 public/；改文件自动重建刷新
zola serve --store-html          # 同时把 HTML 写进 public/，可与 zola build 的产物逐字节比对
zola serve --fast                # 只重建改动的那一页／分区（大站改单页时明显更快）
zola serve --drafts              # 把 draft = true 的页也渲染出来
zola serve -O                    # 起服务后打开默认浏览器
zola serve --extra-watch-path …  # 额外监听一个目录（主题在子模块外时改主题也能触发重建）
zola serve -p 1112 -u http://127.0.0.1:1112/   # 换端口时 base_url 要一起换
```

> **没有 `--watch`**：0.23.6 的 `zola serve` 默认就监听文件变化（帮助里没有独立开关），
> 带 `--watch` 会直接报 `error: unexpected argument '--watch' found`（实测）。
> 同理也没有「未压缩／压缩」两档——主题的 CSS 与 JS 就是源文件本身，无打包步骤。
> 需要排除某一批文件时用 `--extra-watch-path` 反选，或调大 `-d`（默认 1000 ms）的防抖。

| 差异 | `zola build` | `zola serve` |
| ---- | ---- | ---- |
| CSP | 输出 `<meta http-equiv="Content-Security-Policy">` | **不输出**——热重载要注入内联脚本并连 WebSocket，与 `script-src 'self'`／`connect-src 'self'` 冲突（specs/086 T-06） |
| 产物 | 全站写进 `public/` | 默认只写静态资源，HTML 留在内存（`--store-html` 才落盘） |

排查「build 与线上不一致」时用 `--store-html` 再比产物：两次构建应当逐字节相同
（模板不调用 `now()`，见「可复现构建」一行）。排查「样式或脚本没生效」时先看 CSP
控制台——那是 serve 的预期差异，不是主题缺陷。

链接检查的两类豁免（单一事实源）：

- **前缀类**（如已知失效域名）写在站点 `zola.toml` 的 `[link_checker]` `skip_prefixes` /
  `skip_anchor_prefixes`：`zola check` 与 `sepctl linkcheck` 读同一份配置，不另设副本。
- **精确条目**（某页某条链接，须写原因）写在 `tools/linkcheck-ignore.txt`（`page_url|raw` + 注释），
  仅 `sepctl linkcheck` 使用。

浏览器级测试（CSP、MathJax 可访问名、Pagefind、横向溢出、顶栏语言按钮悬停态对比度、6 视口 × 深浅主题、axe）在 Rust 里：

```sh
cargo install pagefind --features extended --locked   # 必须是 extended：标准版没有中日韩分词
$S browser --target local --build --fail-on serious
$S browser --target local --build --no-js --fail-on serious   # 禁用 JS：静态可读性断言（正文/目录/脚注/代码块）
# 站点可覆盖 axe / allowlist / 产物目录：
$S browser --target local --public themes/zola-sep/public --axe themes/zola-sep/tests/vendor/axe-core/axe.min.js --allowlist themes/zola-sep/tests/browser/allowlist.toml
$S browser --fixture-dir tests/browser/fixtures       # 负向夹具：应 exit 1
$S browser-merge reports/browser-mobile.json reports/browser-desktop.json --out reports/browser-merged

# 线上目标（实际部署站点）：--urls-file 接受 sitemap.xml 或每行一个 URL/路径
$S browser --target online --base-url https://taophilosophy.github.io/ \
  --urls-file sitemap.xml --viewport 1440x900 --viewport 390x844 \
  --theme light --concurrency 8 --perf-sample 0 --no-axe --no-dom --out reports/online.json
# 火焰图 / 性能专项：--profile-only 跳过矩阵，--flame-dir 写 cpuprofile/folded/SVG/summary
$S browser --target online --base-url https://taophilosophy.github.io/ \
  --urls-file flame-pages.txt --profile-only --perf-sample 40 \
  --no-axe --flame-dir reports/flame --out reports/flame.json
```

视觉回归与性能预算（定时巡检，**只报告、不阻断**）：

```sh
$S visual                                  # 本地重建产物 → 3 页 × 浅/深截图 + LCP/CLS/TBT
$S visual --update-baseline                # 确认视觉变更后重写 tests/visual/baseline/
$S visual --only /demo/components/         # 只跑匹配路由
$S visual --public public --no-build       # 复用已有产物（须是本地 base_url 构建的）
```

用例与预算写在 `tests/visual.toml`（`[[page]] route`、`[visual] tolerance/diff_ratio_percent`、
`[budgets] lcp_ms/cls/tbt_ms`）。口径是固定视口 1280×800、DPR 1、**只截首屏**：整页高度随内容
漂移，无法区分「变没变」与「长没长」，首屏之外的改动不检测是设计预期。逐通道差值 ≤ tolerance
不计，变化像素占比 > `diff_ratio_percent` 才判 `changed`。

`visual` 默认**自己重建产物**（与 `browser --build` 同一条路：临时目录 + `http://127.0.0.1:<port>/`）。
直接服务仓库里的 `public/` 是错的：那份产物用线上 `base_url` 构建，`<link rel="stylesheet">`
全指向线上，本地取不到样式，截出来是无样式裸 HTML——它照样有像素、有体积、看着"跑通了"。
为此截图前会跑渲染探针：样式表跨源、一张都没生效、或页面根本没有样式表，都判该用例为 `error`。

性能断言用 CDP 实测的 LCP／CLS／TBT（桌面不节流），**不产出 Lighthouse 四类分数**——加权合成
分的波动无法归因到具体改动。退出码语义：0 = 巡检完成（有差异／超预算也不改退出码，因为是"只报告"），
1 = 环境或产物问题（Chrome 起不来、产物不存在），3 = 找不到 Chrome。

`browser --build` 自己重建产物、在**被测目录**里跑 Pagefind、再起静态服务；缺 pagefind 会直接失败。
本机浏览测试需要 Chrome/Chromium（支持 `--chrome-path`），CI 用 runner 预装的 Chrome。
线上模式不启动本地服务器，直接访问 `--base-url`；报告新增 `console_all`（全部 console API
消息）、`log_all`（全部 `Log.entryAdded`，含 deprecation/violation）、`issues`（`Audits.issueAdded`）
与主文档 `status`，`--no-axe` 与 `--no-dom` 可省去每页 axe 注入与整页 HTML 外传/DOM 审计，适合全站扫描。
`--profile-only` 配合 `--flame-dir` 串行采样（390x844 移动 4× CPU 降速 + Slow 4G、1440x900 桌面），
每页产出 `flame-<viewport>-<slug>.folded/.svg` 与按视口聚合的 `flame-<viewport>-all.*`，汇总在
`flame-summary.json`（忙时口径排除 `(idle)`，`(program)` 保留为独立帧）。

## 零 Node／零 Python 边界

主题与部署链只依赖 `cargo` / `zola` / `pagefind` / `git`（Windows 本地另需 llvm-mingw 的 `bin`）。
唯一的例外是 GitHub 官方 action 内部使用的 Node 运行时——它属于 CI 平台实现，不进入主题产物，
也不需要站点安装任何 JS 工具链。门禁、浏览器套件与站点构建器全部是 Rust（`sepctl`），
不依赖 Python、Bun 或 Playwright；壳仓的浏览器 QA 同样使用本仓的 `sepctl browser`。

不需要数学公式的下游站点可裁剪随主题分发的 17 MB MathJax：

```sh
$S prune --target public --mathjax          # 默认 dry-run，打印将删字节数
$S prune --target public --mathjax --yes    # 真删（目标必须是构建产物目录）
```

注意 `math = false` 只关掉脚本加载，Zola 仍会复制主题的 `static/`；要减体积必须跑 prune。

构建缓存预算与清理（`tools/target`，预算表 `tools/cache-budget.toml`）：

```sh
$S cache check                         # 按预算检查 tools/target；超限退出 1
$S cache clean                         # 默认 dry-run：列出将清理的 debug/覆盖率缓存
$S cache clean --profile dev --apply   # 真删（release 仅在 --profile release|all 时纳入）
```

`cache check` 分别核对总占用、`debug`/`release`/`llvm-cov-target` 单目录与 `release` 顶层可执行
产物大小（预算口径对齐 SEP-CN ADR-0111 Q7 C 从宽档：target ≤ 4 GiB、release 二进制 ≤ 10 MiB；
debug 产物、构建脚本输出与 `deps/` 中间件按目录预算约束）；`cache clean` 默认 dry-run，包含当前运行中 `sepctl` 的目录会标记为
protected 并跳过（请改用 release 版 `sepctl` 清理 debug，或先 `cargo clean`），其余目录照常清理。

演示站内容覆盖了提示块、徽标、图片组件、逐页开关、整页布局与分组折叠，可作为写法参照。

## 信任边界（安全）

主题的安全模型假设：**模板、`site.toml`、`zola.toml`、内容 front matter 与 `i18n/` 由站点维护者控制**；
只有“内容正文”可能来自更宽的作者群。据此划界：

| 输入 | 承载 | 处理 |
| ---- | ---- | ---- |
| 页面/分区正文 | `page.content`、`section.content` | `| safe` 直出（Zola 先解析 CommonMark，原始 HTML 本就允许）；不可信正文等于允许任意 HTML，需在内容流程侧约束作者 |
| `pubinfo`、`figure` 块 body | front matter / 组件 body | `| safe`（已在模板注释标明）；同上 |
| 站点身份 URL | `site.toml` 的 `github`/`edit_base`/`logo`/`og_image`/`nav.url` | 模板直出 `href`/`src`；`sepctl check-site` 限定 http/https/mailto/tel 或相对路径 |
| i18n 文案 | `theme.toml` 的 `[extra.sep.i18n_defaults]`／`[extra.sep.preset_i18n_defaults]`、站点 `i18n/*.toml` | Tera 自动转义；`head.html` 注入 CSS 变量前由 `sepctl i18n` 禁止引号/反斜杠/换行 |
| 语言码 | `zola.toml` `[languages.*]` | 参与 `load_data("i18n/" ~ lang ~ ".toml")` 路径拼接；Zola 校验语言码，站点不应写入 `../` |
| 第三方产物 | `static/mathjax/**`、`static/js/littlefoot.js`、`static/js/medium-zoom.min.js`、`static/fonts/**` | 由 `THIRD-PARTY.lock` + `sepctl lock` 钉版；升级时同步更新锁 |

`CSP` 不能替代输出编码：它拦的是“已注入脚本的执行”，不阻止 HTML 注入本身；上表的 `| safe` 边界仍需内容侧自律。

## 许可

BSD-2-Clause。字体为霞鹜文楷 GB、霞鹜文楷等宽 GB 与 Source Sans Pro（均 SIL OFL 1.1，见 `static/fonts/OFL.txt`）；MathJax 为 Apache-2.0；
littlefoot 为 MIT；版面尺寸与若干交互参照既有阅读站主题与 FreeBSD-ask 的主题配置。详见 `NOTICE`。
