# zola-sep：开箱即用的 Zola 文档主题

一个通用 Zola 文档/阅读站主题：三栏阅读布局、左栏目录、右栏页内大纲、多语言、
深色模式、Pagefind 搜索、MathJax 数学与无障碍支持。SEP 词条语义以预设置
（`preset = "sep-cn"`）可选启用；默认零 SEP 耦合。

- 演示：<https://taophilosophy.github.io/zola-sep/>
- 最低要求：**Zola 0.23.6**（Tera 2）；构建工具 `sepctl` 需要 Rust stable（Windows 为 LLVM 原生 `x86_64-pc-windows-gnullvm` + [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)，不用 MSVC、不引入 GNU 工具；见 `.cargo/config.toml` 与 `rust-toolchain.toml`）
- 非官方主题，与斯坦福大学 / 《斯坦福哲学百科全书》无隶属关系

## 特性（常用）

- 三栏布局、固定侧栏、页内大纲、本地导航条、移动端抽屉与导航屏
- 原生多语言（`dir`/RTL、`hreflang`、语言切换）；侧栏可由 `SUMMARY.md`/手写
  `toc.json`/section 树驱动
- Pagefind 搜索（按需加载，需安装 extended 构建）、MathJax 4 数学（自托管字形）
- 深/浅色主题跟随系统；无障碍：跳过链接、焦点陷阱、`aria-current`、键盘可滚动宽表
- 内容组件：`badge`、`image`、`figure`；GitHub 提示块 `> [!NOTE]` 等
- SCSS 样式源（`sass/css/`，Zola 内置 grass 构建期压缩输出）、Atom + RSS 摘要 feed
- 本地 CSS/JS + SRI（可选）、meta CSP（可选）、字体自托管、零 Node 构建依赖
- 选项齐全的 `sepctl` 工具：`site build`（GitBook 暂存 + Zola + Pagefind）、
  `site init`、`browser`、`linkcheck`、`smoke`、`a11y`/axe、`i18n`、`theme-contract`

## 站内文档

- 快速开始：<https://taophilosophy.github.io/zola-sep/docs/quickstart/>
- 配置参考：<https://taophilosophy.github.io/zola-sep/docs/configuration/>
- 部署：<https://taophilosophy.github.io/zola-sep/docs/deployment/>
- GitBook 布局：<https://taophilosophy.github.io/zola-sep/docs/gitbook/>
- 参考手册：<https://taophilosophy.github.io/zola-sep/docs/reference/>
- 标准基线：<https://taophilosophy.github.io/zola-sep/docs/standards/>

文档源码在 [`content/docs/`](content/docs/)（随站点一起构建）。

## 三步部署 GitBook 结构项目

```sh
# 1. 加主题子模块——必须指定 main 分支
git submodule add -b main https://github.com/taophilosophy/zola-sep themes/zola-sep
# 2. 生成最小配置与 GitHub Pages 工作流（已存在则不覆盖）
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site init
# 3. 本地构建或推送部署
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --check
git add . && git commit -m "docs: zola-sep site" && git push
```

**子模块必须写 `branch = main`**：`git submodule add -b main` 会把 `branch = main` 写进
`.gitmodules`；已有子模块用 `git submodule set-branch -b main themes/zola-sep` 补上。
省略时子模块跟随远端默认 HEAD，更新后可能落在 detached HEAD，主题版本不可追溯，
可复用工作流的子模块同步也会拒绝缺少 `branch = main` 的子模块。

`site init` 生成 `zola.toml`（`base_url`、`title`、`theme = "zola-sep"` 与常用 Markdown
设置）和薄调用工作流 `.github/workflows/pages.yml`：

```yaml
permissions:
  contents: read
  pages: write
  id-token: write
jobs:
  deploy:
    uses: taophilosophy/zola-sep/.github/workflows/deploy-pages.yml@v3
    with:
      theme-path: themes/zola-sep
      args: --minify --check
```

`@v3` 是主题仓的移动主版本标签（指向最新 3.x 发布提交）。工作流内部检出站点仓库与
子模块、解析 Pages 地址、调用同仓自引用复合 action `$/.github/actions/site-build`
（安装 Zola 0.23.6、Rust、Pagefind extended 并按 sha256 校验，再运行 `sepctl site build`），
最后上传并部署 Pages。GitHub 仓库 **Settings → Pages → Source** 选 **GitHub Actions**。
完整输入（`sync-submodules`、`poll-window`、`site-budgets` 等）与排障见
[部署文档](content/docs/deployment.md)。

`site build` 自动识别：

- **GitBook 结构**（`.gitbook.yaml` / `SUMMARY.md` / `README.md`）：暂存为 Zola
  `content/`，生成 `toc.json`，复制资源并改写相对 `.md`/资源链接；
