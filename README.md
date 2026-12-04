# SEP CN 主题（zola-sep）

Zola 版 SEP-CN 阅读站主题。结构对齐既有 SEP-CN 阅读站：**顶部导航 + 左栏全站目录 + 正文 + 右栏页内 TOC**；配色与阅读功能按 SEP 实现。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。本仓库不包含 SEP 正文、译文或图片；演示内容均为自写占位文本。

## 功能

| 功能 | 说明 |
| ---- | ---- |
| 三栏布局 | 顶栏、左栏目录、右栏 `page.toc`；窄屏左栏变抽屉，≤1280px 右栏隐藏；正文列 `min(75vw, 1200px)`（037 裁定沿用） |
| SEP 配色 | 羊皮纸底 `#F2ECE8`、cardinal 红 `#8C1515`；`data-theme` 深浅色，localStorage 记忆 |
| 原生多语言 | 依赖 Zola `[languages]`；`lang` 决定 `<html lang>` 与结构文案；顶栏含语言切换 |
| 内置资源 | MathJax `tex-svg.js`、LXGW WenKai Screen（97 个 unicode-range 子集）、littlefoot 全部在 `static/`，不依赖 CDN |
| 脚注 | Zola GitHub 式脚注 → 主题内 DOM 适配 → littlefoot 气泡；无 JS 时回退为文末脚注 |
| 题区元信息 | 作者、`extra.version` 的译自/镜像说明、首发、实质修订按序排在标题下；右栏 TOC 只取 2–3 级 |
| 文末区 | 对齐 VitePress VPDocFooter：编辑此页、翻译项目最后更新、上一篇/下一篇（Zola `page.lower`/`page.higher`） |
| 搜索 | Pagefind 按需加载；`data-pagefind-body` 限定索引范围，`data-pagefind-filter="lang:<code>"` 按语言过滤；Ctrl/⌘+K 与 `/` 打开，结果支持方向键与回车 |
| 长文优化 | 视口外段落 `content-visibility: auto`；打印样式完整展开 |

## 目录结构

```text
zola-sep/
├─ theme.toml
├─ templates/
│  ├─ base.html  index.html  page.html  section.html  404.html
│  ├─ components.html          # Tera v2 组件：sidebar、toc
│  ├─ anchor-link.html
│  └─ partials/                # head/header/sidebar/toc/footer/search/entry-*
├─ static/
│  ├─ css/{fonts,tokens,base,layout,components,littlefoot,print}.css
│  ├─ js/{theme,nav,toc,search,math,footnotes,littlefoot}.js
│  ├─ fonts/                   # LXGW WenKai Screen 子集 + OFL.txt
│  └─ mathjax/tex-svg.js
├─ content/                    # 演示站内容（安装主题时不复制）
└─ zola.toml                   # 演示站配置
```

## 安装

```sh
git submodule add https://github.com/taophilosophy/zola-sep themes/zola-sep
```

```toml
# zola.toml
theme = "zola-sep"
default_language = "zh"

[markdown]
bottom_footnotes = true
insert_anchor_links = "right"

[[extra.nav]]
key = "nav_home"
path = "@/_index.md"
```

## 配置

| 键 | 必填 | 说明 |
| ---- | ---- | ---- |
| `[languages.<code>].title/description` | 是 | 每语言站点名与描述（`config.title` 随语言变化）；**不要再设顶层 `title`**，否则与默认语言冲突 |
| `[translations]` | 是 | 默认语言的结构文案；其他语言放 `[languages.<code>.translations]` |
| `[extra].brand` | 否 | 顶栏与页脚站点名，缺省取 `config.title` |
| `[extra].tagline` | 否 | 页脚副标题 |
| `[extra].github` | 否 | 页脚 GitHub / Issues / LICENSE 链接前缀 |
| `[extra].edit_base` | 否 | “在 GitHub 编辑此页”前缀，与 `extra.source` 拼接 |
| `[extra].nav[]` | 否 | `key`（翻译键）或 `text`；`path`（`@/` 页）或 `url`；`langs = ["zh"]` 限定语言 |
| `[extra.sep].show_toc` | 否 | 是否渲染右栏 TOC |

主题需要的翻译键：`skip menu topnav language search theme_toggle catalog toc subsections entries site theme issues license home footer_note footer_disclaimer search_placeholder search_hint search_foot close updated authors edit_page version_translated version_mirror first_published substantive_revision`，以及站点导航用到的 `nav_*`。缺键会让 `trans()` 报错，默认语言与各译文语言都要定义。

## 内容约定（GitBook 兼容）

- `README.md` → section 首页；`SUMMARY.md` 只作目录顺序来源，不发布。
- `<dir>/<slug>.md` → `/<dir>/<slug>/`；`zh` 为默认语言，`en` 输出在 `/en/`。
- 词条 front matter：

```toml
+++
title = "…"
template = "page.html"
[extra]
lang = "zh"
source = "zh/a/abduction.md"
authors = ["Douven, Igor"]
[extra.version]
source_url = "https://plato.stanford.edu/entries/abduction/"
edition = "Winter 2025"
first_published = "2011年3月9日"
substantive_revision = "2025年6月18日"
sha256 = "…"
+++
```

## 覆盖与扩展

Zola 按站点 `templates/` → 主题 `templates/` 的顺序解析，站点同名文件即可覆盖。改样式优先在站点加 `static/css/site.css` 并在 `templates/partials/head.html` 覆盖后引入，不要直接改主题子模块。

## 开发

```sh
zola build      # 构建演示站
zola check      # 链接检查
zola serve      # 本地预览
```

## 许可

BSD-2-Clause。字体为 LXGW WenKai Screen（SIL OFL 1.1，见 `static/fonts/OFL.txt`）；MathJax 为 Apache-2.0；littlefoot 为 MIT。详见 `NOTICE`。
