+++
title = "通用文档示例"
template = "section.html"
sort_by = "weight"
+++

这一节演示**零数据文件**的通用模式：侧栏完全由 Zola 的 section 树生成，
不需要 `toc.json`，也不需要任何构建期工具。按目录层级与 `weight` 排序。

`weight` 越小越靠前；同一个页面在不同语言可以各自排序。
