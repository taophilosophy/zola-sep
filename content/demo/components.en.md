+++
title = "Alerts, badges and images"
description = "github_alerts blocks, the badge component, figure and dark/light images, external link icons."
weight = 30
[extra]
lang = "en"
+++

Zola's `[markdown] github_alerts = true` makes the parser recognise GitHub-style alerts; the theme only styles
the generated `<blockquote class="markdown-alert-…">` markup.

> [!NOTE]
> A note block, the counterpart of VitePress `::: info`.

> [!TIP]
> A tip block, the counterpart of `::: tip`.

> [!IMPORTANT]
> An important block.

> [!WARNING]
> A warning block.

> [!CAUTION]
> A caution block, the counterpart of `::: danger`.

<details>
<summary>Details block (native HTML)</summary>

The body can contain **Markdown**, lists and links.

</details>

## Badges

Inline badges: {{<badge text="default" type="tip" />}}, {{<badge text="note" type="note" />}},
{{<badge text="important" type="important" small={true} />}}.

## External link icon

A link to [the Zola site](https://www.getzola.org) gets the configured `external_links_class` and the theme
draws the icon with CSS only.

## Images

{{<figure src="demo-pattern.svg" alt="Sample pattern" caption="The figure component: the caption becomes a figcaption and width/height come from get_image_metadata." />}}
