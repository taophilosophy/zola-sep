+++
title = "Per-page switches"
description = "Demonstrates the sidebar / aside / outline / prev / next / edit_link / last_updated switches in [extra]."
weight = 40
date = 2026-12-08
[extra]
lang = "en"
sidebar = false
aside = false
outline = false
prev = false
next = false
edit_link = false
last_updated = false
+++

This page turns off the sidebar (`sidebar = false`), the aside (`aside = false`), the in-page outline
(`outline = false`), the prev/next pager, the edit link and the last-updated line through `[extra]`.

## Still available

Body text, heading anchors, footnotes and search results are unaffected.

## Accepted values

- `outline`: `false`, `2`, `[2, 4]` or `"deep"`.
- `aside`: `true`, `false` or `"left"`.
- `prev` / `next`: `false`, a string to override the label, or `{ text, link, target }`.
- `layout`: `"page"` drops the sidebar, aside and footer (see the layout page); `"wide"` drops the sidebar, aside and outline, and widens the content column to the homepage's 80vw.
