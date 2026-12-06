# SEP CN 主题（zola-sep）

Zola 版 SEP-CN 阅读站主题。结构对齐 VitePress 默认主题：**顶部导航 + 左侧目录 + 正文 + 右侧页内大纲**，
窄屏有本地导航条（打开目录、本页大纲下拉、回到顶部）与导航屏。配色与阅读功能按 SEP 实现，
版面尺寸取自 FreeBSD-ask 仓库 `.vitepress/theme/custom.css` 的纯 rem 制。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。本仓库不包含 SEP 正文、译文或图片；
> 演示内容均为自写占位文本。

## 功能

| 功能 | 说明 |
| ---- | ---- |
| 三栏布局 | 固定侧栏（≥60rem）＋正文＋右栏大纲（≥80rem）；正文列 `min(68rem, 100%)`，版心 90/110/130rem 三档，侧栏 17/18rem、≥90rem 为 `clamp(18rem, 15vw, 22rem)` |
| 顶栏 | 品牌居侧栏列中线，品牌链接按当前语言回首页；搜索起于正文列盒左缘；导航贴右；动作组（语言/深浅色/GitHub）压角，≥90rem 让出右栏中线 |
| 站点身份 | 根目录 `sep-site.toml`（`load_data`）提供品牌、副标题、导航、仓库、编辑入口与分享图；本地化字段按语言取值 |
| 404 | Zola 0.23.6 只生成根 404.html，页面静态列出全部配置语言（zh/en），无脚本依赖 |
| 侧栏分组折叠 | 当前页所在分组及祖先自动展开；`[extra] sidebar = "open"/"closed"` 控制其它分组；折叠状态记入 sessionStorage，同一标签页内翻页保持（进入当前分组时按 VitePress 语义自动展开） |
| 顶部导航分组 | `[[nav]]`（`sep-site.toml`）带 `items` 即下拉（悬停展开、点击外部/Esc 收起）；<48rem 进导航屏（手风琴）；当前页高亮，子项命中时整组高亮 |
| 本地导航条 | <80rem 出现：左“目录”（<60rem 打开侧栏抽屉）、右“本页目录”下拉（原生 `<details>`），面板顶部即“回到顶部”；无大纲的页面直接给回到顶部链接 |
| 页内大纲 | `page.toc` 按 `[min, max]` 级过滤（默认 2–3）；右栏跟随滚动高亮，当前项滚入视野 |
| 提示块 | Zola `[markdown] github_alerts = true` 解析 `> [!NOTE]` 等；主题给出与 VitePress 容器等价的外观（注意/提示/重要/警告/谨慎） |
| 徽标与图片 | `badge`、`image`、`figure` 三个 Tera 组件；图片宽高由 `get_image_metadata` 读取，深浅色双图按主题择一显示 |
| 外链图标 | 依赖 `[markdown] external_links_class = "external-link"`（Zola 官方选项）；纯 CSS `::after`＋mask 画图标，与 VitePress、Zola 官方文档站同路 |
| 文末区 | 对齐 VitePress VPDocFooter：编辑此页、翻译项目最后更新、上一篇/下一篇（`page.lower`/`page.higher`），三项均可逐页关闭 |
| 搜索 | Pagefind 按需加载；`data-pagefind-body` 限定索引范围，语言按 `<html lang>` 由 Pagefind 自动分索引（只搜当前语言）；结果按“词条 › 小节”面包屑列出，详细列表显示摘录，↑↓ 选择、回车打开、Esc 关闭 |
| 深浅色 | `data-theme` 切换并记忆；演示站与站点共用令牌 |
| 原生多语言 | 依赖 Zola `[languages]`；侧栏/导航/搜索均按当前语言取内容，缺译文的导航项退回默认语言 |
| 内置资源 | MathJax `tex-svg.js`、LXGW WenKai Screen（unicode-range 子集）、littlefoot 全部在 `static/`，不依赖 CDN |

## 目录结构

