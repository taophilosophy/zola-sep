# SEP CN 主题（zola-sep）

Zola 版 SEP-CN 阅读站主题。结构对齐三栏阅读站版式：**顶部导航 + 左侧目录 + 正文 + 右侧页内大纲**，
窄屏有本地导航条（打开目录、本页大纲下拉、回到顶部）与导航屏。配色与阅读功能按 SEP 实现，
版面尺寸取自 FreeBSD-ask 仓库阅读站主题的纯 rem 制。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。本仓库不包含 SEP 正文、译文或图片；
> 演示内容均为自写占位文本。

**1.0.0 起契约冻结**：模板层、`sep-site.toml`、i18n 与 front matter 开关按本文件执行；
破坏性改动走主版本号与 `MIGRATION-*.md`。

## 功能

| 功能 | 说明 |
| ---- | ---- |
| 三栏布局 | 固定侧栏（≥60rem）＋正文＋右栏大纲（≥80rem）；正文列 `min(68rem, 100%)`，版心 90/110/130rem 三档，侧栏 17/18rem、≥90rem 为 `clamp(18rem, 15vw, 22rem)` |
| 顶栏 | 品牌居侧栏列中线，品牌链接按当前语言回首页；搜索起于正文列盒左缘；导航贴右；动作组（语言/深浅色/GitHub）压角，≥90rem 让出右栏中线 |
| 站点身份 | 根目录 `sep-site.toml`（`load_data`）提供品牌、副标题、导航、仓库、编辑入口与分享图；本地化字段按语言取值；文件缺失时退 `config.title` / `config.description` |
| 404 | Zola 0.23.6 只生成根 404.html；`base-bare.html` 骨架复用同一套样式，页面静态列出全部配置语言 |
| 侧栏分组折叠 | 当前页所在分组及祖先自动展开；`[extra] sidebar = "open"/"closed"` 控制其它分组；折叠状态记入 sessionStorage，同一标签页内翻页保持 |
| 顶部导航分组 | `[[nav]]`（`sep-site.toml`）带 `items` 即下拉（悬停展开、点击外部/Esc 收起）；<48rem 进导航屏（手风琴）；当前页高亮，子项命中时整组高亮 |
| 本地导航条 | <80rem 出现：左“目录”（<60rem 打开侧栏抽屉）、右“本页目录”下拉（原生 `<details>`），面板顶部即“回到顶部”；无大纲的页面直接给回到顶部链接 |
| 页内大纲 | `page.toc` 按 `[min, max]` 级过滤（默认 2–3）；右栏跟随滚动高亮，当前项滚入视野并带 `aria-current="location"` |
| 提示块 | Zola `[markdown] github_alerts = true` 解析 `> [!NOTE]` 等；主题给出与提示块容器等价的外观（注意/提示/重要/警告/谨慎） |
| 正文组件 | `badge`、`image`、`figure` 三个 Tera 组件；图片宽高由 `get_image_metadata` 读取，深浅色双图各自取尺寸；`figure` 支持块形式 body 图注 |
| 外链图标 | 依赖 `[markdown] external_links_class = "external-link"`（Zola 官方选项）；纯 CSS `::after`＋mask 画图标 |
| 文末区 | 编辑此页、翻译项目最后更新、上一篇/下一篇（`page.lower`/`page.higher`），三项均可逐页关闭 |
| 搜索 | Pagefind 按需加载；`data-pagefind-body` 限定索引范围，语言按 `<html lang>` 自动分索引；结果列表 `aria-live="polite"`，↑↓ 选择、回车打开、Esc 关闭 |
| 深浅色 | `data-theme` 切换并记忆；演示站与站点共用令牌 |
| 原生多语言 | 依赖 Zola `[languages]`；侧栏/导航/搜索按当前语言取内容，缺译文的导航项与分区回退默认语言；`<html dir>` 由 `text_direction()` 输出，RTL 语言开箱可用 |
| 无障碍 | 跳过链接、导航屏 `role="dialog"`＋焦点陷阱、TOC `aria-current`、搜索 `aria-live`、宽表格 `tabindex` 可键盘横向滚动、`prefers-reduced-motion`、`forced-colors` 边框 |
| 结构化数据 | 词条页输出 schema.org `ScholarlyArticle` 微数据（headline/author/inLanguage/datePublished/dateModified/description） |
| 内置资源 | MathJax 4.1.3 `tex-svg.js` 与 `sre/`（语音/盲文 mathmaps）、霞鹜文楷 GB／等宽 GB、Source Sans Pro（均为 unicode-range 子集）、littlefoot 全部在 `static/`，不依赖 CDN |
| 字体 | 简体中文正文与界面用霞鹜文楷 GB，代码等宽用霞鹜文楷等宽 GB；英文正文与界面用 SEP 同款 Source Sans Pro |

