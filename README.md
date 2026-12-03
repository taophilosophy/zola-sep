# SEP CN 主题（zola-sep）

Zola 版的 SEP-CN 阅读站主题。结构对齐既有 VitePress 站点：**顶部导航 + 左栏全站目录 + 正文 + 右栏页内 TOC**；配色与阅读功能按 SEP 实现。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。本仓库不包含 SEP 正文、译文或图片；演示内容均为自写占位文本。

## 结构

```text
┌──────────────────────────────────────────────────────────────┐
│  SEP CN 主题        首页   演示   GitHub      搜索  深浅色  │
├──────────────┬──────────────────────────────┬────────────────┤
│  全站目录     │  题区横幅                     │  本页目录       │
│  卷 / 章      │  标题 / 作者 / pubinfo        │  h2 / h3       │
│  当前项高亮   │  正文                         │  滚动高亮       │
│              │  版本钉                       │                │
├──────────────┴──────────────────────────────┴────────────────┤
│  页脚：品牌 / 链接 / 许可 / 非官方声明                       │
└──────────────────────────────────────────────────────────────┘
```

窄屏（≤960px）左栏变为抽屉；≤1280px 右栏隐藏，正文占满。

## 功能

| 功能 | 说明 |
| ---- | ---- |
| 三栏布局 | 顶栏、左栏目录、右栏 `page.toc`，与 VitePress 阅读站一致 |
| SEP 配色 | 羊皮纸底 `#F2ECE8`、cardinal 红 `#8C1515`、题区横幅、页脚版本钉 |
| 深浅色 | `data-theme` + localStorage；默认跟随系统 |
| 搜索 | Pagefind 1.6 扩展版，按需加载；中文分词；索引缺失时给出提示 |
| 数学 | MathJax 4.x 按需加载（`/mathjax/tex-svg.js`），不进首屏 |
| 版本钉 | 读取 `extra.version`，展示首发、实质修订、存档版与 SHA-256 前缀 |
| 长文优化 | 视口外段落 `content-visibility: auto`；打印样式完整展开 |

## 快速开始

把主题作为 git submodule 放进内容仓：

```sh
git submodule add https://github.com/taophilosophy/zola-sep themes/zola-sep
git submodule update --init --recursive
```

在内容仓 `zola.toml` 中启用：

```toml
theme = "zola-sep"

[extra]
brand = "SEP CN 主题"
tagline = "Zola 版 SEP 阅读站主题"
github = "https://github.com/taophilosophy/SEP-CN"

[[extra.nav]]
text = "首页"
url = "/"

[[extra.nav]]
text = "分类目录"
url = "/mu-lu-s/"

[extra.sep]
show_toc = true
```

内容目录按 Zola section 组织；卷/章由 `_index.md` 形成层级，左栏据此递归渲染。词条页的 front matter 见下节。主题不提供中英对照面板。

## 数据契约

主题只读 front matter 与 Zola section 树，**不读**内容仓的 `zh/`、`en/`、`baseline/`、`SUMMARY.md`。

| 字段 | 类型 | 用途 |
| ---- | ---- | ---- |
| `title` | string | 页面标题、目录、`<title>` |
| `description` | string | 摘要与 meta description |
| `[extra].lang` | `"zh"` / `"en"` | `<html lang>`、字体与标点策略、版本钉文案 |
| `[extra].authors` | array | 题区作者行 |
| `[extra].pubinfo` | string（可含 HTML） | 题区斜体 pubinfo |
| `[extra.version].source_url` | string | 版本钉原文链接 |
| `[extra.version].edition` | string | 存档版名 |
| `[extra.version].first_published` | string | 首发日期 |
| `[extra.version].substantive_revision` | string | 实质修订日期 |
| `[extra.version].sha256` | string | 源 HTML 的 SHA-256；主题只显示前 12 位 |

## 搜索

主题只提供 Pagefind 前端；索引在构建后生成：

```sh
zola build
pagefind --site public --exclude-selectors "header, footer, .sep-toc, .sep-sidebar"
```

搜索按钮按需 `import('/pagefind/pagefind.js')`，不生成索引时会在面板内提示。不要启用 Zola 内置 `build_search_index`：预编译 Zola 0.23.6 不支持 `zh`，且单文件索引不适合 4,000+ 页。

## 数学

主题在检测到 `$…$` 或 `.math-tex` 时加载 `BASE_URL/mathjax/tex-svg.js`。内容仓需把 MathJax 4.1.3 的 `tex-svg.js` 放到 `static/mathjax/`（或等价路径）。正文中的 `$` 与 `_` 建议由内容仓的构建器保护，避免被 Markdown 解析器吞掉。

## 本地开发

```sh
zola serve
```

演示站即本仓库根目录：`zola.toml` + `content/demo/`。改模板与 CSS 后刷新即可。

## 目录结构

```text
.
├─ theme.toml
├─ zola.toml                 # 演示站配置；作为主题使用时由内容仓配置覆盖
├─ templates/
│  ├─ base.html
│  ├─ index.html
│  ├─ section.html
│  ├─ page.html
│  ├─ 404.html
│  ├─ macros/{sidebar,toc}.html
│  └─ partials/{head,header,sidebar,toc,entry-meta,version-pin,footer,search}.html
├─ static/
│  ├─ css/{tokens,base,layout,components,print}.css
│  └─ js/{theme,nav,toc,search,math}.js
└─ content/demo/             # 自写占位文本
```

## 版本

`v0.1.0`：结构骨架、SEP 配色、版本钉、Pagefind 搜索入口、MathJax 按需加载。**不做中英文比较阅读**（2026-12-03 用户裁定）；后续只做单语阅读版式与打印细化。

## 许可

主题代码以 **BSD-2-Clause** 发布，见 `LICENSE`；第三方材料与字体许可见 `NOTICE`。SEP 英文原文与译文为 CC BY-NC-SA 4.0，版权归原作者与 SEP 所有。
