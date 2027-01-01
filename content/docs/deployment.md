+++
title = "部署"
description = "GitHub Actions 标准部署：可复用工作流、注册复合 action、分支与 Pages 设置。"
weight = 3
date = 2026-11-03
+++

zola-sep 的标准部署是 GitHub Actions：主题仓提供**注册的可复用工作流**与**注册的复合
action**，站点仓库只保留薄调用工作流。不使用手工脚本或本地 hack。

## 本地与 CI 工具链

| 项 | 值 |
| ---- | ---- |
| 站点引擎 | Zola **0.23.6**（`site-build` 与 CI 固定该版本） |
| 维护工具链 | Rust stable 滚动（当前 1.101.0）；`tools/` 为 edition 2024、resolver 3 |
| Windows 工具链 | **LLVM 原生**：`x86_64-pc-windows-gnullvm` + llvm-mingw（clang 驱动 + lld）；**不使用 MSVC 工具链，不引入 GNU 工具**（gcc／binutils／MSYS2） |
| 搜索 | Pagefind **1.6.0** extended（SHA-256 钉值在 workflow `env:` 与 `site-build` action 中同步） |

Windows 本地准备：

```sh
rustup set default-host x86_64-pc-windows-gnullvm
rustup toolchain install stable --profile minimal --component clippy,rustfmt,llvm-tools
# 把 llvm-mingw 的 bin 加入 PATH（钉版 20261104，SHA-256 见 .github/workflows/gates.yml）
```

仓库根 `.cargo/config.toml` 已固定 `x86_64-w64-mingw32-clang` 链接器、`-Wl,/Brepro`、
`-C control-flow-guard`、Linux Full RELRO 与 `CC/CXX/AR_x86_64_pc_windows_gnullvm`；
仓库根 `rust-toolchain.toml` 声明 stable 滚动通道、components 与 gnullvm target；
CI 的 `gates.yml` 在 Windows 腿先切换 default-host 到 gnullvm，再安装钉版 llvm-mingw 并校验
SHA-256。Linux 腿使用默认 stable。

## 仓库互作的注册物

| 注册物 | 引用 | 作用 |
| ---- | ---- | ---- |
| 可复用工作流 | `taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3` | checkout 站点与子模块、可选子模块指针同步、解析 Pages 地址、构建、预算、门禁、上传并部署 Pages |
| 复合 action | `taophilosophy/zola-sep/.github/actions/site-build@v3` | 安装 Zola `0.23.6`、Rust、Pagefind extended（sha256 校验）并运行 `sepctl site build` |
| Pagefind 安装 action | `taophilosophy/zola-sep/.github/actions/install-pagefind@v3` | 下载、sha256 校验并安装 `pagefind_extended` |

`@v3` 是主题仓的**移动主版本标签**（指向最新 3.x 发布提交），由仓库的 Release 工作流
在发布时维护；升级到新的 3.x 版本无需改站点工作流，不要写 `@main`（分支会漂移）。
引用的第三方 action 一律钉 40 位 SHA。

## 站点工作流（薄调用）

`.github/workflows/pages.yml` 由 `sepctl site init` 生成（或手写同形）：

```yaml
name: Deploy site

on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: pages
  cancel-in-progress: false

jobs:
  deploy:
    uses: taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3
    with:
      theme-path: themes/zola-sep
      args: --minify --check
```

**权限**：调用方工作流顶层的 `permissions` 是被调工作流权限的上限，
`pages: write` 与 `id-token: write` 必须授予；启用 `sync-submodules` 时还需
`contents: write`（同步作业要推送指针提交）。只读的 `contents: read` 不写进被调
工作流顶层，`pages: write`/`id-token: write` 只授予部署作业。

## 子模块必须指定 main 分支

内容与主题子模块都在站点仓库里声明；**加主题子模块时必须指定 main 分支**：

```sh
git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep
```

`.gitmodules` 里应看到 `branch = main`：

```toml
[submodule "themes/zola-sep"]
    path = themes/zola-sep
    url = https://github.com/taophilosophy/zola-sep
    branch = main
```

已有子模块用 `git submodule set-branch -b main -- themes/zola-sep` 补上。
省略 `-b main` 会让子模块跟随远端默认 HEAD，更新后可能落在 detached HEAD，
主题版本不可追溯；可复用工作流的同步与校验步骤会拒绝缺少 `branch = main` 的子模块。

## 可复用工作流输入与输出

| 输入 | 类型 | 默认 | 说明 |
| ---- | ---- | ---- | ---- |
| `theme-path` | 字符串 | `themes/zola-sep` | 主题子模块在站点仓库内的路径（本仓库自身部署时为 `.`） |
| `args` | 字符串 | `--minify --check` | 传给 `sepctl site build` 的参数 |
| `sync-submodules` | 布尔 | `false` | 构建前同步子模块指针（仅 `branch = main` 的子模块） |
| `poll-window` | 字符串（分钟） | `0` | 同步作业的轮询窗口；`0` 只检查一次 |
| `poll-interval` | 字符串（秒） | `300` | 轮询窗口内的检查间隔（≥ 1） |
| `site-budgets` | 字符串 | 空 | 若指定（如 `tests/site-budgets.toml`），构建后运行 `sepctl site-metrics` 预算检查 |