## 目录结构

```text
zola-sep/
├─ theme.toml                  # 主题元数据与 [extra.sep] 默认值
├─ sep-site.toml               # 演示站身份（品牌、导航、仓库、编辑入口）
├─ templates/
│  ├─ base.html                # 有导航骨架；布局开关计算与扩展 block
│  ├─ base-bare.html           # 无导航骨架（404 等独立页）
│  ├─ index.html  page.html  section.html  404.html  anchor-link.html
│  ├─ components/              # Tera 组件库
│  │  ├─ util.html             # rel_path / nav_label / nav_href / nav_active
│  │  ├─ nav.html              # menu_items / nav_bar / nav_screen
│  │  ├─ sidebar.html          # sidebar / sidebar_items
│  │  ├─ toc.html              # toc_items
│  │  ├─ content.html          # badge / image / figure
│  │  └─ error.html            # not_found
│  └─ partials/                # head/head-assets/scripts/header/local-nav/sidebar/toc/
│                              # entry-meta/doc-footer/footer/search
├─ static/
│  ├─ sep-i18n/{zh,en}.toml    # 主题默认词典（站点根 i18n/ 可只写差量覆盖）
│  ├─ css/{fonts,tokens,base,layout,components,littlefoot,print}.css
│  ├─ js/{theme,a11y,nav,toc,search,math,footnotes,littlefoot}.js
│  ├─ fonts/                   # 霞鹜文楷 GB／等宽 GB、Source Sans Pro 子集 + OFL.txt
│  └─ mathjax/tex-svg.js
├─ scripts/                    # check-i18n.sh、check-site.py、snapshot.py、fixture-build.sh
├─ content/                    # 演示站内容（安装主题时不复制）
└─ zola.toml                   # 演示站引擎配置
```

## 安装

```sh
git submodule add https://github.com/taophilosophy/zola-sep themes/zola-sep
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

站点根目录另放 `sep-site.toml`（与 `zola.toml` 同级，见下节）。主题用 Zola 官方
`load_data(path="sep-site.toml", required=false)` 读取，文件缺失时退到 `config.title`。

主题使用不需要 Node、npm 或 Bun：CSS 与 JS 都是原生静态文件，没有打包步骤，站点只需要
Zola 0.23.6。主题仓自带的校验脚本用 bash 编写，只在维护主题或站点 CI 时运行。

搜索框在构建后读取 Pagefind 索引。在 `zola build` 之后运行 Pagefind 独立二进制即可
（中文分词需要 `pagefind_extended`）：

```sh
pagefind_extended --site public
```

Pagefind 是 Rust 程序，不依赖 Node：可从 GitHub Releases 下载，或
`python -m pip install 'pagefind[extended]'`，或 `cargo install pagefind --features extended`；
不需要 npx 或 npm。

## 站点身份（sep-site.toml）

品牌、导航、仓库、编辑入口与分享图属于站点身份，不写进主题，也不写进 Zola 引擎配置。
文件按键分组：单值键在前，本地化表其次，导航数组最后；未写的可选键取主题内置缺省。
本地化字段写成表，导航标签写 `labels`：

```toml
github = "https://github.com/taophilosophy/SEP-CN"
license = "CC BY-NC-SA 4.0"
logo = "logo.svg"
logo_dark = "logo-dark.svg"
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
| `brand` / `tagline` / `description` | 本地化表 `{ zh = "…", en = "…" }`；缺当前语言回退 `default_language`，再缺回退 `config` |
| `github` / `license` / `logo` / `logo_dark` / `og_image` / `edit_base` | 站点级单值；`logo` 与 `logo_dark` 同时存在时按明暗主题切换；`logo`／`og_image` 是 `static/` 内路径或绝对 URL；`license` 显示在页脚 |
| `[[nav]]` | `labels`（本地化表）、`key`（翻译键兜底）或 `text`；`path`（`@/` 页）或 `url`；`langs` 限定语言；`items` 下拉分组（可嵌套、可给子项 `target` / `active_match`） |

