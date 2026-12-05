+++
title = "Reference"
description = "Section-level sidebar switch demo: sidebar = closed."
template = "section.html"
sort_by = "weight"
weight = 80
[extra]
sidebar = "closed"
+++

This section sets `sidebar = "closed"` in `[extra]`: its sidebar group renders its children but starts
collapsed; the caret expands it and the state is remembered in sessionStorage across pages in the same tab.