```text
zola-sep/
├─ theme.toml                  # 主题元数据与 [extra.sep] 默认值
├─ sep-site.toml               # 演示站身份（品牌、导航、仓库、编辑入口）
├─ i18n/                       # 界面文案 zh.toml / en.toml（站点可整份覆盖）
├─ templates/
│  ├─ base.html  index.html  page.html  section.html  404.html
│  ├─ components.html          # Tera 组件：导航、侧栏、大纲、badge、image、figure
│  ├─ anchor-link.html
│  └─ partials/                # head/header/local-nav/sidebar/toc/doc-footer/footer/search
├─ static/
│  ├─ css/{fonts,tokens,base,layout,components,littlefoot,print}.css
│  ├─ js/{theme,nav,toc,search,math,footnotes,littlefoot}.js
│  ├─ fonts/                   # LXGW WenKai Screen 子集 + OFL.txt
│  └─ mathjax/tex-svg.js
├─ content/                    # 演示站内容（安装主题时不复制）
└─ zola.toml                   # 演示站引擎配置
```

## 安装

```sh
git submodule add https://github.com/taophilosophy/zola-sep themes/zola-sep
```

```toml
# zola.toml —— Zola 引擎配置与主题行为
theme = "zola-sep"
default_language = "zh"

[markdown]
bottom_footnotes = true
lazy_async_image = true
insert_anchor_links = "right"
external_links_class = "external-link"   # 外链图标
github_alerts = true                     # 提示块
```

站点根目录另放 `sep-site.toml`（与 `zola.toml` 同级，见下节）。主题用 Zola 官方
`load_data(path="sep-site.toml", required=false)` 读取，文件缺失时退到 `config.title`。

## 站点身份（sep-site.toml）

品牌、导航、仓库、编辑入口与分享图属于站点身份，不写进主题，也不写进 Zola 引擎配置。
本地化字段写成表，导航标签写 `labels`：

```toml
github = "https://github.com/taophilosophy/SEP-CN"
license = "CC BY-NC-SA 4.0"
logo = "logo.svg"
og_image = "og-cover.png"
edit_base = "https://github.com/taophilosophy/SEP-CN/edit/main/"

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
| `brand` / `tagline` / `description` | 本地化表 `{ zh = "…", en = "…" }`；缺当前语言回退 `default_language` |
| `github` / `license` / `logo` / `og_image` / `edit_base` | 站点级单值；`logo` 与 `og_image` 是 `static/` 内路径或绝对 URL |
| `[[nav]]` | `labels`（本地化表）、`key`（翻译键兜底）或 `text`；`path`（`@/` 页）或 `url`；`langs` 限定语言；`items` 下拉分组（可嵌套、可给子项 `target` / `active_match`） |

## 配置

| 键 | 必填 | 说明 |
| ---- | ---- | ---- |
| `[languages.<code>].title/description` | 是 | 每语言站点名与描述；**不要再设顶层 `title`**，否则与默认语言冲突 |
| `i18n/<code>.toml` | 否 | 界面文案覆盖；主题自带 `i18n/zh.toml`、`i18n/en.toml`，站点同名文件按 `load_data` 优先，缺语言退英文。`zola.toml` 不需要 `[translations]` |
| `[extra.sep].outline` | 否 | 大纲级别：`false`、数字、`[2, 4]` 或 `"deep"`（默认 `[2, 3]`，见 `theme.toml`） |
| `[extra.sep].sidebar` / `.aside` | 否 | 全站关闭侧栏／右栏（`aside = "left"` 可放左） |
| `[extra.sep].edit_link` / `.last_updated` | 否 | 全站关闭编辑链接／更新时间 |
| `[extra.sep].og_image` | 否 | 页面级分享图缺省值；优先 `sep-site.toml` 的 `og_image` |

主题自带翻译键（`i18n/zh.toml`、`i18n/en.toml`）：`skip topnav language search theme_toggle theme_to_light theme_to_dark footnote_back catalog toc subsections entries issues updated lang_zh lang_en nav_* version_translated version_original version_mirror first_published substantive_revision authors edit_page prev_page next_page pager anchor_link nav_screen sidebar_menu return_to_top collapse_section expand_section og_locale alert_note alert_tip alert_important alert_warning alert_caution search_details search_reset search_back search_no_results search_error search_navigate search_select search_close not_found_title not_found_body not_found_home`。
新增语言时复制 `i18n/en.toml` 为 `i18n/<code>.toml` 并整份翻译；不要只写差量。

## 页面开关（对齐 VitePress front matter）

写在页面的 `[extra]` 里；键名随 Zola 用 snake_case。不写则取主题配置或内置默认。

| 键 | 取值 | 说明 |
| ---- | ---- | ---- |
| `layout` | `"doc"`（默认）／`"page"` | `page`：无侧栏、无右栏、无文末区 |
| `navbar` | `false` | 隐藏顶栏与本地导航条 |
| `sidebar` | `false` | 隐藏侧栏 |
| `aside` | `true`／`false`／`"left"` | 右栏（或左栏）大纲 |
| `outline` | `false`／`2`／`[2, 4]`／`"deep"` | 大纲级别 |
| `prev` / `next` | `false`／字符串／`{ text, link, target }` | 上/下一篇：隐藏、只换文案、整个自定义 |
| `edit_link` | `false` | 隐藏“编辑此页” |
| `last_updated` | `false` | 隐藏更新时间 |
| `page_class` | 字符串 | 追加到 `<body>` 的类名 |
| `image` | URL 或 `static/` 路径 | 本页分享卡片图 |

分区可在 `_index.md` 的 `[extra]` 用 `sidebar = "open"` / `"closed"` 控制该分组在侧栏里的默认展开/折叠。

## 正文约定与组件

- 题名由题区统一渲染，正文**不要写一级标题**（一级标题留给分区内的大结构，如分类目录的分区标题）。
- 提示块用 Zola 原生的 GitHub alerts：`> [!NOTE]`（≡ VitePress `::: info`）、`> [!TIP]`、`> [!IMPORTANT]`、
  `> [!WARNING]`、`> [!CAUTION]`（≡ `::: danger`）；`::: details` 用原生 `<details><summary>`。
  主题不解析 `:::` 语法（那需要预处理器，Zola 没有对应机制）。
- 组件（内容启用 Tera 模板时可用；`skip_content_templating` 的正文不可用）：

```markdown
行内徽标：{{<badge text="新" type="tip" />}}（type：note/tip/important/warning/caution）

