+++
title = "快速开始"
description = "三步把 GitBook 或已有 Zola 站点部署到 GitHub Pages。"
weight = 1
date = 2026-11-01
+++

适用：仓库里已有（或即将有）`README.md` + `SUMMARY.md` + 若干 Markdown 与资源，
或已有 Zola `content/`。三步完成：加主题子模块 → 生成最小配置与 Pages 工作流 →
本地构建并推送部署。

## 0. 环境与工具链

| 工具 | 要求 | 说明 |
| ---- | ---- | ---- |
| Git | 任意现行版本 | 子模块必须 `branch = main` |
| Zola | **0.23.6**（Tera 2） | 预编译二进制即可 |
| Rust | stable 滚动（当前 1.101.0） | 只维护/构建 `sepctl` 时需要；`tools/` 为 edition 2024 |
| Pagefind | 1.6.0 **extended** | 可选；`site build` 检测到 `pagefind` 在 PATH 时自动建索引 |

Windows 本地维护工具链为 **LLVM 原生**（见 SEP-CN 仓 ADR-0134）：`x86_64-pc-windows-gnullvm`
+ [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)（clang 驱动 + lld），**不使用 MSVC
工具链，不引入 GNU 工具**（不装 gcc/binutils/MSYS2）。准备命令：

```sh
rustup set default-host x86_64-pc-windows-gnullvm
rustup toolchain install stable --profile minimal --component clippy,rustfmt,llvm-tools
# 再把 llvm-mingw 的 bin 目录加入 PATH（钉版 20261104，SHA-256 见 .github/workflows/gates.yml）
```

Linux/macOS 直接用默认 stable 即可。GitHub Actions 部署时会自动安装 Zola、Rust 与
Pagefind extended（按需），无需在站点仓库里预装。

## 1. 加主题子模块（必须指定 main 分支）

```sh
git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep
```

`-b main` 会把 `branch = main` 写进 `.gitmodules`。**不要省略**：省略时子模块跟随远端
默认 HEAD，更新后可能落在 detached HEAD，主题与部署工作流会发生不可预期的漂移。
核对 `.gitmodules` 应为：

```toml
[submodule "themes/zola-sep"]
    path = themes/zola-sep
    url = https://github.com/taophilosophy/zola-sep
    branch = main
```

## 2. 生成最小配置与 Pages 工作流

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site init
```

生成：

- `zola.toml`：`base_url`、`title`、`theme = "zola-sep"`、常用 Markdown 设置；
- `.github/workflows/pages.yml`：薄调用主题仓注册的可复用工作流
  `taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3`（内部检出站点与子模块、
  解析 Pages 地址、调用同仓自引用复合 action `$/.github/actions/site-build`
  构建，再上传与部署 Pages）。生成的工作流顶层带 `pages: write` 与 `id-token: write`——
  调用方 `permissions` 是被调工作流权限的上限，缺任一项部署会失败。

编辑 `zola.toml` 的 `base_url` 与 `title`；需要品牌、导航、仓库、编辑入口、分享图时，
在 `[extra.sep.site]` 下补充（见[配置参考](@/docs/configuration.md)）。

`base_url` 必须写站点最终的完整地址：部署在 Project Pages 子路径时包含子路径，
例如 `https://taophilosophy.github.io/zola-sep/`；用户站点 `<user>.github.io/<repo>/`
同理。主题按 `base_url` 输出站内链接，`--check` 会在 `base_url` 带子路径时强制检查
根相对链接是否带该前缀，缺前缀即报错（否则浏览器会把它解析到域名根而 404）。

## 3. 构建 / 部署

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --check
```

然后提交推送。GitHub 仓库 **Settings → Pages → Source** 选 **GitHub Actions**。
推送 `main` 即构建并部署；工作流输入与定时同步见
[部署](@/docs/deployment.md)。

`site build` 依次完成：按布局暂存（GitBook／SEP-CN／普通 Zola）→ `zola build`（可 `--minify`）
→ 清理构建期 JSON（`toc.*.json`／`sidebar*.json`）→ Pagefind 索引（检测到 `pagefind` 时）→
首图 `loading` 优化 → `--check` 下的站内链接/锚点检查与 `tests/deploy-smoke.toml` 烟雾断言。

## 4. 本地验证（维护主题或站点时）

```sh
# 站点侧（在站点仓库根）
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --check
zola check --skip-external-links

# 主题侧（在本主题仓库根）
cargo test --locked --manifest-path tools/Cargo.toml --workspace
cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets -- -D warnings -D unsafe_code
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg linux --run --except browser
```

Windows 上最后一条改用 `--leg windows`（同一份 `tools/gates.toml` 门禁清单）；浏览器级
检查需要本机 Chrome/Chromium（`sepctl browser --target local --build --fail-on serious`）。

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
Zola 的 `.{lang}.md` 文件约定（参考演示站 `content/` 与[GitBook 布局](@/docs/gitbook.md)）。

## 常用参数

```text
sepctl site build [--root DIR] [--source DIR] [--content-out content]
                  [--static-out static] [--site FILE] [--minify]
                  [--skip-pagefind] [--check]
sepctl site init  [--root DIR] [--force]
```

- `--check`：构建后运行站内链接/锚点检查（含 `base_url` 子路径前缀校验）；
  存在 `tests/deploy-smoke.toml` 时一并运行。
- `--minify`：传给 `zola build --minify`。
- `--skip-pagefind`：不运行 Pagefind（未安装或只要静态产物时）。
- 站点已有 `theme = "..."` 但主题装在其他目录名时，把 `--manifest-path` 指向实际路径，
  工作流里的 `theme-path` 输入同步修改。

继续读：[配置参考](@/docs/configuration.md) ·
[部署](@/docs/deployment.md) ·
[GitBook 布局](@/docs/gitbook.md) ·
[参考手册](@/docs/reference.md) ·
[标准基线](@/docs/standards.md)