输出：`page_url`（部署后的站点地址，来自 `deploy` 作业）。

工作流作业：

1. `sync`（仅 `sync-submodules: true`）：按 `.gitmodules` 逐个子模块读取远端 `main`
   分支头，与当前 gitlink 比较；只有变化才更新指针、提交（信息带 `[skip ci]`
   避免涟漪构建）并推送到默认分支。子模块缺少 `branch = main` 或非 `https://`
   地址时直接失败并提示修复命令。
2. `build`：检出站点仓库与递归子模块 → 校验主题子模块及 `branch = main` →
   `configure-pages` 并解析 `base_url`（`http://` 归一为 `https://`，末尾补 `/`）→
   调用同仓自引用复合 action `$/.github/actions/site-build`（`$/` 解析到主题仓运行提交；传入
   `--base-url`）→ 可选预算 →
   可选站点门禁 → 上传 Pages 产物。
3. `deploy`：`actions/deploy-pages` 发布到 `github-pages` 环境。

## 构建后的可选门禁

- **站内链接与烟雾断言**：`args` 含 `--check` 时 `sepctl site build` 运行站内链接/锚点
  检查（`base_url` 带子路径时强制校验根相对链接前缀）与 `tests/deploy-smoke.toml`；
  失败即构建失败，不进 Pages 产物。
- **站点专属门禁**：站点仓库根目录存在 `tests/deploy-gates.sh` 时在上传前执行，
  失败即红；不存在则跳过。站点把项目专属检查放这里，例如体积预算与内容渲染残留扫描。
- **体积预算**：`site-budgets` 非空时运行
  `sepctl site-metrics --public public --theme <theme-path> --budgets <file>`
  （读取刚构建出的 `public/`；指标写 `reports/metrics.json` 而非 `public/`，避免公开内部数据）。
- **产物清洁与别名页**：`site build` 在 `zola build` 之后、Pagefind 之前删除产物里的
  `toc.*.json` / `sidebar*.json`（只服务构建期 `load_data`，不得发布），并在站点缺少
  `templates/internal/alias.html` 时写入带 `noindex, follow` 与 `canonical` 的跳转脚手架
  （已存在则不覆盖）。`zola.toml` 同时应写
  `ignored_content = ["**/toc.*.json", "**/sidebar*.json"]`（`**/` 不能省，Zola 按完整路径匹配）。

## 定时子模块同步

推送触发时 `poll-window` 保持默认 `0`（只检查一次）。需要定时追踪子模块远端
`main` 推进时，在站点工作流加 `schedule` 触发并开启窗口，例如：

```yaml
on:
  push:
    branches: [main]
  schedule:
    - cron: "17 */6 * * *"
  workflow_dispatch:

jobs:
  deploy:
    uses: taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3
    with:
      sync-submodules: true
      poll-window: "320"
      poll-interval: "300"
```

同步作业在窗口内每 `poll-interval` 秒比对一次，发现指针变化即提交推送并退出，
随后的构建作业检出默认分支最新提交构建。

## Pages 设置与本地验证

1. GitHub 仓库 **Settings → Pages → Source** 选 **GitHub Actions**；
2. 本地等价构建：

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- \
  site build --minify --check
```

3. 推送 `main` 触发部署；运行记录在仓库 Actions 的 Pages 工作流。
   模拟 GitHub Pages 的子路径与地址解析：

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- \
  site build --check --base-url https://<user>.github.io/<repo>/
```

本仓库（主题演示站 + 主题文档）同样走 Pages 工作流：推送 `main` 后
`.github/workflows/deploy-pages.yml` 构建并部署到 <https://taophilosophy.github.io/zola-sep/>，
文档源码在 `content/docs/`（随演示站一起构建，无需单独部署步骤）。
壳仓 `taophilosophy.github.io` 的 `deploy.yml` 通过 `site-build` 复合 action 复用同一套
工具链与构建流程；站点文档（README／SECURITY 与 `docs/` 子模块）随壳仓推送部署。

## 常见问题

- **站内链接 404（子路径站点）**：检查 `zola.toml` 的 `base_url` 是否包含部署子路径
  （如 `https://<user>.github.io/<repo>/`）；模板输出的站内链接经 `sep.href` 按
  `base_url` 归一，`--check` 会报“缺少 base 路径前缀”。
- **子模块漂移或 detached HEAD**：`.gitmodules` 里该子模块缺少 `branch = main`；
  用 `git submodule add -b main ...` 重新加入，或
  `git submodule set-branch -b main -- <path>`。
- **发布后仍是旧内容**：确认 Pages Source 是 **GitHub Actions**，并看同步作业是否把
  子模块指针推进到新提交（以及是否因 `sync-submodules: false` 而跳过）。
- **工作流权限不足**：调用方 `permissions` 缺 `pages: write` 或 `id-token: write`
  （部署失败），或缺 `contents: write`（`sync-submodules` 推送失败）。
- **搜索无结果**：Pagefind 装成了标准版（不带 extended）；按 `site-build` 的版本与
  sha256 重新安装 extended 构建。
- **CSP 拦截资源**：站点开了 `[extra.sep.csp = true]` 时，第三方脚本/样式/字体必须加入
  `allowed_schemes`/`csp_extra` 或在主题侧自托管；不要关闭 CSP 作为绕过。
