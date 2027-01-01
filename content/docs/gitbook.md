+++
title = "GitBook 布局"
description = "GitBook、SEP-CN 预设布局与普通 Zola 站点的暂存规则。"
weight = 4
date = 2026-11-04
+++

`sepctl site build` 在 `zola build` 之前自动识别源布局并暂存到 `content/` 与 `static/`。
源文件不被改写；暂存是幂等的，重复构建得到同一结果。

## 三种布局

| 布局 | 识别条件 | 暂存行为 |
| ---- | ---- | ---- |
| 通用 GitBook | 根目录 `.gitbook.yaml` 或 `SUMMARY.md` | `README.md`/`index.md` → `_index.md`；相对 `.md` 链接改写为站内 URL；资源复制到 `static/`；`SUMMARY.md` → `toc.json` |
| SEP-CN 预设布局 | 源目录有 `zh/SUMMARY.md` 与 `en/` | `sep-cn` 规则：多语言镜像、目录份、数学隔离、文献回列等 |
| 普通 Zola | 已有 `content/` | 不暂存，直接 `zola build` |

## 通用 GitBook

`.gitbook.yaml` 支持 `root`、`structure.readme`、`structure.summary`：`root: ./docs`
时上述路径相对该目录。`SUMMARY.md` 的层级与顺序生成 `toc.json` 侧栏；未列入 SUMMARY 的
Markdown 页仍会生成页面，只是不进入目录。

- 相对 `.md` 链接改写为站内 URL（URL 路径按暂存后的页面路径计算）；
- 被引用的资源复制到 `static/`，链接相应改写；
- 页面日期可来自文件或 Git 提交时间；
- 多语言使用 Zola 的 `.{lang}.md` 约定，或把 GitBook 的 `LANGS.md` 映射为 Zola 原生
  `[languages.*]`；当前 `site build` 通用暂存以单语言为主。

## SEP-CN 预设布局

源目录是 `docs/zh`（默认语言）与 `docs/en`（英文镜像），`README.md`、`SUMMARY.md`、
`html/`、`images/` 等按其约定放置。`preset = "sep-cn"` 启用词条语义（作者/版次/pubinfo/
JSON-LD 结构化数据/预设文案）：带 `[extra.version]` 或 `[extra].scholarly` 的词条页输出
`ScholarlyArticle`，目录页等输出 `WebPage`；通用文档站保持默认空字符串。

页面渲染转换（剥离重复首发/修订/作者行、文献回列、参考链接本地化等）由 `site build`
的 `sep-cn` 预设层完成，不改源文件；`html/` 原始副本保持冻结。

## 子模块

内容与主题可以作为子模块挂在部署仓里。加主题子模块时必须指定 main 分支：

```sh
git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep
```

`.gitmodules` 里确认 `branch = main`。部署工作流（`sync-submodules: true`）按子模块远端 `main` 头判断
指针变化，只有变化才提交并推送指针提交（带 `[skip ci]`）。

## 本地构建与检查

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --check
```

`--check` 运行站内链接/锚点检查（`base_url` 带子路径时强制前缀）与可选的
`tests/deploy-smoke.toml` 烟雾断言；`--skip-pagefind` 跳过 Pagefind 索引。
Windows 本地维护工具链为 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw（不用 MSVC、
不引入 GNU 工具），准备步骤见[参考手册](@/docs/reference.md)的“工具链与版本”。