{{<figure src="assets/pic.png" alt="说明" caption="图注写入 figcaption" />}}

{{<image src="assets/light.png" alt="说明" dark="assets/dark.png" light="assets/light.png" />}}
```

- 正文外链由站点配置的 `external_links_class` 自动加类名并显示图标。

## 与 VitePress 的差异

- 不解析 `:::` 容器语法（改用 GitHub alerts 与原生 `<details>`，见上）。
- 没有隐式的“图片下一行 `*说明*`”图注语法（用 `figure` 组件或原生 `<img>`＋`<figcaption>`）。
- 搜索的 `Ctrl+P` / `Ctrl+N` 选择只在 Mac 上生效（VitePress 同）；↑↓ 在所有平台可用。
- 不做 SPA 路由与预取（Zola 是多页应用）。
- 侧栏只内联“当前分组”的子项（旧站 2026-10-30 裁定沿用）：大站每页不必背整本目录；
  其它分组为指向分区页的链接，需要展开的分组可在该分区 `_index.md` 写 `[extra] sidebar = "closed"`。

## 覆盖与扩展

Zola 按站点 `templates/` → 主题 `templates/` 的顺序解析，站点同名文件即可覆盖。改样式优先在站点加
`static/css/site.css` 并在覆盖后的 `templates/partials/head.html` 里引入，不要直接改主题子模块。

## 开发

```sh
zola build      # 构建演示站
zola check      # 链接检查
zola serve      # 本地预览
```

演示站内容覆盖了提示块、徽标、图片组件、逐页开关、整页布局与分组折叠，可作为写法参照。

## 许可

BSD-2-Clause。字体为 LXGW WenKai Screen（SIL OFL 1.1，见 `static/fonts/OFL.txt`）；MathJax 为 Apache-2.0；
littlefoot 为 MIT；版面尺寸与若干交互参照 VitePress 默认主题（MIT）与 FreeBSD-ask 的 `.vitepress` 配置。详见 `NOTICE`。
