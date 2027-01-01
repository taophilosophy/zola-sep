+++
title = "逐页开关"
description = "演示 [extra] 里的 sidebar / aside / outline / prev / next / edit_link / last_updated 开关。"
weight = 40
date = 2026-12-08
[extra]
lang = "zh"
sidebar = false
aside = false
outline = false
prev = false
next = false
edit_link = false
last_updated = false
+++

本页在 `[extra]` 里关掉了侧栏（`sidebar = false`）、右栏（`aside = false`）、页内大纲（`outline = false`）、
上一篇／下一篇（`prev`／`next` = false）、编辑链接（`edit_link = false`）与更新时间（`last_updated = false`）。

开关对齐页面级 front matter，写在 Zola 页面的 `[extra]` 里；键名随 Zola 用 snake_case。
没有侧栏的文档页用旧站默认的窄列（43rem）居中排版。

## 仍然可用的东西

正文、标题锚点、脚注与搜索结果都不受影响。

## 可覆盖的取值

- `outline`：`false` 关闭；`2` 只取二级；`[2, 4]` 取区间；`"deep"` 取 2–6 级。
- `aside`：`true` / `false` / `"left"`。
- `prev` / `next`：`false` 隐藏；字符串只换文案；`{ text, link, target }` 整个自定义。
- `layout`：`"page"` 去掉侧栏、右栏与文末区（见“整页布局”一页）；`"wide"` 去掉侧栏、右栏与页内大纲，正文列与首页同宽（80vw）。
