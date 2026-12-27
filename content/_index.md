+++
title = "SEP CN 主题"
template = "index.html"
sort_by = "none"
+++

# SEP CN 主题

Zola 版《斯坦福哲学百科全书》阅读站主题。三栏结构对齐既有阅读站：**顶部导航 + 左侧目录 +
正文 + 右侧页内大纲**，配色与阅读功能按 SEP 实现，窄屏另有本地导航条与导航屏。

三套演示站点共用一份模板，只换数据源：`/demo/` 是 SEP 预设（作者、版次、pubinfo、JSON-LD 全开），
`/manual/` 是手写目录，`/generic/` 是零数据的最小形态。

## 主要功能

| 能力 | 说明 |
| ---- | ---- |
| 三栏阅读版式 | 固定侧栏（≥60rem）＋正文（`min(68rem, 100%)`）＋右栏页内大纲（≥80rem）；版心 90/110/130rem 三档 |
| 数据驱动目录 | 侧栏目录由 `toc.*.json` 注入，保留 SUMMARY 顺序、逐语言标题与默认折叠；两套目录（摘要／分类）可切换 |
| 顶栏下拉 | 分组导航用原生 `details`，鼠标悬停展开、点击外部或 `Esc` 关闭，子项命中时整组高亮 |
| 搜索 | Pagefind 构建期索引（中文分词），顶栏入口＋快捷键；索引缺失时不输出入口 |
| 数学 | MathJax 3 按需加载，只有页面真有公式时才拉取字体与 SVG 扩展 |
| 代码块 | 复制按钮、语言标签、`name=` 文件名条；`linenos`／`linenostart`／`hl_lines` 原生支持 |
| 图片 | medium-zoom 轻量缩放；`widths` 可出 `srcset` 与 WebP，SVG 与远端 URL 自动回落单图 |
| 无障碍 | 键盘可达、`prefers-reduced-motion` 尊重系统设置、深浅两套配色都过 WCAG AA 对比度 |
| 安全 | meta CSP 分档（math 关时 `style-src` 只留 `'self'`）、本地 CSS/JS 输出 sha384 SRI |

## 从哪开始

- [演示站点：SEP 预设](@/demo/_index.md)——作者、版次、pubinfo、JSON-LD 的完整形态。
- [组件演示](@/demo/components.md)——提示块、徽标、图片、代码块行号与高亮。
- [配置参考](@/docs/configuration.md)——`[extra.sep]` 的每个键与默认值。
- [参考手册](@/docs/reference.md)——目录结构、i18n、侧栏数据、组件约束与开发命令。

> 非官方主题，与斯坦福大学或《斯坦福哲学百科全书》（SEP）无隶属关系。演示文本均为自写占位内容。