`[[nav]]` 每项至少要有 `path` 或 `url`；找不到页面且没有回退时该项不渲染。

## i18n 契约

主题默认词典在 `static/sep-i18n/zh.toml`、`static/sep-i18n/en.toml`。站点在根目录
`i18n/<lang>.toml` **只写需要改的键**即可，不用整份复制。

合并顺序（低 → 高）：

1. `static/sep-i18n/en.toml`（主题兜底）
2. `static/sep-i18n/<default_language>.toml`（主题默认语言）
3. `static/sep-i18n/<lang>.toml`（主题当前语言）
4. `i18n/en.toml`（站点兜底）
5. `i18n/<default_language>.toml`（站点默认语言）
6. `i18n/<lang>.toml`（站点当前语言）

`load_data` 会按“站点根 → 站点 static → 主题 static”的顺序找文件，所以主题词典与站点差量
用不同路径分开取；站点把主题装到任何目录名都不影响。`anchor-link.html` 的上下文没有 `config`，
但它同样能通过 `load_data` 读到主题词典与站点覆盖。

约束：词典值不得含双引号、反斜杠或换行（`head.html` 会把提示块文案注入 CSS 字符串）；
`bash scripts/check-i18n.sh` 会校验键集完整性与这条约束。

## 配置

写法与 `zola-vitepress-theme` 一致：主题把全部行为选项的默认值托管在 `theme.toml` 的
`[extra.sep]`，Zola 会把主题的 `[extra]` 与站点 `zola.toml` 的 `[extra]` 递归合并，
站点只写要改的键即可。演示站的 `zola.toml` 按同一写法列出全部选项，可直接对照；
把 `templates/` 复制进站点时 `theme.toml` 不参与合并，模板内置回退取同一组默认值。

| 键 | 类型 | 默认值 | 说明 |
| ---- | ---- | ------ | ---- |
| `[extra.sep].outline` | 布尔/整数/数组/字符串 | `[2, 3]` | 页内大纲级别：`false`、数字、`[min, max]` 或 `"deep"`；逐页 `[extra].outline` 优先 |
| `[extra.sep].sidebar` | 布尔 | `true` | 全站关闭左栏目录；逐页 `[extra].sidebar = false` 关闭单页 |
| `[extra.sep].aside` | 布尔/字符串 | `true` | 右栏页内大纲；`"left"` 放到正文左侧，`false` 关闭 |
| `[extra.sep].site_title` | 布尔 | `true` | `false` 只显示 logo，不显示品牌文字 |
| `[extra.sep].edit_link` | 布尔 | `true` | 编辑此页链接；逐页 `[extra].edit_link = false` 关闭 |
| `[extra.sep].last_updated` | 布尔 | `true` | 更新时间；逐页 `[extra].last_updated = false` 关闭 |
| `[extra.sep].og_image` | 字符串 | `""` | 页面级分享图缺省值；优先页面 `[extra].image`，其次 `sep-site.toml` 的 `og_image` |
| `[extra.sep].sidebar_source` | 字符串 | `""` | 侧栏全树片段目录前缀（如 `"nav"`，取 `/nav/<lang>.html`）；留空回退同语言首页 |
| `[extra.sep].csp` | 布尔 | `false` | `true` 在 `<head>` 最前输出 meta CSP；GitHub Pages 不能设响应头，meta 不支持 `frame-ancestors` |
| `[languages.<code>].title/description` | 字符串 | — | 每语言站点名与描述；**不要再设顶层 `title`**，否则与默认语言冲突 |
| `i18n/<code>.toml` | 文件 | — | 站点差量覆盖；不用整份复制，缺键自动取主题词典。`zola.toml` 不需要 `[translations]` |

主题自带翻译键见 `static/sep-i18n/zh.toml`。新增语言时复制 `static/sep-i18n/en.toml`
为 `static/sep-i18n/<code>.toml` 并整份翻译（主题层必须完整；站点层可只写差量）。

