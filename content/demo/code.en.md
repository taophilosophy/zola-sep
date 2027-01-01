+++
title = "Code blocks"
description = "Demonstrates the copy button, language label and inline code provided by the theme."
weight = 50
date = 2026-12-04
[extra]
lang = "en"
+++

This page demonstrates prose code blocks: the theme appends a copy button to every `<pre>`
(the `copy_code` switch, on by default), and the language label reads the `pre` element's
`data-lang` attribute (the site needs `data_attr_position = "pre"` under
`[markdown.highlighting]`; without it only the copy button is shown).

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

Inline code: `zola serve`, `[extra.sep].copy_code = false`.
