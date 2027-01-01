+++
title = "提示块、徽标与图片"
description = "github_alerts 提示块、badge 徽标、figure 组件、深浅色双图与外链图标。"
weight = 30
date = 2026-12-05
[extra]
lang = "zh"
+++

Zola 的 `[markdown] github_alerts = true` 让解析器识别 GitHub 式提示块，结构由 Zola 产出
（`<blockquote class="markdown-alert-…">`），主题只负责外观。与提示块一一对应：

> [!NOTE]
> 这是 note 提示块。

> [!TIP]
> 这是 tip 提示块，对应 `::: tip`。

> [!IMPORTANT]
> 这是 important 提示块。

> [!WARNING]
> 这是 warning 提示块，对应 `::: warning`。

> [!CAUTION]
> 这是 caution 提示块，对应 `::: danger`。

<details>
<summary>折叠块（原生 details）</summary>

折叠内容可以包含 **Markdown**、列表与链接：

- 第一项
- 第二项

</details>

## 徽标

行内徽标：{{<badge text="默认" type="tip" />}}、{{<badge text="注意" type="note" />}}、{{<badge text="重要" type="important" small={true} />}}。

## 外链图标

指向 [Zola 官网](https://www.getzola.org) 的链接由站点配置的 `external_links_class` 自动加类名，
主题用纯 CSS 画出图标（不需要脚本）。

## 图片

{{<figure src="demo-pattern.svg" alt="示例图案" caption="figure 组件：说明写入 figcaption，宽高由 get_image_metadata 读取以避免加载跳动。" />}}

深浅色双图（两张都输出，按当前主题只显一张）：

{{<image src="demo-pattern.svg" alt="示例图案" dark="demo-pattern.svg" light="demo-pattern.svg" />}}

## 代码块：行号与高亮

`linenos` 由 giallo 原生输出行号（`<span class="giallo-ln">`，自带前导空格按位数补齐），
主题只补样式（复制时不带走行号、右侧一道细线、颜色取次要文字色）：

```rust,linenos,hl_lines=3
fn first() {}
fn second() {}
fn third() {}  // 这一行被 hl_lines=3 高亮
fn fourth() {}
```

`linenostart` 从指定行号起算：

```rust,linenos,linenostart=98
let a = 1;
let b = 2;
```

三位数行号不换行、也不被截断：

```rust,linenos
let very_long_line = some_function_with_a_very_long_name(argument_one, argument_two, argument_three, argument_four);
```

无 `linenos` 的块没有行号（对照组）：

```rust
fn plain() {}
```