### 与 zola-vitepress-theme 写法的对照

采纳的写法：

- 默认值集中在 `theme.toml`，站点只写覆盖；演示站列出全部选项（上游 `configuration.md` 的契约）。
- 主题元数据、`[author]`、`min_version` 与分节注释的组织方式。
- 站点身份文件按键分组：单值在前，本地化表其次，导航数组最后（对应上游 `presets/*.json`）。

保留的差异（均为有意设计）：

- 命名空间用 `[extra.sep]` 而不是裸 `[extra]`：Zola 官方文档建议主题的 `extra` 使用前缀或嵌套，
  避免与站点自有键冲突；上游用裸 `[extra]` 是因为它的键集就是主题契约。
- 界面文案用 `static/sep-i18n/*.toml` 词典而不是 `[extra.i18n.<lang>]`：词典支持主题与站点的
  六层差量合并，且 `anchor-link.html` 的上下文没有 `config`，只有 `load_data` 能读到默认词典；
  上游的 `[extra.i18n.*]` 依赖 `config`，标题锚点文案只能写死。
- 站点身份仍放独立的 `sep-site.toml`：身份属于站点数据而非引擎配置，文件缺失时主题可回退
  `config.title` / `config.description` 独立使用。
- 未引入上游的 `math` / `lightbox` / `copy_code` / `integrity` / `pagefind` 开关：本地数学由
  `math.js` 在运行期按 `.sep-math` 检测后加载，搜索弹窗无开关，代码复制与图片缩放未实现；
  没有实现支撑的配置键不写进主题，避免“写了不生效”的假配置。

## 分析（Google Analytics 4）

默认关闭，未配置时不向 Google 发任何请求。在站点根 `sep-site.toml` 增加：

```toml
[analytics]
service = "google"          # 省略时按 google 处理
id = "G-XXXXXXXXXX"         # 只接受 GA4 的 G- 前缀格式
respect_dnt = true          # 可选：尊重 Do Not Track / Global Privacy Control
send_page_view = true       # 可选：false 关闭自动 page_view
```

也兼容 Zola 生态常见的 `zola.toml` `[extra.analytics]`（`service` / `id`）；`sep-site.toml` 优先。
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

## 页面开关（页面级 front matter）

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
- 提示块用 Zola 原生的 GitHub alerts：`> [!NOTE]`、`> [!TIP]`、`> [!IMPORTANT]`、
  `> [!WARNING]`、`> [!CAUTION]`；`::: details` 用原生 `<details><summary>`。
  主题不解析 `:::` 语法（那需要预处理器，Zola 没有对应机制）。
- 组件（内容启用 Tera 模板时可用；`skip_content_templating` 的正文不可用）：

```markdown
行内徽标：{{<badge text="新" type="tip" />}}（type：note/tip/important/warning/caution/danger/info）

{{<figure src="assets/pic.png" alt="说明" caption="图注写入 figcaption" />}}

{{<image src="assets/light.png" alt="说明" dark="assets/dark.png" light="assets/light.png" />}}
```

- 正文外链由站点配置的 `external_links_class` 自动加类名并显示图标。
- 组件属性：`image`/`figure` 支持少量透传属性（`fetchpriority`、`sizes`、`role`、`aria-label` 等）；
  `figure` 的块形式 body 会作为 HTML 图注输出，调用方需确保内容可信。

## 覆盖与扩展

Zola 按站点 `templates/` → 主题 `templates/` 的顺序解析，站点同名文件即可覆盖。
优先用 `base.html` 提供的 block，而不是复制整份骨架：

| block | 位置 |
| ---- | ---- |
| `head_start` | `<head>` 最前，放站点自有前置 meta；主题 CSP 由 `partials/csp.html` 在其前输出 |
| `head_extra` | 主题 head 之后、分析脚本之前，追加 meta/CSS/脚本 |
| `content_before` / `content_after` | 正文前后 |
| `body_end` | 页脚之后、脚本之前 |
| `toc` | 右栏大纲 |
| `scripts` | 全站脚本之后 |

子模板覆盖时可用 `{{ super() }}` 保留父内容。改样式优先在站点加 `static/css/site.css`
并在覆盖后的 `templates/partials/head.html` 里引入，不要直接改主题子模块。

