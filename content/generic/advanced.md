+++
title = "进阶"
weight = 2
date = 2026-12-15
+++

## 嵌套目录

把一个页面放进子目录，并给子目录一个 `_index.md`，它就成为分组：

```text
content/generic/
├─ _index.md
├─ intro.md
├─ advanced.md
└─ deep/
   ├─ _index.md
   └─ topic.md
```

## 覆盖顺序

页面级 `[extra].sidebar = false` 可以单独关掉某页的侧栏；
`[extra.sep].sidebar` 是站点级开关。
