# 快速开始：三步部署 GitBook 结构项目

适用：仓库里已有（或即将有）`README.md` + `SUMMARY.md` + 若干 Markdown 与资源。
需要：Git、Zola 0.23.6、Rust stable；可选 Pagefind extended（开启搜索时）。

## 1. 加主题子模块

```sh
git submodule add https://github.com/taophilosophy/zola-sep themes/zola-sep
```

## 2. 生成最小配置与 Pages 工作流

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site init
```

生成：

- `zola.toml`：`base_url`、`title`、`theme = "zola-sep"`、常用 Markdown 设置；
- `.github/workflows/pages.yml`：checkout（含子模块）→ 主题复合 action
  `site-build` → `upload-pages-artifact` → `deploy-pages`。

编辑 `zola.toml` 的 `base_url` 与 `title`；需要品牌/导航/仓库/分享图时，在
`[extra.sep.site]` 下补充（见 [configuration.md](configuration.md)）。

## 3. 构建 / 部署

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --check
```

然后提交推送。GitHub 仓库 **Settings → Pages → Source** 选 **GitHub Actions**。

## GitBook 布局支持

`sepctl site build` 自动识别并暂存：

| 结构 | 识别条件 | 行为 |
| ---- | ---- | ---- |
| 通用 GitBook | 根目录 `.gitbook.yaml` 或 `SUMMARY.md` | `README.md`/`index.md` → `_index.md`；相对 `.md` 链接改写为站内 URL；资源复制到 `static/`；`SUMMARY.md` → `toc.json` |
| SEP-CN 预设布局 | 源目录有 `zh/`+`SUMMARY.md` 与 `en/` | `sep-cn` 规则：多语言镜像、目录份、数学隔离、文献回列等 |
| 普通 Zola | 已有 `content/` | 跳过暂存，直接 `zola build` |

`.gitbook.yaml` 支持 `root`、`structure.readme`、`structure.summary`：
`root: ./docs` 时上述路径相对该目录。GitBook 的 `LANGS.md` 多语言可映射为 Zola
原生 `[languages.*]`；当前 `site build` 的通用暂存以单语言为主，多语言请使用
Zola 的 `.{lang}.md` 文件约定（参考主题演示站 `content/` 与 `docs/guide/reference.md`）。

## 常用参数

```text
sepctl site build [--root DIR] [--source DIR] [--content-out content]
                  [--static-out static] [--site FILE] [--minify]
                  [--skip-pagefind] [--check]
sepctl site init  [--root DIR] [--force]
```

- `--check`：构建后运行站内链接/锚点检查；存在 `tests/deploy-smoke.toml` 时一并运行。
- `--minify`：传给 `zola build --minify`。
- 站点已有 `theme = "..."` 但主题装在其他目录名时，把 `--manifest-path` 指向实际路径，
  工作流里的 `theme-path` 输入同步修改。