## 已知取舍

- 不解析 `:::` 容器语法（改用 GitHub alerts 与原生 `<details>`，见上）。
- 没有隐式的“图片下一行 `*说明*`”图注语法（用 `figure` 组件或原生 `<img>`＋`<figcaption>`）。
- 结构化数据用 schema.org 微数据而非 JSON-LD：Zola/Tera 没有 JSON 编码过滤器，
  微数据在 HTML 属性中自动转义，避免手写 JSON 的引号风险。
- 搜索的 `Ctrl+P` / `Ctrl+N` 选择只在 Mac 上生效（与旧站相同）；↑↓ 在所有平台可用。
- 不做 SPA 路由与预取（Zola 是多页应用）。
- 侧栏只内联“当前分组”的子项（旧站 2026-10-30 裁定沿用）：大站每页不必背整本目录；
  其它分组为指向分区页的链接，需要展开的分组可在该分区 `_index.md` 写 `[extra] sidebar = "closed"`。
- 提示块标题由 CSS 变量注入，文案不能含双引号或反斜杠（CI 校验）。

## 开发

```sh
zola build                       # 演示站
zola check --skip-external-links # 链接检查
bash scripts/check-i18n.sh       # 词典键集与模板引用校验
python3 scripts/check-site.py sep-site.toml   # 站点身份契约
python3 scripts/snapshot.py      # 结构片段快照比对（--update 重写）
bash scripts/fixture-build.sh    # 契约 fixture：改名、无站点身份、单语、RTL、组件属性白名单
```

除 Zola 外只需要 bash 与 Python 3.11+（标准库 `tomllib`），不需要 Node、npm 或 Bun。
浏览器级测试（CSP、MathJax、Pagefind、导航屏焦点、3 宽×2 主题布局、axe、零外联）在
站点壳仓的 `tests/quality/`，由壳仓的 Bun/Playwright 质量工作流运行，主题本身不引入 Node 依赖。

演示站内容覆盖了提示块、徽标、图片组件、逐页开关、整页布局与分组折叠，可作为写法参照。

## 信任边界（安全）

主题的安全模型假设：**模板、`sep-site.toml`、`zola.toml`、内容 front matter 与 `i18n/` 由站点维护者控制**；
只有“内容正文”可能来自更宽的作者群。据此划界：

| 输入 | 承载 | 处理 |
| ---- | ---- | ---- |
| 页面/分区正文 | `page.content`、`section.content` | `| safe` 直出（Zola 先解析 CommonMark，原始 HTML 本就允许）；不可信正文等于允许任意 HTML，需在内容流程侧约束作者 |
| `pubinfo`、`figure` 块 body | front matter / 组件 body | `| safe`（已在模板注释标明）；同上 |
| 站点身份 URL | `sep-site.toml` 的 `github`/`edit_base`/`logo`/`og_image`/`nav.url` | 模板直出 `href`/`src`；`check-site.py` 限定 http/https/mailto/tel 或相对路径 |
| i18n 文案 | `static/sep-i18n/*.toml`、站点 `i18n/*.toml` | Tera 自动转义；`head.html` 注入 CSS 变量前由 `check-i18n.sh` 禁止引号/反斜杠/换行 |
| 语言码 | `zola.toml` `[languages.*]` | 参与 `load_data("i18n/" ~ lang ~ ".toml")` 路径拼接；Zola 校验语言码，站点不应写入 `../` |
| 第三方产物 | `static/mathjax/**`、`static/js/littlefoot.js`、`static/fonts/**` | 由 `THIRD-PARTY.lock` + `verify-third-party-lock.py` 钉版；升级时同步更新锁 |

`CSP` 不能替代输出编码：它拦的是“已注入脚本的执行”，不阻止 HTML 注入本身；上表的 `| safe` 边界仍需内容侧自律。

## 许可

BSD-2-Clause。字体为霞鹜文楷 GB、霞鹜文楷等宽 GB 与 Source Sans Pro（均 SIL OFL 1.1，见 `static/fonts/OFL.txt`）；MathJax 为 Apache-2.0；
littlefoot 为 MIT；版面尺寸与若干交互参照既有阅读站主题与 FreeBSD-ask 的主题配置。详见 `NOTICE`。
