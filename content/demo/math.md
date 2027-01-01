+++
title = "演示：公式（构建器标记）"
description = "span.sep-math 是构建器与运行期的契约；本页没有美元符，只能靠类名触发 MathJax。"
weight = 20
date = 2026-12-06

[extra]
lang = "zh"
authors = ["示例作者"]
+++

行内公式：<span class="sep-math">&#92;(x + y&#92;)</span>

显示公式：

<span class="sep-math sep-math-display">&#92;&#91;x_1 + x_2&#92;&#93;</span>

本页文本不包含美元符；如果 `math.js` 仍只认旧类名 `.math-tex`，MathJax 不会加载，公式会保持裸 TeX。
反斜杠写成 HTML 实体，是为了绕开 Markdown 的转义处理；浏览器解码后 MathJax 仍读到 `\(...\)` 与 `\[...\]`。
