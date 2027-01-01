+++
title = "第二章"
weight = 2
date = 2026-12-17
+++

## 外部链接也可入目录

手写目录支持 `href` 指向站外（如工具官网），渲染时自动加 `rel="noopener noreferrer"`
与新窗口提示。

## 链接安全

`javascript:`、`data:`、`vbscript:`、`file:`、`blob:`、`about:` 一律丢弃，
不渲染该条目——数据文件来自构建期，仍按不可信输入处理。
