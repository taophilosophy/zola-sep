+++
title = "Sample Entry: Reading Layout"
description = "A demo page for the three-column reading layout."
weight = 11
[extra]
lang = "en"
authors = ["Demo Author"]
pubinfo = "First published 2026-12-03; demo text, not SEP content"
[extra.version]
source_url = "https://plato.stanford.edu/"
edition = "demo edition"
first_published = "2026-12-03"
substantive_revision = "2026-12-03"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
+++

# Sample Entry: Reading Layout

This is a placeholder entry for checking the three-column layout, heading hierarchy, paragraph rhythm, footnotes, and the right-hand table of contents. It contains no text from the Stanford Encyclopedia of Philosophy.

## Three columns

The top bar holds the brand, site links, and search. The left column holds the volume and entry tree. The right column holds only the current page's headings. The reading column is capped at roughly 760px so long-form text does not stretch indefinitely.

### Left column

The left column expands recursively from the Zola section tree. Volumes, chapters, and entries are levels of the same tree; the current entry is marked with a left rule and a soft background.

### Right TOC

The right column reads `page.toc` and shows level-two headings and below. The active section is chosen from heading positions in the viewport, not from a scroll ratio.

## Header and metadata

The entry header is a banner, title, author line, and pubinfo. The banner uses SEP's soft panel colour; a hairline closes the metadata block. Author and pubinfo are optional fields.

## Version pin

The version pin above the footer shows first publication, substantive revision, archive edition, and a SHA-256 prefix. It makes the source version a visible fact.

## Footnotes and references

Footnote numbering should match the source, and definitions should follow first-reference order.[^note-1]

[^note-1]: A demo footnote for checking numbering and back-links.

## Summary

If this page does not overflow the three-column layout, the right TOC highlights correctly, and the left column collapses on narrow screens, the structural goal is met.
