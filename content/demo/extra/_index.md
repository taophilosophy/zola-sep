+++
title = "资料夹"
description = "演示 section 级侧栏开关：sidebar = closed。"
template = "section.html"
sort_by = "weight"
weight = 80
[extra]
sidebar = "closed"
+++

这个分区的 `[extra]` 写了 `sidebar = "closed"`：侧栏里它的分组会渲染子项但默认折叠，
点折叠按钮可展开，状态记在 sessionStorage（同一标签页内翻页保持）。