- **SEP-CN 布局**（`docs/zh` + `docs/en` + `SUMMARY.md`）：使用 `sep-cn` 预设规则；
- **普通 Zola 站点**：直接 `zola build`。

构建后自动运行 Pagefind（若已安装）、首图去 `loading=lazy`、`--check` 下运行
站内链接/锚点检查（`base_url` 带子路径时强制校验前缀）与可选 `tests/deploy-smoke.toml`。

## 配置

新站点只在 `zola.toml` 里配置：主题选项放 `[extra.sep]`，站点身份（品牌、导航、
仓库、编辑入口、语言名等）放 `[extra.sep.site]`（本仓库演示站即如此书写，见
[`zola.toml`](zola.toml)）。主题仍自动兼容旧站点的根目录 `site.toml`（2.x）与
`sep-site.toml`（1.x）；新旧并存时 `[extra.sep.site]` 优先，`sepctl check-site` 会告警。
完整字段表与示例见 [`content/docs/configuration.md`](content/docs/configuration.md) 与
[`content/docs/reference.md`](content/docs/reference.md)。

```toml
base_url = "https://example.com/"
title = "My Docs"
theme = "zola-sep"

[extra.sep]
pagefind = true          # 安装 Pagefind 后开启搜索
math = true              # 含 .sep-math 或 $...$ 时按需加载 MathJax

[extra.sep.site]
github = "https://github.com/you/repo"
logo = "logo.svg"
[extra.sep.site.brand]
zh = "我的文档"
en = "My Docs"
[[extra.sep.site.nav]]
key = "nav_home"
path = "@/_index.md"
labels = { zh = "首页", en = "Home" }
```

### `[extra.sep]` 选项（默认值以 `theme.toml` 为准）

| 键 | 类型 | 默认值 | 说明 |
| ---- | ---- | ------ | ---- |
| `[extra.sep].preset` | 字符串 | `""` | 空 = 通用；`"sep-cn"` 启用 SEP 词条语义 |
| `[extra.sep].site` | 表 | `{}` | 站点身份（brand/nav/github/build 等），新站点首选 |
| `[extra.sep].nav_mode` | 字符串 | `"auto"` | `auto`/`data`（TOC 数据）/`section`（section 树） |
| `[extra.sep].toc_per_doc` | 布尔 | `true` | 优先按卷读取 `toc.doc.<doc_key>.json` |
| `[extra.sep].doc_key_pattern` | 字符串 | — | 顶层目录名推导 doc_key 的正则（默认 ASCII 兼容旧行为，可放宽为非 ASCII） |
| `[extra.sep].toc_skip_key` | 字符串 | `"summary"` | 序言组在该 current_key 页面跳过（`""` 关闭） |
| `[extra.sep].breadcrumbs` | 布尔 | `true` | 面包屑 |
| `[extra.sep].catalog_switch` | 布尔 | `true` | 有第二套目录时显示原版/分类切换 |
| `[extra.sep].footer_meta` | 布尔 | `true` | 页脚 GitHub/反馈/许可信息 |
| `[extra.sep].backlinks` | 布尔/字符串 | `"auto"` | 「被以下条目引用」区块（`page.backlinks`，空则不输出）；`"auto"` 跟随预设（sep-cn 开） |
| `[extra.sep].backlinks_limit` | 整数 | `50` | 被引用列表最多列几条；超出给「其余 N 条略」 |
| `[extra.sep].reading_time` | 布尔/字符串 | `"auto"` | 阅读时长与字数（`page.reading_time` + `page.word_count`）；`"auto"` 跟随预设（sep-cn 开） |
| `[extra.sep].outline` | 布尔/整数/数组/字符串 | `[2, 3]` | 页内大纲级别；`false` 关闭 |
| `[extra.sep].sidebar` | 布尔 | `true` | 左栏目录 |
| `[extra.sep].aside` | 布尔/字符串 | `true` | 右栏大纲；`"left"` 放左侧 |
| `[extra.sep].site_title` | 布尔 | `true` | 品牌区文字；`false` 只显示 logo |
| `[extra.sep].edit_link` | 布尔 | `true` | 编辑此页 |
| `[extra.sep].last_updated` | 布尔 | `true` | 最后更新于 |
| `[extra.sep].og_image` | 字符串 | `""` | 页面分享图缺省值 |
| `[extra.sep].sidebar_source` | 字符串 | `""` | 侧栏全树片段前缀（如 `nav`） |
| `[extra.sep].csp` | 布尔 | `false` | 输出 meta CSP（GitHub Pages 无响应头） |
| `[extra.sep].sitemap_stylesheet` | 布尔 | `true` | sitemap.xml 输出 `<?xml-stylesheet?>` 引用 sitemap.xsl |
| `[extra.sep].allowed_schemes` | 字符串 | `"https?,mailto,tel"` | 链接 scheme 白名单 |
| `[extra.sep].search_result_limit` | 整数 | `20` | 搜索结果上限 |
| `[extra.sep].search_max_pages` | 整数 | `10` | 单次查询取页上限 |
| `[extra.sep].csp_extra` | 字符串 | `""` | 追加到 CSP 的指令（可信配置） |
| `[extra.sep].math` | 布尔 | `false` | MathJax 数学 |
| `[extra.sep].lightbox` | 布尔 | `true` | 图片缩放（medium-zoom） |
| `[extra.sep].copy_code` | 布尔 | `true` | 代码块复制按钮 |
| `[extra.sep].integrity` | 布尔 | `true` | 本地 CSS/JS 的 SRI |
| `[extra.sep].pagefind` | 布尔 | `false` | Pagefind 搜索入口与弹窗 |
| `[extra.sep].i18n.<lang>` | 表 | — | 按语言覆盖界面文案（键须在词典中） |
| `[translations]`／`[languages.<code>.translations]` | 表 | — | Zola 官方翻译层（可选）：默认语言写顶层、其余写各自语言段，作为最高优先覆盖层（主题只消费词典已知键；未知键仅 warn；默认语言不要同时写两层） |
| `[extra.sep].i18n_defaults` | 表 | — | 主题 L0 默认词典（zh/en），仅供内部/回退；站点用 `i18n/<lang>.toml` 或 `i18n` 覆盖 |
| `[extra.sep].preset_i18n_defaults` | 表 | — | 预设 L0 默认文案表（如 `sep-cn`），用于主题默认层 |

