+++
title = "代码块"
description = "演示代码块的复制按钮、语言标签与行内代码；脚本与样式均由主题提供。"
weight = 50
date = 2026-12-04
[extra]
lang = "zh"
+++

本页演示正文代码块：主题给每个 `<pre>` 追加复制按钮（`copy_code` 开关，默认开启），
语言标签读 `pre` 的 `data-lang`（需站点在 `[markdown.highlighting]` 设
`data_attr_position = "pre"`；未配置时只显示复制按钮）。

## Python

```python
def greet(name: str) -> str:
    return f"hello {name}"
```

## Shell

```sh
zola build
zola check --skip-external-links
```

行内代码：`zola serve`、`[extra.sep].copy_code = false`。
