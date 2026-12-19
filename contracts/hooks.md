# 主题内容钩子契约（v1）

* 适用：`zola-sep` 主题与站点内容构建器（如 SEP-CN 壳仓的 `sep-site-builder`）之间的 DOM 钩子。
* 状态：2.0（2026-12-20，配合 specs/081 与 ADR-0130）。
* 约束：站点构建器可以在正文 Markdown 中注入下列类名与属性；主题 CSS/JS 依赖它们。
  这些是主题公开 API 的一部分，修改类名属于主题主版本破坏性变更（走 `MIGRATION-*.md`）。

## 1 数学公式隔离

构建器把会被 Markdown 解析器破坏的数学区包成：

```html
<span class="sep-math">…</span>
<span class="sep-math sep-math-display">…</span>
```

* `sep-math`：行内公式容器；`sep-math-display`：显示公式（块级）容器。
* 主题 `static/js/math.js` 以 `.sep-math` 作为“需要加载 MathJax”的直接证据；
  纯 `$…$` 仅作无构建器站点的运行期兜底。
* 公式内的 Markdown 敏感字符由构建器写成数字实体（浏览器解码后 MathJax 读到原字符）。

## 2 参考文献与回链

构建器在 `References` ／ `参考文献` 标题下输出：

```html
<div class="sep-bibliography-marker"></div>
...
<a class="sep-bib-backref" data-key="<bib-key>" href="#">↩</a>
```

* `.sep-bibliography-marker`：分隔标题与文献列表的标记元素；主题 `layout.css` 用
  `+ ul` 选择器样式整份文献表。
* `.sep-bib-backref[data-key]`：文献条目的“回到原文引用”链接（`data-key` 是脚注 key）。
  主题 `footnotes.js` 运行时把 `href` 改写成 `#fr-<key>-1`（Zola 生成的脚注引用 id），
  并把 `aria-label` 设为当前语言 i18n 的 `footnote_back`（构建器不写 aria 文案）。
* `aria-label` 不得由构建器写死；缺省时由主题脚本补齐。

## 3 Pagefind 正文边界

主题页面模板在正文容器输出 `data-pagefind-body`：

```html
<div class="sep-entry-body" data-pagefind-body>…</div>
```

* Pagefind 与主题搜索只索引带该属性的正文；标题/侧栏/导航标 `data-pagefind-ignore`。
* 主题提供的产物步骤（`sepctl eager-first-image`）以该属性定位每页正文，把第一张图的
  `loading="lazy"` 改为 `loading="eager"`（Chrome LazyLoadImageIssue）。

## 4 侧栏与 TOC 数据钩子

TOC v1（`specs/079-theme-generalization/contracts/toc.md`）由站点构建器直出：

* `toc.doc.<doc_key>[.<lang>].json`：原版/SUMMARY 目录；
* `toc.catalog.<doc_key>[.<lang>].json`：分类目录（存在时出现切换按钮）；
* 节点 `title` 为空且有 `key` 时，主题按 `i18n[<key>]` 解析标题（例如构建器写
  `key = "extra_entries"` 表示“未列入目录的页面”）；构建器不写本地化文案。

## 5 变更登记

| 日期 | 变更 | 兼容性 |
| ---- | ---- | ---- |
| 2026-12-20 | 建立本契约；`sep-bib-backref` 的 `aria-label` 移交主题脚本；TOC 分组 key 本地化规则 | 2.0 兼容（新增） |