## 文档与契约

- [快速开始](content/docs/quickstart.md)、[配置参考](content/docs/configuration.md)、
  [部署](content/docs/deployment.md)、[GitBook 布局](content/docs/gitbook.md)、
  [参考手册](content/docs/reference.md)
- [迁移与兼容](MIGRATION-3.2.md)（[3.0 迁移](MIGRATION-3.0.md)）、[兼容矩阵](COMPATIBILITY.md)
- 契约：[内容钩子](contracts/hooks.md)、[主题选项与默认值](theme.toml)
- 安全：[SECURITY.md](SECURITY.md)、[标准基线](content/docs/standards.md)

## 开发与校验

```sh
zola build                                   # 构建主题自带演示站
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- site build --check
cargo test --locked --manifest-path tools/Cargo.toml --workspace
cargo fmt --all --manifest-path tools/Cargo.toml -- --check
cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets -- -D warnings -D unsafe_code
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg linux --run --except browser
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg windows --run --except browser
cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- browser --target local --build --fail-on serious
```

文档源码在 `content/docs/`（快速开始、配置参考、部署、GitBook 布局、参考手册、标准基线），
随演示站构建并部署到 <https://taophilosophy.github.io/zola-sep/>。工具链与版本：Zola 0.23.6；
Rust stable 滚动（当前 1.101.0，edition 2024／resolver 3）；Windows 为 LLVM 原生
`x86_64-pc-windows-gnullvm` + llvm-mingw（不用 MSVC、不引入 GNU 工具）。

无需 Node / npm / Bun：主题产物是原生 CSS/JS，工具链是 Rust。

Windows 本地构建工具链（见 SEP-CN 仓 ADR-0134，2026-12-26）：`rustup set default-host x86_64-pc-windows-gnullvm`
后 `rustup toolchain install stable`，并把 llvm-mingw 的 `bin` 加入 `PATH`（钉版 `20261104`，
SHA-256 `552191b5754c49a5a20723276a6fc56541ea1922c4c50b7b669022333fc1b40f`）。链接器与 C/C++
编译用 `x86_64-w64-mingw32-clang`（clang 驱动 + lld），不使用 MSVC 工具链，也不引入 GNU 工具；
`tools/Cargo.toml` 已用 edition 2024 / resolver 3，仓库根 `.cargo/config.toml` 固定了 linker、
`-Wl,/Brepro`、`-C control-flow-guard`、Linux Full RELRO 与 `CC/CXX/AR_x86_64_pc_windows_gnullvm`；
`rust-toolchain.toml` 同样在仓库根（rustup 按 cwd 向上发现，CI 与本地下发同一口径）。CI 的 Windows 腿同口径。

## 兼容与许可

- 2.x 起的 `site.toml`/`sep-site.toml`、`sidebar*.json`、`.5` 契约与类名保持兼容；
  破坏性改动走主版本与 `MIGRATION-*.md`。
- 代码许可 BSD-2-Clause（见 `LICENSE`）；第三方字体/脚本许可见 `THIRD-PARTY.lock`。
