+++
title = "关于本主题"
description = "主题定位、结构与非官方声明。"
weight = 90
[extra]
lang = "zh"
+++

# 关于本主题

SEP CN 主题是 Zola 版的 SEP 阅读站主题。结构对齐既有 VitePress 站点：顶部导航、左栏全站目录、正文、右栏页内 TOC；配色与阅读功能按 SEP 实现。

## 定位

- 主题只负责呈现，不读取内容仓的 `zh/`、`en/`、`baseline/` 或 `SUMMARY.md`。
- 数据由内容仓的构建器注入 front matter：`lang`、`version`、`authors`、`pubinfo`。
- 搜索使用 Pagefind；数学使用 MathJax 按需加载；主题不提供中英对照面板。

## 非官方声明

本主题与斯坦福大学或《斯坦福哲学百科全书》无隶属关系，不使用 SEP 徽标或官方视觉资产。演示文本均为自写占位内容。

## 许可

主题代码以 BSD-2-Clause 发布；字体、Pagefind、MathJax 的许可见 `NOTICE`。
