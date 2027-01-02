# Changelog

## [Unreleased]

## [3.3.0] - 2027-01-02

本版是**向后兼容的特性版**（SemVer minor）：新增 RSS feed、字数行、官方 `[translations]`
覆盖层、sitemap 阈值预警与站内反链，并把样式源迁到 Sass、完成 Rust 工具链加固。

已实测确认 **Sass 迁移不是破坏性变更**：Zola 无条件编译主题 `sass/`（站点写
`compile_sass = false`、甚至完全不写该键，构建后 `public/css/*.css` 依然全部产出；
站点 `static/css/<同名>.css` 仍按 Zola 的复制顺序优先覆盖），故下游无需任何迁移动作。
`MIGRATION-3.2.md` 对 3.2 的说明仍然有效，本版不新增迁移文档。

### 工具链

- **Rust TOML 配置全面加固（workspace 版本 1.0.0 → 2.0.0）**：
  - 配置发现修正：`tools/.cargo/config.toml` 与 `tools/rust-toolchain.toml` 迁到仓库根
    （Cargo/rustup 按 cwd 向上发现，仓库根与 `tools/` 下运行都生效）；新增 `tools/rustfmt.toml`
    （28 个稳定键显式固化，`edition`/`style_edition` = 2024、`newline_style = "Unix"`）、
    `tools/clippy.toml`（仅测试豁免四项健壮性 lint，阈值保持默认）、`.editorconfig`；
    根目录白名单（`root_dir.rs`、`CONTRIBUTING.md`）与 `REUSE.toml` 同步。
  - `[profile.release]`：`lto = "fat"`、`codegen-units = 1`、`overflow-checks = true`、
    `trim-paths = "all"`、`strip = "symbols"`；dev 保持 `debug = "line-tables-only"` +
    `incremental = false`。
  - 依赖与元数据：`[workspace.dependencies]` 全量集中（含内部 path 依赖），成员统一
    `*.workspace = true`；四个成员补 `homepage`/`readme`/`documentation`/`keywords`/`categories`
    与 `publish = false`（`sepctl-site` 版本改为继承 workspace），workspace 版本升至 2.0.0。
  - `[workspace.lints]`：rust 新增 unsafe 系列 `forbid`、`future_incompatible = "deny"`（priority -1）、
    `unused_must_use = "deny"`、`missing_docs = "warn"`；clippy 新增 `pedantic`/`cargo` 组与
    `unwrap_used`/`expect_used`/`panic`/`indexing_slicing`/`arithmetic_side_effects`/
    `allow_attributes_without_reason` 与 `todo`/`unimplemented`/`dbg_macro = "deny"`
    （`multiple_crate_versions = "allow"` 与 `deny.toml` 同口径）；启用
    `cargo::unused_dependencies = "deny"`；四个 crate 根补 `#![forbid(unsafe_code)]`（测试豁免按
    `clippy.toml` 四项 + crate 根 `cfg_attr` 处理），全部告警清零。
  - 构建/传输/供应链加固：`.cargo/config.toml` 增 `[build] warnings = "deny"`、
    `rustdocflags = ["-D", "warnings"]`、Windows `-C control-flow-guard`、Linux Full RELRO
    （`-Wl,-z,relro,-z,now`）、`[registry] global-min-publish-age = "7 days"`、
    `[http] check-revoke = true` / `ssl-version = { min = "tlsv1.2" }`；`tools/deny.toml`
    增 `yanked = "deny"`、`unmaintained = "all"`、`unsound = "all"`、`unused-ignored-advisory = "deny"`。
  - 门禁与 CI：新增 `doc` 门禁（`cargo doc --no-deps`，三腿，`EXPECTED_GATE_COUNT` 23→24）；
    `gates.yml` 补 `rustfmt` 组件并统一 `cargo fmt`（5 文件 12 处差异）；`ci.yml` 新增
    `msrv` 作业（Rust 1.101.0，`RUSTUP_TOOLCHAIN` 强制）与 `coverage` 作业（cargo-llvm-cov
    0.9.4，`--fail-under-lines 69 --fail-under-functions 69`，与 `test` 门禁同口径）。
- **补遗（首推后 CI 复核）**：`sepctl-site/tests/sec084_a.rs`（`#[cfg(unix)]`）的
  `map_unwrap_or` 改为 `map_or(0, …)`，并以 `--target x86_64-unknown-linux-gnu` 跑通
  workspace 全目标 clippy（Linux 专属代码不再漏检）；`report_merge` 的 `environment`
  比较把 `chrome_version` 放宽到同主版本（GitHub runner 镜像滚动导致两片拿到
  `159.0.8154.112` / `159.0.8154.58` 时不再误判环境不一致），补单测覆盖。
- **构建缓存预算与清理**：`tools/Cargo.toml` 新增 slim `[profile.dev]`
  （`debug = "line-tables-only"`、关闭 incremental，避免 `tools/target/debug` 膨胀）；
  新增 `tools/cache-budget.toml`（口径对齐 SEP-CN ADR-0111 Q7 C 从宽档：总 4096 MiB、
  debug 3072 MiB、release 2048 MiB、覆盖率 1024 MiB、release 单产物 10 MiB）与
  `sepctl cache check`（超限退出 1）/`sepctl cache clean`（默认 dry-run，`--apply` 才删除；
  默认只清 debug 与覆盖率缓存，`release` 需显式 `--profile release|all`；包含当前运行中
  `sepctl` 的目录标记为 protected 并跳过，其余目录照常清理）。用法见
  `content/docs/reference.md`。
- **缓存检查误报修复**：单产物上限只检查 `release` 顶层可执行产物（debug 的 `.exe`/`.pdb`、
  `release/build/` 构建脚本输出与 `release/deps/` 中间件按设计就很大，原 64 MiB 上限让正常
  开发构建即报 36 项超限）；`cache clean` 不再因当前 exe 位于 `tools/target/debug` 而整体拒绝，
  dry-run 与 `--apply` 均跳过受保护目录。
- **发布工作流缓存**：`release.yml` 的画廊检查前接入 `Swatinem/rust-cache@v2.9.3`
  （与 `gates.yml`/`visual.yml` 同一钉版 SHA，`workspaces: "tools -> target"`、
  `shared-key: release`）；逐工作流核对全部 `cargo` 调用均已带 `--locked`。
  `pages.yml` 与 `deploy-pages.yml` 仍按信任边界显式关闭共享缓存
  （`cache-enabled: "false"`）。
- **站点构建器 `wrap_math` 段落边界修复**：未闭合的 `\[` / `$$` 只在当前段内寻找闭合
  标记（不跨空行），避免把后续表格、书目列表整体转义成实体；`[text \[x\], y](url)`
  形式的链接标签不再被误当公式。`trinity` 页 en 产物 `md-link](` 命中 22→0。
- **脚注可达性裁剪修正**：文献定义行（`[^key]: …`）里的 `[^note-N]` 也是真实引用，
  可达性扫描纳入文献定义行，避免把仍被引用的 `note-*` 定义误删（johann-herbart 判例）。

### 测试

- **浏览器回归断言：顶栏语言按钮悬停态对比度**（`tools/sepctl-browser/src/contrast.rs`）：
  真实 CDP 鼠标移到 `.sep-lang-trigger` 中心触发 `:hover`，等两帧后读 `getComputedStyle`
  的 `color`/`backgroundColor`：背景不透明时要求对比度 ≥ 4.5:1；半透明底（贴顶药丸）要求
  文字为浅色（相对亮度 ≥ 0.6）；窄屏隐藏文案或按钮缺失时跳过。负控实测：把贴顶覆盖改回
  浅纸底 `#edebe9` 后报 `contrast/hover`「对比度 1.19:1 < 4.5:1（…贴顶=true）」。报告新增
  `summary.contrast_failed` 与逐页 `contrast[]`，`sepctl browser` 人读／Markdown／JUnit 与
  `browser-merge` 汇总同步；`docs/reference.md` 浏览器级测试说明补该断言。

### CI

- **CI 运行器与超时基线**：全部 workflow 的 Ubuntu 腿由 `ubuntu-latest` 显式钉到 `ubuntu-26.04`
  （GitHub-hosted Ubuntu 26.04 已 GA，`ubuntu-latest` 于 2026-11-19 完成迁移）；
  `tools/sepctl-core/src/gates.rs` 的 `Leg::runner` 映射与单测同步。全部 job 已有 job 级
  `timeout-minutes`（`ci.yml` 的两个可复用工作流调用 job 按 GitHub 语法不能写，
  超时由 `gates.yml` 内各 job 承担），历史审计文档同步。
- **SonarCloud Code Analysis 清理**：`pages.yml` 的线上 `build-info.json` 探针 `curl` 加
  `--proto '=https' --proto-redir '=https'`（清除 `githubactions:S6506`）；`workflow_run`
  作业 checkout 的 `githubactions:S7631` 经审计确认不可利用（固定 `ref: main`、只读权限、
  仅 push 成功事件进入），在 SonarCloud 项目级设置
  `sonar.issue.ignore.multicriteria` 中按文件排除，理由记于 `SECURITY.md` 与
  `.sonarcloud.properties` 注释。

### 主题与内容（2027-01-01，Zola 内置能力审计落地）

- **Sass 全量迁移**：`static/css/*.css` 八份样式迁入 `sass/css/*.scss`，新增 `_mixins.scss`
  （40/48/60/75/80/90/120/160rem 断点令牌、`media-up`/`media-down`/`media-between`、
  `visually-hidden`/`focus-ring`/`forced-colors-border`）并把基础/布局/组件/令牌/a11y 的媒体查询与
  重复规则改用变量与 mixin；`fonts.scss`（cn-font-split 生成）与 `littlefoot.scss`（第三方）保持
  原样。演示站 `zola.toml` 开 `compile_sass = true`，Zola 内置 grass 压缩输出 `public/css/`。
  工具链同步：`weights` 用 grass 编译 CSS 计量（`tools/sepctl-core` 增 `grass 0.13`），
  `assets-sync` 扫 `sass/css` 的 `url()` 与编译源引用，`root-dir` 白名单加 `sass`，`REUSE.toml`
  与 `THIRD-PARTY.lock` 的 littlefoot 路径/哈希更新，`docs/reference.md` 目录树与开关体积表重生成。
  复核修正：`weights` 按 (owner, 路径) 去重（原先 `get_url` + `get_hash` 双引用把同一资产计 2 次，
  表格数字减半为 JS 40.4/16.4、CSS 189.7/55.9 KB）；静态 `static/` 优先于 Sass 编译产物（与 Zola
  复制顺序一致）；SCSS 编译失败用独立错误码 `weights/sass-compile`；资产路径统一校验反斜杠与
  `..` 穿越。`assets-sync` 跳过 `_*.scss` partial、支持根相对 URL 与 `?`/`#` 后缀、修复带点文件名
  （`foo.min.css` → `foo.min.scss`）；`budgets.toml` 的 `css_gzip_kb` 按压缩后口径由 80 重校准为 64。
- **Atom + RSS 双 feed**：新增 `templates/rss.xml`（RSS 2.0；摘要 280 字/`<!-- more -->`、
  `<dc:creator>` 作者、`lastBuildDate`/`pubDate` RFC 822、无 `last_updated` 用固定纪元兜底、
  channel `<description>` 缺失回退站点标题/base_url）；`base.html`/`head.html` 按 `feed_filenames`
  逐个输出 `application/atom+xml` 与 `application/rss+xml` 自动发现（显式空 `feed_filenames`
  不回退默认且 head 不输出 feed 链接；支持 taxonomy term feed；分区仅在含可入 feed 页面（有 date
  且 include_in_feeds）时输出链接）；演示站开启 feed（双语 `generate_feeds`、
  `feed_filenames = ["atom.xml", "rss.xml"]`、`feed_limit = 50`）并为 26 个演示正文页补 `date`。
  F22 夹具扩到 2 阶段 30 断言（新增 RSS 描述/条目/guid/atom:link/排除项/祖先分支/空 feed_filenames 阶段）。
- **阅读时长行并入字数**：`page.html` 输出 `page.reading_time` 与 `page.word_count`（如
  “约 3 分钟 · 1200 字”／“3 min read · 1,200 words”）；`theme.toml` 与 `i18n-defaults.html`
  增 `word_count` 键；数字经 Zola 内置 `num_format` 加千分位（英文显式 `locale="en"`，其余跟随
  默认语言），英文默认文案 `$NUMBER word$PLURAL` 由 Tera `pluralize` 处理单复数（`1 word`／
  `1,000 words`）；F20 增英语阶段（5 阶段 21 断言，含精确文案、单复数与 `$NUMBER`/`$PLURAL`
  占位符检查）。
- **官方 `[translations]` 层（L4）**：`partials/i18n.html` 在自建词典合并链顶部接入
  `[translations]`（默认语言）与 `[languages.<code>.translations]`（`zola.toml` 缺失时回退
  `config.toml`）；`sepctl i18n` 校验主题已知键的值类型与安全字符、未知官方键仅 warn（Zola 官方
  翻译表允许站点自有键），并对非表 `translations`/`languages.*.translations` 报错、支持 `config.toml`
  回退；F20 增官方层覆盖阶段（带 L3 对照）与英语格式化阶段（5 阶段 21 断言）。`i18n` 门禁统计
  53 核心键 + 12 预设键、模板引用 61 个。
- **sitemap 阈值预警**：新增 `sepctl sitemap-budget [DIR] [--content DIR]`：优先按 `content/`
  内容条目计数（解析 front matter 的 hidden/render/draft，与 Zola `find_entries` 拆分判据一致；
  主题模板过滤 stub 后的 `<loc>` 会低估，仅作无内容目录时回退），≥24,000 warn、≥30,000 或出现
  `sitemap1.xml` error；与同名门禁（本审计 +1；与并行 Rust 加固新增的 `doc` 门禁合计 24 条）
  及 `sepctl site build --check` 同步执行（关闭 `generate_sitemap` 的站点跳过）；CLI 集成测试
  覆盖 JSON 错误路径（输入目录缺失时 stdout 仍为单一 JSON 对象、stderr 为空、`status=error`）。
- **审计文档与文档固化**：`docs/reference.md` 增「Zola 内置能力取舍（2027-01-01 审计）」表，
  修正 `docs/2026-12-12-audit/PRD-full-audit-remediation.md` A1.5 把 `smart_punctuation` 误记为已依赖；
  `docs/configuration.md` 增未发布变更节并把 3.2 历史节恢复为仅 Atom；`standards.md`、
  `COMPATIBILITY.md`（核验日期/456 次加载）、`NOTICE`、`MIGRATION-3.2.md` 同步。
  Fixtures 合计 32 用例 / 200 断言 / 43 次构建。
- **构建器站内链接改写成 `@/`（反链落地）**：`sepctl-site` 预扫描 `docs/{zh,en}` 建立
  URL→暂存路径映射，把 Markdown 页面链接（含相对 `.md`、参考式定义与绝对站内 URL，保留锚点）
  改写为 Zola `@/<staged>.md`；目标页不存在的锚点（本批 33 处）回退为原站内 URL，保证
  `zola check` 锚点校验通过。生产样本实测：构建器共改写 36,100 处站内/相对链接，其中 33 处
  无效锚点回退；站点级导航/目录页（隐藏 SUMMARY 1,892 处与 `mu-lu-s.md` 1,877 处，共 3,769 处）
  按策略不写成 `@/`、不计入反链（避免污染近 1,900 个词条并挤占 `backlinks_limit`），最终落盘
  32,218 条 `@/` 链接；`zola check` 0 错；完整 `--minify` 构建 4,866 个内容页（产物 7,397 个
  HTML，约 198.5 s）后 2,303 个页面渲染出「被以下条目引用」；站点体积预算通过（html
  460.6/520 MB、max_html 2545.2/2600 KB、css_gzip 55.9/90 KB、fonts_css_gzip 42.9/60 KB、
  js_gzip 34.9/35 KB）。其余复核修正：参考式定义无效锚点同样回退；脚注定义不误当链接；目录
  组件按 slug 生成回退 URL；锚点采集跳过代码块/行内代码并区分 section 只认标题锚点。
- **site-metrics CSS 口径修正**：`sass/` 迁移后主题 `static/css` 不再存在，`css_gzip_kb`／
  `fonts_css_gzip_kb` 改为优先统计产物 `public/css/`（递归含嵌套目录；实际发布字节）；无产物 CSS
  时回退 `static/css`（兼容测试骨架），两者皆缺/空则报错而非静默归零。生产构建实测
  `css_gzip_kb=55.9`、`fonts_css_gzip_kb=42.9`（预算内）。
- **POC 报告**：`docs/performance/2027-01-01/responsive-images-poc.md`（100 张 PNG 实测：94 张可编码、
  大图 WebP 中位降至原图 20.3%、构建 +1.37 s；6 张 gray/gray+alpha WebP 失败）与
  `docs/performance/2027-01-01/search-index-poc.md`（官方 Zola 二进制不支持 zh 索引；英文 100 页
  样本 elasticlunr 27.2 MB（gzip 4.33 MB）/fuse 10.2 MB（gzip 3.18 MB）vs Pagefind 按需 7.9 MB；
  生产全量 Pagefind 160.7 MB/2,463 页）。

## [3.2.1] - 2026-12-30

### 修复

- **贴顶态悬停语言切换按钮变"浅底白字"（简体中文四字不可见）**：`static/css/layout.css` 的
  `.sep-lang-trigger:hover`／`.sep-lang[open] .sep-lang-trigger` 把背景设为不透明浅纸底
  `--sep-bg-soft`，而贴顶（滚动到页首、顶栏叠在 hero 上）的 `color: #ffffff` 特异性更高，
  浅色主题下合成"浅底白字"——实测鼠标悬停顶栏「简体中文」时整块变白、文字消失。
  修法：在贴顶规则组内给语言触发按钮补同口径覆盖（悬停与 `[open]` 都用半透明白底
  `rgba(255,255,255,0.26)` + 白字，与顶栏药丸/搜索按钮一致）。
- **发布工作流静态护栏**：`ci.yml` 新增 `release-guard` 作业，把 3.2.0 发版当场踩到的 7 条
  `release.yml` 硬约束（必须装 Rust 工具链、只按三段 SemVer 触发、排除 SonarCloud 与 windows
  browser 占位、浮动标签用 `--force-with-lease` 推进、作业需 `contents: write`、资产带
  `SHA256SUMS`）钉成字符串断言，随每次 push/PR 运行，删改即红。

### 迁移提示（3.2.0 起）

- 主题词典已从 `static/sep-i18n/` 迁入 `theme.toml`（`[extra.sep.i18n_defaults]` /
  `[extra.sep.preset_i18n_defaults]`），主题不再向站点根发布 `/sep-i18n/*.toml`；直接引用过这些
  URL 的站点请自备文件，详见 `MIGRATION-3.2.md` §1.5。
- 主题不再携带 `static/security.txt`（此前会被复制到所有下游站点根）：`security.txt` 属**源站**
  级文件（RFC 9116），需由站点自行提供；演示站与根域壳站分别由各自部署链负责。

## [3.2.0] - 2026-12-30

### 变更与新增（2026-12-30，全量审计整改：模板、i18n 与 CI）

- **主题词典迁入 `theme.toml`**：`static/sep-i18n/{zh,en}.toml` 与 `static/sep-i18n/presets/<preset>/{zh,en}.toml`
  不再作为主题 static 存在（Zola 会把主题 static 无条件发布到下游站点根），改由
  `theme.toml` 的 `[extra.sep.i18n_defaults.<lang>]` 与 `[extra.sep.preset_i18n_defaults.<preset>.<lang>]`
  承载；`partials/i18n.html` 统一四层合并（主题默认 → 预设默认 → 站点旧 `sep-i18n/` 与
  `i18n/` 差量 → `[extra.sep.i18n.<lang>]`），`anchor-link.html` 等无 `config` 上下文从站点根
  `zola.toml` 读同一份配置。`sepctl i18n` 改为解析 theme.toml 两张表，仍校验 zh/en 键集一致、
  值与引用完整、禁止引号/反斜杠/换行。
- **新增三个主题选项**：`doc_key_pattern`（顶层目录名推导 `doc_key` 的正则，默认 ASCII 兼容旧行为）、
  `toc_skip_key`（侧栏序言组跳过页面，默认 `"summary"`，空串关闭）、`sitemap_stylesheet`
  （`sitemap.xml` 是否输出 `<?xml-stylesheet?>`，默认开）。`sepctl theme-contract` 的
  schema 白名单、E04/E11/E15 与 README 契约表同步更新，门禁扫描范围扩到 `templates/**/*.xml`。
- **feed 与社交卡片细节**：自动发现按最近的分区祖先找 feed 且空分区不输出链接；非默认语言
  feed URL 显式带语言；`atom.xml` 的 `updated` 恒存在、摘要先解一次 HTML 实体再 XML 转义；
  `og:image` 区分远端/本地并补 `og:image:alt`、`width/height` 与 `article:published_time`/
  `modified_time`；`head.html` 的 `rel=license` 拒绝非白名单 scheme 与控制字符，且与 favicon 解绑
  （同一页只输出一个 `rel=icon`，`icon_svg` 优先于 `favicon`）。
- **模板修复**：脚注多次引用不再产生死锚点与编号跳号并本地化回链文案；`base.html` 统一站点
  身份深合并与字符串品牌兼容，`outline` 补父分区继承校验；侧栏与作者数据加 `data/` 优先回退；
  移除主题自带的 `security.txt` 静态文件污染。
- **CI 与治理**：新增 `cargo-deny` 配置（`tools/deny.toml`）并接入钉版全项供应链门禁；
  `release.yml` 改为「只读校验与精确 commit CI 全绿后才写远端」，先建 Release 再推进主版本
  标签（祖先校验 + `--force-with-lease`：GitHub 对已存在 tag 的更新即使快进也拒收，租约保证
  不回退、不改写并发新值）；Pages 与复合构建收紧缓存与检出边界；门禁清单新增 `test` 门禁
  （`cargo test --workspace`），clippy 扩到全 workspace 并启用 `sepctl/browser` feature
  （`EXPECTED_GATE_COUNT` 21 → 22）。
  `release.yml` 其余三处修正：补装 Rust stable 工具链（发布前 `gallery-check` 需 `cargo run`，
  runner 自带 rustc 1.100 低于 `rust-version` 1.101）；发布前置只认本仓 CI（第三方 SonarCloud
  质量门在基线提交上即红，不作发布判据）；windows 腿按 `gates.toml` 设计必然 skipped 的
  browser 占位作业不计为「核心门禁被跳过」。
- **演示站不再夹带 security.txt**：主题 `static/security.txt` 与 `static/.well-known/security.txt` 已移除
  （Zola 会把主题 static 无条件发布到下游站点根，等于把主题仓的安全联系入口强加给所有站点）；
  演示站部署烟雾断言同步撤下该用例（源站级 `security.txt` 由根域壳仓的部署链负责，主题仓入口为
  `SECURITY.md`；发布工作流本就不发布点目录）。
- **测试**：新增 F17B「仅 favicon」夹具（F17 改为断言 `icon_svg` 优先、favicon 链接不重复），
  夹具计数 31 用例／170 断言／39 次构建 → 32／172／40；`sepctl i18n` 集成测试改以 theme.toml
  合成语料；更新 `tests/snapshots/entry.html`（编辑链接文案去站点名）。
- **文档**：`docs/reference.md` 重写 i18n 契约（词典来源、合并顺序）并补三个新选项与安全边界行；
  `sepctl theme-contract --update-extension-contract` 与 `sepctl weights --update-docs` 重生成
  扩展契约段与开关体积表。


### 变更与新增（2026-12-29，登记表页宽版布局）

- **新增页面布局 `layout = "wide"`**：与首页同宽、同样无侧栏无右栏的宽版正文——`base.html` 把 `wide` 排除在侧栏／右栏／大纲之外，body 输出 `layout-wide`；`layout.css` 把 `layout-wide` 与 `is-home` 一起排除在窄列（43rem）规则外，并在 ≥48rem 时把 `.sep-entry` 设成 `width: 80vw; max-width: 80vw` 居中。`layout = "doc"`／`"page"` 行为不变。
- **术语表／人名表／作者三页用宽版布局**：`sepctl site build` 暂存 `zh/shu-yu-biao.md`、`zh/ren-ming-biao.md` 与生成的 `authors.md` 时写入 `layout = "wide"`（同时保留 `sidebar = false` 作为旧主题的兼容回退）。此前三页关掉侧栏后仍落进无侧栏文档页的 43rem 窄列（1440px 实测 688px），六列表格被挤成逐字换行；现在正文列 80vw（1440px 为 1152px），与首页完全一致，右侧 A–Z「本页目录」一并移除。
- **测试与文档**：新增 F29「宽版布局」夹具（4 断言）并给 F23 补 `layout-wide` 断言；`docs/reference.md` 页面开关表补 `wide`；演示站「逐页开关」中英文同步；夹具计数 30／165／38 → 31／170／39。

### 变更与新增（2026-12-27，演示站可用性＋根目录治理）

- **演示首页补导览**：`content/_index.md` 原来只有一段描述，`/` 打开后正文只有两行字，
  远低于主题演示站应有的信息量。改为完整导览：定位、三套演示站的差别（`/demo/`
  SEP 预设、`/manual/` 手写目录、`/generic/` 零数据）、九项能力表（版式／目录／下拉／
  搜索／数学／代码块／图片／无障碍／安全）与四个入口链接。
- **顶栏下拉点不到子项**：`.sep-flyout` 是 `position: relative`，面板原用
  `top: calc(var(--sep-header-h) / 2 + 1.25rem)`，与触发文字之间留出约 1.25rem 空隙。
  鼠标从按钮移向面板必然穿过空隙 → `pointerleave` 立即收起面板 → 子项永远点不到
  （2026-12-27 实测）。修法三件：`top: 100%` + `margin-top: 0.35rem` 让命中区连续、
  `.sep-flyout[open]::after` 把这段空隙变成 details 自身的命中区、`nav.js` 的收起改为
  160 ms 延时（期间指针回来即取消，键盘 `focusin` 也取消）。另补：子项命中时整组按钮
  带 `.is-active`（原来只有模板算的 `sep-flyout.is-active`，展开态下看不出「我在这一组」）。
- **仓库根目录白名单（新增门禁 `root-dir`，门禁总数 19→20）**：根目录曾堆着 5 份
  `SECURITY-AUDIT-*.md` 与一个 `debug.log`。新增 `sepctl_core::root_dir`：根目录**文件**
  逐字命中白名单（`MIGRATION-<版本>.md` 按前缀放行），**目录**落在允许集内；
  规则的人读版本写进 `CONTRIBUTING.md` 的「根目录纪律」，机器镜像在 `WHITELIST_FILES`
  ——两处必须一起改。既有散件按新规则归位：5 份安全审计移入 `docs/security/`，
  `debug.log` 删除（`*.log` 本就在 `.gitignore`）；`docs/README.md` 同步新路径与收纳约定。
  负向实测：造一个 `AUDIT-2026-12-27.md` → `error: 根目录出现未列入白名单的文件 …`、
  exit 1；删除后全绿。

### 修复（2026-12-28，分类目录分组锚点按 Zola slug 换算）

- **分组锚点用的是标题原文，页面里并不存在**：mu-lu-s 的「科学、逻辑与数学」「13—14 世纪」
  这类标题，Zola 生成的 `id=` 是 `科学逻辑与数学`、`1314-世纪`（顿号删除、破折号与空格折叠成
  `-`）。`catalog_groups` 却把标题原文直接当锚点，于是 `#科学、逻辑与数学` 在 7,396 个页面上
  都不存在——CI linkcheck 实测 9,440 条「锚点不存在」，`quality` 与「站点部署」两个工作流因此红。
  修法：没有显式 `{#id}` 时改用与 Zola 同规则的 `heading_slug(标题)`；新增单测
  `catalog_group_anchor_uses_zola_slug`（顿号与破折号两条负向断言）。

### 修复（2026-12-28，分类目录分组链接跨页）

- **分类目录分组链接指向不存在的锚点**：上一版给 mu-lu-s 的分组标题加了纯页内锚点
  （`#西方哲学史`），但同一份分类目录会渲染在**所有**卷页上，而这些锚点只存在于
  `/mu-lu-s/` 页内。`sepctl linkcheck` 实测 116,058 条「锚点不存在」（每条词条页 ×
  7 个顶层分组）。修法：`build_catalog_toc` 新增 `catalog_page` 参数，分组 href 写成
  `/{catalog_page}/#{锚点}`；单测 `catalog_nesting` 断言该值，负向可复现。

### 修复（2026-12-27，086 全量复核发现的两处回归）

- **暗色代码注释色对比度（T-36 连带）**：`hl_lines` 示例里的 Rust 注释在暗色主题下只有
  **2.76:1**（github-dark 的 `.z-d-3 #6A737D` 落在高亮行底色 `.z-d-hl #2B3036` 上），
  axe `color-contrast` 判 serious，`/demo/components/` 的 6 个 dark 视口全部加载失败
  （本地与 CI 双向复现；删掉 T-36 新增示例即恢复 0 失败，说明确由该示例引入）。
  修法：`tokens.css` 的暗色 `--sep-code-comment` 从 `#8b949e` 提到 `#9ba6b2`
  （高亮底 5.38:1、代码底 7.17:1、行内代码底 6.52:1，三处都过 AA）；
  `components.css` 把 `.z-d-3` 与 `.z-l-6` **一并**映射到该令牌——此前只覆盖浅色
  `.z-l-6`，暗色靠「后加载」偶然取胜，换个顺序就失守。复核后 browser smoke 456 次加载 0 失败。
- **开关体积表随检出行尾漂移（E17 在 CI 连红三次的根因）**：`weights` 直接拿
  `fs::metadata().len()` 与原始字节算 gzip，于是体积**取决于检出时的行尾**：
  `.gitattributes` 是 `* text=auto eol=lf`，blob 一律 LF，但 Windows 工作树被写成 CRLF 时
  `git status` 仍显示干净（git 算哈希前先归一化）。实测 `components.css` 工作树 32 981 B／
  blob 31 750 B，差正好是 1 231 个 CRLF；表里记的 454.5 KB 因此虚高 1.2 KB，干净检出
  算回 451.7 KB → E17 在 CI 上必红、本地却「通过」，两侧都不该依赖检出行尾。
  修法：`sitemetrics::read_uniform` 对**文本资产**（按扩展名）归一 CRLF→LF 后再计数，
  二进制（字体等）原样返回（gzip 前改字节会毁字体）；`weights` 与 `gzip_size` 都走它。
  实测：CRLF 污染的工作树与干净 LF worktree 的 `theme-contract` 同为 33 模板、双双通过。

### 变更与新增（2026-12-27，specs/086 T-36／R-19；目标版本 3.2.0）

- **行号与高亮行（T-36／R-19）**：`static/css/components.css` 给 `.giallo-ln` 补三件事——`user-select: none`（复制代码时行号不跟着进剪贴板）、右侧一道 hairline（行号与代码之间有可见的界）、颜色取 `--sep-text-muted`（与正文次要文字同色）。**不重造行号**：实测 Zola 0.23.6 的 giallo 已原生输出 `<span aria-hidden="true" class="giallo-ln"> 98</span>`，且**自带前导空格按位数补齐**（`linenostart=98` 输出 `" 98"`／`" 99"`／`"100"`，右缘天然对齐）——再做 `text-align: right` 会与空格补齐互相打架，故显式不做。`hl_lines` 的 `.z-l-hl` 背景由 giallo 提供，主题不加 `display: block`（`<pre>` 里 `.giallo-l` 之间的换行符会因此各多占一行空行，实测）。`docs/reference.md` 补用法与两条注意：行号随行横向滚动（长行时滚出视野，属预期）、`hl_lines` 按**块内序号**数（`linenostart=98` 时高亮第 3 行显示为 100）。新增 **F28 夹具**（6 断言／1 构建）断言行号 span、`aria-hidden`、`linenostart` 补空格、三位数不截断、`hl_lines` 类名、无 `linenos` 的块不带行号。

### 变更与新增（2026-12-27，specs/086 T-30～T-35；目标版本 3.2.0）

- **正文组件的 markdown-safe 约束（T-30）**：`docs/reference.md`「正文约定」写明两条实测结论——① 行首缩进 ≤3 空格安全、顶格 4 空格起行会退化成缩进代码块（内容仍先求值，只是以源码形式展示）；② **围栏代码块里的组件调用照样求值**，要展示调用语法必须用 `{% raw %}` 包住。新增 F27 夹具（8 断言／1 构建）覆盖多行参数、行首缩进、列表内 4 空格续行、句中行内五种形态。
- **语言完整性断言（T-35）**：`sepctl site build` 在 `zola build` **之前**校验 `config.languages` 每种语言都有内容。**按实测纠正任务书因果**：Zola 0.23.6 对"声明了语言但没有该语言文件"**不会失败**，而是给该语言生成一份 `<h1>` 为空的空壳页（实测 `/ar/index.html`）；duckquill 的 `@/` 失败是同一病根的另一副面孔。判定口径也按实测：Zola 只认**文件名后缀**（`a.en.md`），`content/<code>/` 目录与 front matter 的 `lang` 都**不**参与语言归属。新增 `sepctl-core::languages`（5 单测）＋集成到 `site build`（`--skip-language-check` 可临时跳过）。演示站实测 2 种语言／37 个文件全有内容。
- **画廊合规自检（T-32）**：新增 `sepctl gallery-check` 与同名门禁（门禁总数 19），并接进 `release.yml` 的发版前置。四项对齐官方 `generate_docs.py`：README 非空、`screenshot.png` **恰好 2000×1000**（直接读 PNG 的 IHDR，不引图像库）、`theme.toml` 必需字段（name／description／license／homepage／min_version）、`zola.toml`／`config.toml` 二选一。负向实测：截图改成 1600×900 → `error: screenshot.png 是 1600×900，官方要求 2000×1000（2:1）`、exit 1；缺失截图同样红。
- **`@/` 字面量检查（T-34）**：`sepctl theme-contract` 新增 **E18**——模板里 `get_url(path="@/…")`／`get_hash` 即红（`@/` 指向的内容文件缺失时 0.23.6 直接构建失败，duckquill 就是这样挂的），并给出替代写法。**必修的一处**：第一版挂在 `scan_template` 的单元上，而 `{{ … }}` 输出表达式会被该扫描器整段丢弃，负向实测**没变红**；改为在原始模板文本上查。当前模板 6 处 `@/` 全是 `trim_start(pat="@/")` 的数据处理，不误报；负向实测精确报 `partials/analytics.html:31`。
- **「0.23 迁移常见错」对照表（T-33）**：`docs/reference.md` 新增一节，按「症状 → 真因 → 改法」列出八类真机失败（`generate_feed`／`generate_rss`／`highlight_code`／`extra_syntaxes_and_themes`／Tera 2 的 `filter` 与命名参数测试函数／`@/` 严格校验／`load_data` 路径基准），另补两条与本主题直接相关的实测：反链只认 `@/` 写法、多语言只认文件名后缀。
- **T-31（backlinks 加权）不实施**：实测证明本站**没有数据基础**——`page.backlinks` 只由 `@/` 链接产生（最小站点三页实测：`@/b.md` 有反链，`/b/` 与 `../b.md` 都没有）；而 SEP-CN 的 2,275 篇正文（>5 KB）里 2,031 篇共 34,010 条站内链接，**全部**是构建器重写后的 `/zh/…`／`/en/…` 绝对 URL，`@/` 计数为 0。加权之前先得有反链，本题条件不成立（详见 docs/reference.md 的迁移对照表两条补充）。
- **测试与文档**：`sepctl-core` 新增 `languages`／`gallery` 两模块共 9 条单测；夹具 29 用例／159 断言／37 次构建；门禁 18 → 19（`gallery-check`）；`templates/internal/`（`site build` 的别名页脚手架）入 `.gitignore`。

### 变更与新增（2026-12-27，specs/086 T-26～T-29；目标版本 3.2.0）

- **Release notes 取自 CHANGELOG（T-26）**：`.github/workflows/release.yml` 不再用 `gh release create --generate-notes`，改为从 `CHANGELOG.md` 抽该版本段落（`## [x.y.z]` 与旧写法 `## x.y.z —` 都认）作 release body；段落不存在或没有任何列表项即让发布作业失败——发一个没有文档的版本是无意义动作。已存在的 Release 就地 `gh release edit --notes-file`，补发的 CHANGELOG 修正能同步上页。不用 git-cliff：本仓直接推 main、单行中文提交，工具没有落点。
- **`sepctl assets-sync`（T-27）**：新增子命令与同名门禁（三腿同跑，门禁总数 18）。检查模板里**字面量**的 `get_url`／`get_hash` 引用与 `static/css` 里的相对 `url()` 是否都命中真实文件。**为什么需要它**：Zola 0.23.6 的 `get_url(path="不存在")` 不报错，构建成功、产物里是一条 404 链接（实测），而 `get_hash` 才会硬失败；于是删一个静态文件、改一次文件名，构建照样绿、页面样式全丢。负向实测：把 `static/sitemap.xsl` 移走后精确报出 `templates/sitemap.xml:14`、exit 1。不扫 `static/js`：那里的地址是运行期 URL（含构建后才生成的 `pagefind/pagefind.js`），照模板规则扫只会假红。
- **每开关体积表（T-28）**：新增 `sepctl weights`（`--update-docs` 写回 `docs/reference.md` 的 `switch-weights` 标记段）。归属**从模板结构推导**而非手写映射：`{% if math_enabled %}…get_url('js/math.js')…{% endif %}` 这一行就是"`math` 控制 `math.js`"的唯一出处；条件栈跨行且可嵌套，`{% if integrity_attr_on %}` 这类只决定属性的条件按透明处理。出现未登记的开关键即报错（新开关忘登记会让整组资产从表里消失）。数字实测：基础 JS 72.9 KB／gzip 30.2 KB、CSS 451.8／137.7；`math` 16.4／7.2；`lightbox` 19.9／7.8（含 `zoom.js`）；`copy_code` 4.6／2.3；`pagefind` 30.7／10.8。`theme-contract` 新增 E17：文档里的表与当前模板／`static` 实测不一致即红（手改负向已验）。
- **`zola serve` 用法（T-29）**：`docs/reference.md` 补「本地预览」小节，写明 `--store-html`（HTML 落盘，可与 `zola build` 逐字节比对）、`--fast`、`--drafts`、`-O`、`--extra-watch-path`、`-p`／`-u`，并列出 serve 与 build 的两处行为差异（**不输出 meta CSP**：热重载要内联脚本与 WebSocket；默认不写 HTML）。**按实测纠正任务书原文**：0.23.6 **没有** `--watch`（带它会 `error: unexpected argument`），默认已监听文件变化。
- **测试与文档**：`sepctl-core` 新增 `assets`／`weights` 两个模块共 13 条单测；门禁清单 17 → 18（`assets-sync`）；`docs/reference.md` 工具链命令同步，`theme-contract` 说明补 E16／E17。

### 变更与新增（2026-12-27，specs/086 T-20～T-25；目标版本 3.2.0）

- **404 搜索入口（T-20）**：`base-bare.html` 在 `[extra.sep].pagefind = true` 时补搜索弹窗、`search.js` 与 `<meta name="sep-base">`（脚本靠它定位 Pagefind 索引）；`404.html` 在 404 数字下输出搜索按钮（复用顶栏 `data-search-open` 约定，`search.js` 文档级绑定，无需额外脚本）。`pagefind` 关闭时三样一律不输出——没有索引可搜，按钮只会是坏入口。新增 F25 夹具（2 阶段／7 断言）。
- **响应式图片（T-22）**：`image`／`figure` 新增 `widths={[480, 960, 1440]}` 与 `format="webp"`——逐档 `resize_image` 输出 `srcset`（每档 `w` 描述符等于该文件的**实际**像素宽度），WebP 另给 `<picture><source>`，`<img src>` 始终保留原图作回落。**默认关闭**：不传 `widths` 即单图，3.1 行为不变。两条硬约束（实测）：超过原图宽度的档位自动跳过（不放大）；SVG／远端 URL 一律走单图分支——`resize_image` 对它们会直接让构建失败。新增 F26 夹具（8 断言）覆盖三分支。`static/processed_images/` 是 Zola 的图片缓存，已入 `.gitignore`。
- **版本兼容矩阵（T-23）**：`COMPATIBILITY.md` 新增「主题版本 ↔ Zola 版本」表（3.2.x／3.1.x／3.0.x／2.x／1.x 各自的最低 Zola、支持窗口、依赖变化），并写明它与 `theme.toml` 的 `min_version` 必须一致、`sepctl vendor-pins --check` 会断言该一致性。
- **可复现构建（T-24）**：文档写明口径（模板不调用 `now()`、CI 固定 `SOURCE_DATE_EPOCH`），并**实测**同一提交两次构建的整树 SHA-256 汇总哈希完全相同。`sepctl vendor-pins --check` 新增守卫：`templates/**/*.html` 出现 `now()` 即红（跳过注释行，报出文件与行号）。
- **sitemap 样式化（T-25）**：`templates/sitemap.xml` 增 `<?xml-stylesheet>` 指向新增的 `static/sitemap.xsl`，浏览器直接打开 sitemap 时渲染成可点击表格；处理指令只影响展示，爬虫读到的仍是同一份原始 XML（实测 root=`urlset`、37 条、XSL 已进产物）。
- **测试与文档**：夹具总数 28 用例／151 断言／36 次构建；`docs/reference.md` 补响应式图片用法（含数组参数的 `{…}` 语法）、可复现构建与 sitemap 样式化。
- **构建期数据迁 `static/`（T-21）**：`sepctl site build` 把 `toc.<lang>.json`／`toc.doc.<卷>.<lang>.json`／`toc.catalog.<卷>.<lang>.json` 主写到站点 `static/`，同时仍写一份到 `content/` 作过渡。模板无需改动——实测 Zola 0.23.6 的 `load_data` 搜索顺序是 **static 优先于 content**。站点 `zola.toml` 需同时配 `ignored_static = ["**/toc.*.json", "**/toc.json", "**/sidebar*.json"]` 与既有的 `ignored_content`；两者都按**完整路径**匹配，必须带 `**/`（实测裸 `toc.*.json` 命不中带点号的完整名与嵌套文件）。新增真构建用例：`ignored_static` 挡住三份 TOC 数据、不误伤 `keep.css`、`load_data` 仍从 static 读到。
- **测试与文档**：夹具总数 27 用例／143 断言／35 次构建；`docs/reference.md`、`docs/configuration.md`、`MIGRATION-3.2.md`（新增 §2 末条与检查清单第 5 项）同步。

### 变更与新增（2026-12-26，specs/086 T-10～T-14；目标版本 3.2.0）

- **配置 fail-fast（T-14，行为变更）**：`base.html` 顶层对未知 `preset`、非法 `outline`、`csp_extra` 含双引号／换行一律 `throw`（构建失败并点名键名），不再静默回退；迁移见 `MIGRATION-3.2.md` §1.1。
- **原生 `hidden` 双读（T-10，行为变更）**：`section.html`／`sidebar.html` 过滤 `p.hidden or p.extra?.hidden`；`base.html` 归一 `is_hidden`；隐藏页与 `noindex`／`stub` 页统一 `noindex, follow` 且不送 Pagefind（无 `data-pagefind-body`）；`sitemap.xml` 同时排除 `[extra].hidden`。`[extra].hidden` 保留到 4.0，新写用原生 `hidden = true`。
- **被引用区块（T-11）**：新增 `[extra.sep].backlinks`（`true`／`false`／`"auto"`，默认 `"auto"`：预设 `sep-cn` 开、通用站关）与 `backlinks_limit`（默认 50）；`partials/backlinks.html` 读 `page.backlinks`，空则不输出，超出显示「其余 N 条略」（i18n 键 `backlinks_more`）。
- **阅读时长（T-12）**：新增 `[extra.sep].reading_time`（`true`／`false`／`"auto"`，默认 `"auto"`）；`page.html` 标题下输出 `page.reading_time`，文案 `reading_time`（`$NUMBER` 占位）。
- **Atom feed（T-13）**：`templates/atom.xml` 覆盖内置模板（作者优先读 `[extra].authors`，回退顶层 `authors`／`config.author`；link/id 绝对 URL；条目为纯文本摘要而非整页 HTML——实测全文 feed 单条 100 KB+、单卷 50 条可超 10 MB）；`base.html`／`head.html` 在卷分区 `generate_feeds`（卷内页继承）或站点 `config.generate_feeds` 时输出 `<link rel="alternate" type="application/atom+xml">`。构建器 `sepctl site build`：卷分区（含合成卷目录）写 `generate_feeds = true`、词条页写 `date`（实质修订日优先、回退首次发布日）、骨架／目录／无版本辅助页写 `include_in_feeds = false`、SUMMARY 页改原生 `hidden = true`（T-10 构建器侧）。
- **作者索引 `/authors/`（T-15）**：构建器聚合 zh 词条 `extra.authors` 并用 `zh/ren-ming-biao.md` 归一别名与中文译名，写 `content/authors.json` 与 `content/authors.md`；主题新增 `templates/authors.html`（A–Z 26 节锚点齐全、每作者列其词条、空数据兜底）与 i18n 键 `authors_index`／`authors_summary`／`authors_empty`；`authors.json` 纳入构建期数据清理（`sitecheck::purge_build_only_assets`）；单页、不启 taxonomy、不建 per-author 页。
- **CSP 分档与提示块静态文案（T-16）**：提示块标题改 `static/css/components.css` 的静态规则（默认英文兜底、`:lang(zh)` 覆盖中文），删除 `head.html` 内联 `<style>` 与 i18n 的 `alert_*` 五键；`csp.html` 的 `style-src` 在 `math = false` 时只有 `'self'`，`math = true` 保留 `'unsafe-inline'`；404 快照随之更新；新增 F24 夹具（3 阶段／8 断言）。
- **第三方资产版本巡检（T-17）**：新增 `.github/workflows/assets-pins.yml`（定时＋手动）：读 `THIRD-PARTY.lock` 的 `check` 字段（`npm:<包>`／`github-release:<owner>/<repo>`／`none`）查上游最新版本，输出「当前 vs 最新」表并写 `GITHUB_STEP_SUMMARY`，有新版时开 issue／追加评论（只通知，不改锁文件、不阻断部署、检查失败也不变红）；`THIRD-PARTY.lock` 补 `upstream`／`check` 字段，把 littlefoot 与 LXGW 字体的上游从已失效地址校正到 `goblindegook/littlefoot`、`lxgw/LxgwWenkaiGB`（`sepctl lock` 仍按原字段校验，通过）。
- **扩展契约机器化（T-19）**：`sepctl theme-contract` 新增 block／component 清单导出（`collect_blocks`／`collect_components`）与 E16 校验——`content/docs/reference.md` 的 `<!-- extension-contract:start -->`…`<!-- extension-contract:end -->` 段必须与模板一致，手改即红；`--update-extension-contract` 用当前模板重写该段（只替换标记内内容）。生成段落整体包在 `{% raw %}` 内，避免文档里的组件调用字面量被 Zola 当模板求值。
- **视觉回归与性能预算（T-18）**：新增 `sepctl visual` 子命令（需 `--features browser`）与 `.github/workflows/visual.yml`（每周一＋手动，**只报告**、写 `GITHUB_STEP_SUMMARY`、上传 `reports/visual` 工件、不进 PR 门禁）。用例与阈值在 `tests/visual.toml`：3 个代表页 × 浅／深两主题、固定视口 1280×800／DPR 1、**只截首屏**；逐通道差值 ≤ 12 不计，变化像素占比 > 0.2% 才判 `changed`；性能按 CDP 实测 LCP ≤ 2500 ms、CLS ≤ 0.1、TBT ≤ 300 ms（桌面不节流），**不产出 Lighthouse 分数**。基线随仓库走（`tests/visual/baseline/<slug>-<theme>.png`），首跑只登记，`--update-baseline` 重写。`visual` 默认用本地 `base_url` 在临时目录重建产物（与 `browser --build` 同路），并加渲染探针：样式表跨源／一张都没生效／页面无样式表一律判 `error`——否则「线上 base_url + 本地服务」会截出无样式裸 HTML，看着跑通了却与真实渲染无关。
- **测试与文档**：新增 F19（配置 fail-fast，3 阶段／3 断言）／F20（backlinks＋reading_time，3 阶段／11 断言）／F21（hidden 双读与 noindex，17 断言）／F22（Atom feed 与自动发现，12 断言）／F23（作者单页，2 阶段／12 断言）／F24（CSP 分档，3 阶段／8 断言）夹具，夹具总数 26 用例／136 断言／33 次构建；`theme_contract.rs` schema 白名单补三键；README／`docs/configuration.md`／`docs/reference.md` 同步；新增 `MIGRATION-3.2.md`。

### 变更与加固（2026-12-26，specs/086 T-06～T-09）

- **`zola serve` 不输出 meta CSP**：Zola 热重载注入内联脚本并连 WebSocket，与 `script-src 'self'`／`connect-src 'self'` 冲突；构建产物 CSP 不变（T-06）。
- **链接豁免单一事实源**：`sepctl linkcheck` 同时读站点 `zola.toml` 的 `[link_checker]` `skip_prefixes`／`skip_anchor_prefixes`（与 `zola check` 同口径）；精确「页|链接」豁免仍走 `tools/linkcheck-ignore.txt`（T-08）。
- **Zola 版本断言**：`vendor-pins` 增加 `theme.toml min_version` ↔ workflow／action 中 Zola 版本钉值（`zola@X`、`ZOLA_VERSION`、`zola-version` 默认值）一致性检查（T-09）。
- **文档**：`docs/reference.md` 补 CSP serve 行为、链接豁免两类来源、命令清单同步。

### 新增（2026-12-26，specs/086 T-02～T-05）

- **站点图标组与主题色**：`[extra.sep.site]` 新增可选键 `favicon`／`icon_svg`／`apple_touch_icon`／`manifest`／`theme_color`（单值或 `{light,dark}`）；`head-assets.html` 仅在有值时输出对应 `<link>`／`<meta name="theme-color">`，缺省零输出（T-02）。
- **head 基础元数据**：输出 `<meta name="generator" content="Zola v…">`、`<meta name="author">`（`site.author` 回退 `config.author`）、非 noindex 页显式 `<meta name="robots" content="index, follow">`（T-03）。
- **`rel="license"`**：`[extra.sep.site]` 新增 `license_url`，与 `license` 同时给出时 head 输出 `<link rel="license">`（T-04）。
- **代码块对齐官方属性**：`copy-code.js` 识别 `data-copy="false"`（围栏 `copy=false`）跳过复制按钮；CSS 为 `pre[data-name]`（`name=mod.rs`）加文件名条，与 `data-lang` 并存时显示 `lang · name`；演示站 `zola.toml` 设 `[markdown.highlighting] data_attr_position = "pre"`（T-05）。
- **测试与文档**：新增 F17（head 元数据与图标组，11 断言）／F18（代码块 data 属性，3 断言）夹具（总数 20 用例／73 断言／20 次构建）；`docs/configuration.md`、`docs/reference.md` 补字段与围栏写法。

### 画廊合规（2026-12-26）

- `screenshot.png` 改为 2000×1000（演示站 `/manual/chapter-one/` 文档页，Chrome headless 自动截取），满足官方画廊 `getzola/themes`「screenshot.png 约 2000×1000」的要求；已用官方 `generate_docs.py` 本地跑通（1 个主题、0 错误、0 排除），其余要求（`theme.toml` 必需字段、`zola.toml` 与可构建默认站点、`README.md`、最新 Zola 构建通过）本已满足。

### 工具链与依赖升级（2026-12-26）

- 构建转 LLVM 原生（`x86_64-pc-windows-gnullvm`，llvm-mingw 20261104／clang 23.1.5，无 MSVC／GNU 工具链）；`tools/.cargo/config.toml` 固定 `x86_64-w64-mingw32-clang` 链接器、`-Wl,/Brepro` 与 `CC/CXX/AR_x86_64_pc_windows_gnullvm`；CI `gates.yml` 的 Windows 腿切换 default-host 到 gnullvm 并安装钉版 llvm-mingw（SHA-256 校验）；`rust-toolchain.toml` 补 `llvm-tools`；workspace 升级 edition 2024、resolver 3、rust-version 1.101，tokio／walkdir／similar／sha2 等依赖升级，修正 Rust 1.101 clippy 新 lint 与 edition 2024 匹配人体工学。
- **文档全面修订**：`content/docs/` 的快速开始（补环境与工具链、本地验证、常用参数）、参考手册（改为 3.x 权威参考，补工具链与版本、完整 `sepctl` 命令清单、3.1 抓取/sitemap 说明，修正安装 `-b main` 与 Pagefind 校验表述）、部署（补本地与 CI 工具链、主题文档站部署）、配置参考、标准基线、GitBook 布局全面对齐 3.1；README／CONTRIBUTING／COMPATIBILITY／SECURITY 同步。

## [3.1.0] - 2026-12-26

### 新增与修复（2026-12-25 审计补遗）

- **sitemap 排除 noindex/stub**：新增 `templates/sitemap.xml`（Zola 内置 sitemap 模板的
  等价覆盖），按与 `partials/head.html` 相同判据排除 `[extra].stub` 与
  `[extra].noindex = true` 的页面，避免骨架词条仍被 sitemap 暴露；新增 F16 `sitemap`
  契约夹具（总数 18 用例 / 59 断言 / 18 次构建），覆盖保留页在 sitemap、stub/noindex
  被排除、以及两类页面本身仍输出 `noindex, follow`。
- **smoke 支持非 HTML 产物**：`sepctl smoke` 的 `path` 可直接指向 `sitemap.xml` 等已存在
  的文本文件；壳仓 `tests/deploy-smoke.toml` 同步增加 sitemap 断言。
- **文档与审计**：`configuration.md` 补 3.1 行为差异；`reference.md` 与 `COMPATIBILITY.md`
  同步；`SECURITY-AUDIT-2026-12-25.md` 增 §7 补遗（含壳仓 `poll-upstream.sh` 失败语义、
  push 与 sync 解耦、`pins.yml` 覆盖主题子模块、SEP-CN 部署文档漂移修复）。

## [3.0.1] - 2026-12-25

### 修复

- **浏览器冷启动预热真正等待加载完成**：`browser --build` 的预热原先是
  `new_page(base_url)` 后立刻 `close()`（只创建 Target、不等待导航），在 2-vCPU
  runner 上仍可能让矩阵前 9 个加载停在 `readyState=loading`、唯一在途请求为带 SRI
  的 `js/theme-init.js`。现在显式导航并轮询到 `document.readyState === "complete"`
  且 `sepSyncHighlight` 已定义，再关闭；失败重试一次（单次 75 s 上限）。
- **诊断增强**：浏览器报告的 Markdown 摘要增加 `respond_errors`、已收到路径/请求数
  与 `theme-init.js` 次数，可直接区分“浏览器没发请求”与“本地服务器没回”；
  `quality.yml` 在失败时也上传 `reports/` 工件留现场（壳仓侧同步）。

## [3.0.0] - 2026-12-25

### 审计与修复（2026-12-25）

- **全量审计落地**：主题仓 + 部署壳仓 + SEP-CN 实际站点三层审计（功能／安全／标准／
  测试／Zola 原生适配）。逐项见 `SECURITY-AUDIT-2026-12-25.md`。
- **结构化数据修正**：JSON-LD 只对学术页（带 `[extra.version]` 或
  `[extra].scholarly = true`）输出 `ScholarlyArticle`，目录页／术语表／进度页改为
  `WebPage`；`datePublished` / `dateModified` / `citation_publication_date` 改取机器可读
  日期（构建器新增 `first_published_iso` / `substantive_revision_iso`，展示文本不变）。
- **抓取策略**：新增 `[extra].noindex` 与构建器写入的 `[extra].stub`（仅一行 H1 的骨架
  词条），`head.html` 输出 `noindex, follow`；`/zh/...` 别名页由 `site build` 写入的
  `templates/internal/alias.html` 脚手架输出 `noindex` 与 `canonical`。
- **产物洁净**：`site build` 在 Zola 渲染后删除 `toc.*.json` / `sidebar*.json`；
  `site-metrics` 默认写 `reports/metrics.json` 并拒绝写入 `public/`；主题演示站
  `zola.toml` 补 `ignored_content = ["**/toc.*.json", "**/sidebar*.json"]`。
- **标题与国际化**：标题已含站点品牌时不再重复追加（修复英文首页 `A — B — A — B`
  长标题）；新增自引用 `hreflang`；`outline_level` 旧别名移除（见 `MIGRATION-3.0.md`）；
  `base-bare.html` 的 SRI 默认值改走 `sep-defaults.html` 单点。
- **浏览器门禁稳定性**：`sepctl-browser` 静态服务器改“接收 worker + 每请求线程写响应”，
  同页多变体串行、跨页并行（消除 Chrome 同主机连接池自竞争导致的
  `readyState=interactive` 假红）；报告新增 `stall` 诊断分类（不放宽判定）；`browser --build`
  的 Pagefind 索引超时由 300 s 提到 600 s（4864 页未压缩站点实测依据）。
- **测试覆盖**：新增 core/site/browser 回归测试（产物清理、metrics 输出边界、别名模板
  脚手架、ISO 日期转换、stub 判定、标题/JSON-LD/烟雾断言、服务器并发与 stall 分类），
  Rust 测试 17+10+8+81+139+64+7 = 326 项全绿。
- **发布与供应链**：移动主版本标签升级为 `@v3`；部署文档、CLI `site init` 模板与
  `SECURITY.md`／`COMPATIBILITY.md` 同步；`MIGRATION-3.0.md` 改写为真实 3.0 迁移指南。

### 控制台清零（2026-12-24）

- **收起态侧栏改用 `visibility: hidden`**：原 `content-visibility: hidden` 在 axe 量测
  时会触发 Chrome verbose 日志 “Rendering was performed in a subtree hidden by
  content-visibility.”（单页 499 条 + 1 条抑制提示），污染全量控制台清零判据；改用
  `visibility: hidden` 后隐藏子树同样不参与绘制，且不再产生该日志。桌面断点与抽屉打开态
  的 `content-visibility: visible` 覆盖随之删除（不再需要）。

### 性能与安全加固（2026-12-23）

- **脚注气泡延迟初始化**：littlefoot 脚本加载延后到 `requestIdleCallback`（2 秒兜底）且
  只预加载、不初始化；读者首次在脚注引用上悬停/聚焦/触摸时才初始化。初始化会为全部
  引用建按钮并改写 DOM，49 条脚注的页面在移动端 4× 降速下实测原本触发 100 ms+ 长任务；
  `/en/b/bayes-theorem/` 复测 littlefoot 初始化前按钮数为 0，触发意图后 39 个按钮一次建齐；
  移动端首击脚注由 `touchstart` 接管并直接激活对应气泡（不先跳文末、不空点），桌面悬停后
  点击仍出气泡，气泡行为不变。
- **内容级分段渲染**：`.sep-entry-body` 的直接子块加 `content-visibility: auto` +
  `contain-intrinsic-size: auto 15rem`，屏外段落/表格/脚注跳过布局与绘制，滚近再补算；
  标题块（39–70 px 而估计值 15rem 会塌陷跳动）保持 `content-visibility: visible`，
  打印样式强制全部展开。`/en/b/bayes-theorem/` 移动端 4× 降速 + Slow 4G 复测：
  `LayoutDuration` 0.73–0.89 s → 0.15–0.25 s，TBT 64–345 ms → 0 ms，长任务 0–2 → 0
  （5 次采样）；桌面与移动端目录/脚注/文末锚点均按预期落位。
- **收起态侧栏不参与布局**：窄屏 `.sep-sidebar` 收起时 `content-visibility: hidden`
  （打开抽屉恢复 `visible`，桌面断点恒可见），不再为屏外整棵目录树（数百节点）付布局
  成本；移动端 4× 降速实测该项原占首屏布局约 0.3 s。
- **目录高亮随分段展开刷新**：`toc.js` 的 `ResizeObserver` 回调改为失效缓存后立即在下一帧
  重测并刷新高亮，避免 `content-visibility` 分块展开改变标题位置后高亮停留在上一节。
- **构建层修复（en 正文裸 `~` 实体化）**：`sepctl-site` 把正文中未转义的 `~`
  写成 `&#126;`（跳过 URL、已转义和 HTML 标签属性，数学区仍由 `wrap_math` 处理）。
  SEP 原文的 `~` 是否定符号，成对出现会被 pulldown-cmark 当 GFM 删除线，吐出交叉嵌套的
  `<sub><del>…`；`zola --minify` 进一步产出未闭合 `<del>`，浏览器把后续整篇正文与表格吞进
  前一个列表项。`/en/b/bayes-theorem/` 修复后 DOM 最大深度 34 → 8，首个列表项子树
  2475 → 44 节点，25 张表回到正常宽度（最大 2118 px 而非 10268 px），闭合标签全部配平
  （`<del>` 12/2 → 0/0，`<ul>` 23/22 → 23/23，`<blockquote>` 31/27 → 31/31，
  `<table>` 25/22 → 25/25）。全量暂存扫描 267 个 en 页面、1187 个裸 `~`，修复后正文层
  裸 `~` 清零；余 7 个均位于 URL/链接目标内，不参与 Markdown 定界。全量复建 4864 页，
  linkcheck 覆盖 7395 页 / 1,503,830 条链接、broken=0（本地 `site build --check`）。

- **滚动/首屏性能**（线上 taophilosophy.github.io 全量 4923 页浏览器扫描 + 16 份火焰图定位）：
  - `theme.js` 贴顶态改用顶部 8px 哨兵 + `IntersectionObserver`，移除逐帧 scroll 回调与
    `scrollY` 读取（旧实现移动端 4× 降速下每页 10–35 ms，个别桌面大页 114 ms）；
  - `nav.js` 侧栏当前项定位只在侧栏可见（桌面或抽屉已打开）时执行，避免在窄屏对隐藏的
    整棵目录树做布局测量（旧实现移动端单页 205 ms，/en/b/bayes-theorem/ 首屏长任务）；
  - `toc.js` 标题位置缓存到布局变化（resize、字体、内容高度 ResizeObserver、load）时失效，
    `activate` 只更新前后两个高亮项（旧实现每滚动帧对全部标题读
    `getBoundingClientRect`/`getComputedStyle`，长词条 30–40 ms）。
- **工作流安全**：`pins.yml` 明确同仓注册物例外（`deploy-pages.yml` 内
  `taophilosophy/zola-sep/.github/actions/site-build@v2` 与调用工作流同标签同提交，仅核对标签
  存在；跨仓引用仍强制 40 位 SHA）；`deploy-pages.yml` 为 `poll-window`（≤720 分钟）、
  `poll-interval`（1–3600 秒）加边界并校验 `theme-path` 不含 `..`/绝对路径/反斜杠；
  `release.yml` 继续维护移动标签 `@v2`。**2026-12-23 CodeQL 清零**：`deploy-pages.yml`
  内自引用复合 action 改用 GitHub 同仓自引用语法 `$/.github/actions/site-build`（解析到
  运行提交，天然钉版，消除 `actions/unpinned-tag`）；`sync`/`build` 的 checkout 不再传
  `ref:`（消除两处 `actions/untrusted-checkout/medium`），默认检出 `github.sha`，
  `sync-submodules` 为真时在步骤内以只读 `github.token` fetch 并对齐默认分支最新提交
  （子模块沿用同一令牌，仅步骤内生效不落盘）；发布文档同步。
- **浏览器静态服务器并发加固**：`sepctl-browser` 的 `tiny_http` 服务循环由 1 个 worker
  改为 8 个（`respond` 的响应写入在接收线程执行；多 worker 避免单个慢客户端写阻塞其余请求）。
- **浏览器网络事件保序与现场诊断**：四路 CDP 网络事件从 `tokio::select!`（多流同时就绪时
  随机挑分支，responseReceived 可能先于 requestWillBeSent 被处理，在途计数永不归零、每页
  白等 10 s L2 超时）改为偏左合并流（request → response → failed → finished 顺序轮询）；
  报告新增 `ready_state`、`pending`（在途未响应 URL）与 `server.received`／`respond_errors`
  诊断。已用现场数据定位 2026-12-23 CI 偶发失败：六个 `/` 目标首屏一致停在
  `readyState=loading`，唯一在途请求为带 SRI 的同步脚本 `js/theme-init.js?h=…`（238 次预期
  加载中服务器仅收到 234 次该请求，`respond_errors=0`），且只发生在并发矩阵首批冷启；
  矩阵前新增一页串行预热（`8cd1339`）后连续 4 次独立 CI 运行全部通过。`ci.yml` 同时补
  `workflow_dispatch` 触发便于手动复跑。
- **项目治理与文档**：新增 issue 模板（问题/功能/私密安全入口）与 PR 自检模板；新增
  `docs/README.md` 说明 `docs/2026-12-12-audit` 与两份历史 SECURITY-AUDIT 为归档；
  新增 `SECURITY-AUDIT-2026-12-23.md`。

### 新增

- **标准部署注册物**：新增可复用工作流 `.github/workflows/deploy-pages.yml`
  （`workflow_call`：子模块指针同步/按 `branch = main` 校验、`configure-pages` 解析
  `base_url`、调用注册复合 action `site-build`（传 `--base-url`）、可选 `site-budgets`
  与 `tests/deploy-gates.sh`、上传并部署 Pages）与 `release.yml`（发布 Release 并维护
  移动主版本标签 `@v2`）。`site-build` 复合 action 增加 `base-url` 输入与 Rust 缓存。
  `sepctl site init` 改为生成薄调用工作流（顶层带 `pages: write` / `id-token: write`），
  并在输出中要求用 `git submodule add -b main` 添加主题子模块。
- **站内文档**：`docs/guide/*.md` 迁入 `content/docs/` 随站点构建（新增部署、GitBook 布局
  文档；站内链接使用 `@/docs/*.md`，Tera 字面量用 `{% raw %}` 转义），顶部导航新增“文档”；
  README 同步改为站内文档地址并明确 `-b main` 与 `branch = main` 的理由。
- **演示站身份归一**：根目录 `site.toml` 并入 `zola.toml` 的 `[extra.sep.site]`
  （与文档宣称的规范写法一致），旧 `site.toml`/`sep-site.toml` 兼容层保持不变。
- `sepctl site build` 新增 `--base-url <URL>`（同时用于 `zola build` 与 `--check` 的
  站内链接前缀校验）；新增 `tests/deploy-smoke.toml` 12 条烟雾断言，替代 `pages.yml`
  里手写的 bash 断言块；`pages.yml` 统一走 `site-build` 复合 action 与
  `site build --check`，部署步骤加 `NODE_OPTIONS=--disable-warning=DEP0040` 消除
  deploy-pages 的 punycode 弃用提示。
- `sepctl browser` 线上目标：`--target online --base-url <URL> --urls-file <sitemap|urls>`
  直接扫描实际部署站点（不启动本地服务器；sitemap XML 或每行一个 URL/路径，跨源即报错）。
- `browser` 报告新增全量控制台采集：`console_all`（全部 console API 消息）、`log_all`
  （全部 `Log.entryAdded`，含 deprecation/violation）、`issues`（`Audits.issueAdded`）与主文档
  `status`；`--no-axe` 供全站扫描跳过 axe 注入，`--no-dom` 跳过整页 HTML 外传与 DOM 审计
  （MathJax 重页可达 5 MB，审计单页耗时数十秒）。
- `browser` 火焰图：`--flame-dir <DIR>` 为性能采样页采集 CDP CPU Profile（200 µs 采样、
  加载后滚动整页），产出 `.cpuprofile.json`、`.folded`、单页/按视口聚合 SVG 与
  `flame-summary.json`；`--profile-only` 跳过矩阵只跑性能采样。性能视口口径改为
  390x844（4× 降速）与 1440x900。
- **一站站点命令**：`sepctl site build` 自动识别 GitBook（`.gitbook.yaml`/`SUMMARY.md`）、
  SEP-CN（`docs/zh`+`docs/en`）或普通 Zola 站点，依次完成暂存、`zola build`、Pagefind、
  首图去 lazy 与可选 `--check`（链接/锚点 + `tests/deploy-smoke.toml`）；`sepctl site init`
  生成最小 `zola.toml` 与精简 Pages 工作流。
- **GitBook 构建器下沉主题**：原壳仓 4.6k 行 Rust 构建器迁入 `tools/sepctl-site`（库 +
  兼容 `sep-site-builder` 二进制），新增通用 GitBook 暂存模块（`.gitbook.yaml` root/
  readme/summary、README/index→section、相对 `.md` 与资源链接改写、YAML front matter
  转换、SUMMARY→`toc.json`）。
- **配置统一**：站点身份的规范位置改为 `zola.toml` 的 `[extra.sep.site]`（与 `[extra.sep]`
  同文件），`check-site` 支持直接校验 `zola.toml` 并自动探测；旧 `site.toml`/`sep-site.toml`
  继续兼容读取（优先级：`[extra.sep.site]` > `site.toml` > `sep-site.toml`）。构建器
  `[build]` 同样支持 `[extra.sep.site.build]`。
- 复合 action `.github/actions/site-build`：一个 `uses:` 完成 Zola/Rust/Pagefind（SHA/校验和）
  安装与 `sepctl site build`，站点工作流只保留 checkout + 调用 + 上传/部署。
- 文档重构：README 精简为快速开始/常用配置，完整参考移入 `docs/guide/`（`reference.md`
  归档旧全文，新增 quickstart/configuration/standards）。
- 修复：移动端长标题（如 `Conceptualism/Nonconceptualism`）无断点导致 75px 横向溢出，
  `.sep-entry-title` 增加 `overflow-wrap: anywhere`。
- 性能：`labelMathSvg` 改为按 MutationObserver 变更容器增量入队（微任务合并、已命名容器
  快速跳过），不再每次全页扫描并读取全部 assistive MathML 文本；`scrollActiveIntoView`
  改为 rAF 合并调度并仅在滚动位置变化 ≥0.5 px 时写入。火焰图基线热点
  （5 个公式页 1.99 s / 移动降速 11.0 s；滚动定位 1.07 s）由此收敛。
- 浏览器工具：`BrowserConfig.user_data_dir` 显式指向本次临时 profile，消除连续分片间
  共享默认目录造成的 `ProcessSingleton` 锁冲突。
- 浏览器工具：首请求等待 20 s 并把超时显式记为导航失败（修冷启动并发 6 个 target 时
  在 about:blank 上误做 L3/DOM 审计产生 h1/main 双失败假红）；`math.js` 暴露
  `__sepMathReady`（startup＋typesetPromise＋labelMathSvg 完成），就绪脚本等待它，
  消除“MathJax 未排版完就量布局”的瞬态溢出（如表格内 display 公式）。

### 修复

- **浏览器门禁构建超时**：`sepctl browser --build` 的 `zola build` 超时由 120 s 提到 600 s，避免约 4900 页的站点在 runner 上因构建超过 2 分钟而假失败。
- **公式内 `](` 误判（构建门禁）**：逻辑式 `$[\lambda x\,[\lambda y\,X](g)](f)$` 里的 `](` 让 `transform_segment` 放弃识别行内公式并当成 Markdown 链接，正文被截断且产物出现 `.../g`、`.../f` 死链；`$...$` 的成对判定现在允许内层含 TeX 标记（`\ ^ _ { } [ ]`）时跨过 `](`，图片 alt 里的货币符号仍按原规则排除。
- **相对链接死链（构建门禁）**：逻辑式 `[the *x*: *Fx*](*Gx*)` 被 Markdown 当成相对链接，`transform_segment` 对非 `.md`、非外链、解析失败的目标仍原样保留，产物出现 `.../*Gx*` 死链；现在解析失败的相对目标统一回退为纯文本标签（外部 URL、站内绝对路径与锚点不受影响），并补两组测试。
- **脚注锚点死链（构建门禁）**：`wrap_math` 把 `\$`（字面美元）后的 `$$` 误判为 display math 开标记，
  跨行吞掉后续正文与 `[^note-*]` 引用（`/en/d/decision-theory-descriptive/` 的 `*Figure 3*` 与 27 处脚注引用
  被实体化，linkcheck 报 27 条 `#fr-*` 锚点缺失）；改为先按奇数反斜杠判定转义再识别公式定界符。
  `transform_references` 另按引用可达性裁掉未被引用的脚注定义，避免 Zola 为其中的嵌套引用生成悬空回链
  （196 → 0）。两处均补回归测试。

- `browser --target online` 在部署于子路径的站点（`base_url = https://host/<repo>/`）
  上把 sitemap 绝对 URL 的路径原样当路由、再拼一次 `base_url`，实际请求
  `/zola-sep/zola-sep/...` 导致全量扫描 444/444 假 404。`parse_urls` 现按 `base_url`
  路径前缀剥离绝对 URL（越出前缀直接报错）；纯路径清单仍按相对 `base_url` 的路由处理。
  新增 `parse_sitemap_strips_subpath_base_prefix` 单测。
- **Project Pages 子路径下大量站内 404**：主题模板输出的 `page/section.permalink`
  是根相对路径（如 `/demo/entry/`），浏览器在 `/zola-sep/` 站点上会解析到域名根。
  新增 `sep.href` 组件按 `base_url` 把站内链接归一为绝对 URL，覆盖侧栏、面包屑、
  翻页器、语言切换、分区卡片、预设词条来源等全部输出点；`linkcheck_with_base`
  对「带子路径的 base_url」强制校验链接前缀，并纳入 `site build --check`。
- 侧栏数据与顶部导航的“外链”判定改看原始配置值（`href`/`url` 是否 http(s)/`//`），
  不再把归一后的站内绝对 URL 误判为外链（避免 `sep-external` 与新窗口打开）。
- `browser` 网络事件改为单任务顺序处理：补齐 `requestId → URL/资源类型` 映射（不再用
  `blockedReason` 冒充失败 URL）、修复在途计数被 `ResponseReceived`/`LoadingFinished`
  双递减；响应到达即结束该请求的等待（字体/data: 资源不回 `loadingFinished`，旧逻辑每页白等
  10 s 的 L2 超时）。
- L3 就绪脚本的末帧 `requestAnimationFrame` 增加 750 ms 兜底，Chrome 增加禁用后台节流／
  渲染器降级参数：并行扫描时后台标签页 rAF 可能永不触发（实测单页卡 4 分钟）。
- `Audits` 域的 `NavigationEntryMarkedSkippable`（本工具 about:blank 跳转产生的测量副产品）
  不计入报告 issues。

## [2.2.7] - 2026-12-23

### 性能

- 脚注气泡延迟到空闲时初始化，交互前提前加载。

### 2.2.x 滚动补丁（标签 v2.2.0–v2.2.6）

2.2.0–2.2.6 为同日滚动发布的补丁标签，原 CHANGELOG 漏记，2026-12-25 审计补录：

- **2.2.0**：修复子路径 404、站内文档与标准 GitHub Actions 部署。
- **2.2.1**：治理：新增 issue/PR 模板，标注历史审计档案。
- **2.2.2**：修复：裁掉未被引用的脚注定义，避免 Zola 生成悬空 `#fr-` 回链。
- **2.2.3**：修复：转义美元后的公式定界符误判与未引用脚注导致的死锚。
- **2.2.4**：修复：解析失败的相对链接回退为纯文本，消除 `*Gx*` 死链。
- **2.2.5**：修复：公式内 `](` 被误判为 Markdown 链接。
- **2.2.6**：修复：浏览器门禁的 zola build 超时提到 600 秒。

## [2.1.0] - 2026-12-20

### 新增

- 预设词典层：`static/sep-i18n/presets/<preset>/{zh,en}.toml`（仅 `preset` 非空时加载），
  SEP 专属文案从核心词典移入 `presets/sep-cn/`；新增核心键 `search_loading`、`git_hub`。
- `site.toml` 首选名落地（1.x `sep-site.toml` 兼容回退）；`language_labels` 与构建器
  `[build]` 表进入站点身份契约（`sepctl check-site` 支持自动探测、双文件告警）。
- TOC 分组空 `title` + `key` 按 `i18n[key]` 本地化（`extra_entries`）。
- `sepctl` 新增 `eager-first-image`、`smoke`、`linkcheck`、`site-metrics`；`browser` 新增
  `--public`、`--axe`、`--allowlist`（失败摘要列出网络/日志/console 明细）；`theme-contract`
  新增 E09（README 默认值列）、E10/E11（演示 zola.toml 死键/漏项）。
- 安装文档补 `[markdown.highlighting]` 配置（缺它不会生成 `giallo-*.css`）。
- `[extra.sep]` 新选项：`allowed_schemes`、`search_result_limit`、`search_max_pages`、`csp_extra`。
- 内容钩子契约 `contracts/hooks.md`。
- `site.toml` 可选键 `logo_alt`：品牌 logo 图的 alt 文本（缺省为空；顶栏 logo img 使用）。

### 变更

- 核心 i18n 去掉 SEP 词条键、演示导航键（`nav_*`）与语言名键（`lang_*`）；语言名由
  `site.toml [language_labels]` 提供。
- `anchor-link.html` 去掉按语言码写死的文案分支；`partials/search.html` 去除写死
  `aria-label="Loading"`；页脚/顶栏 GitHub 文案走词典。
- `footnotes.js` 从 `body[data-footnote-back]` 写 `sep-bib-backref` 的 `aria-label`。

### 修复

- `theme.toml`/演示 `zola.toml` 删除死键 `toc_file`，补齐全部选项；README 默认值
  （`math`/`pagefind` 为 `false`）与过时脚本引用修正。
- `config.extra.sep` 缺表时读 `allowed_schemes`／`integrity` 报错：`head-assets`、
  `components/util`、`components/sidebar-data` 先以空表兜底。
- `--no-js` 静态可读性断言校准：面包屑只要求正文页（分区页按设计没有）、TOC 只在正文有
  带 `id` 的 2–6 级标题时要求、侧栏链接下限降至 1 个；CI 的 mobile 分片增跑一张视口的
  `--no-js` 断言（此前无门禁在跑，全量 372 格会误红 144 格）。
- `theme-contract` 新增 E12–E15：`allowed_schemes` token 白名单、`csp_extra` 字符拒、
  `sidebar_source` 路径格式、`preset` 名与预词典存在性（`theme.toml` 与演示 `zola.toml` 同验）。
- `compat.yml` 权限收窄：顶层只 `contents: read`；`issues: write` 仅授 `upstream-alert`／
  `live-sites` 两个不跑上游二进制的作业；上游构建失败时 `check` 步真正以非零退出（旧写法
  `echo status` 让步骤恒成功，开 issue 的 `failure()` 条件永不成立）。
- 新增 `.github/workflows/pins.yml`（每周一 04:43 UTC ＋ 手动）：核验 action 钉版（40 位小写
  hex）与注释所标上游 tag 的对应（注解标签解包到 commit；`# stable` 只输出 note）。
- 三处漂移钉版按核验结果归位：`actions/upload-pages-artifact` → `184611a…`（v5 当前提交）、
  `actions/download-artifact` → `018cc2c…`（v6.0.0 tag）、`dtolnay/rust-toolchain` → `e3de266…`（stable 当前）。

## [2.0.1] - 2026-12-14

### 侧栏

- 左栏的同页锚点（`href` 以 `#` 开头，如分类目录页按正文 H1 生成的分类链接）纳入页内大纲的
  当前项高亮：点击、`hashchange` 与滚动都会更新；右栏大纲隐藏（<80rem）时抽屉内仍跟随。
  跨页目录条目的绝对 URL 不受影响。

## [2.0.0] - 2026-12-13

门禁工具从 `scripts/`（Python/Bash）迁到 Rust `tools/sepctl`。本节只记**行为变化**，
命令名映射与破坏性变更见 `MIGRATION-3.0.md`，兼容矩阵见 `COMPATIBILITY.md`。

### 放宽

- `sep-site.toml` 的 `analytics.service` 改为**大小写不敏感**（`google` / `Google` / `GOOGLE`
  均可）。原 `check-site.py` 只接受严格小写，而 `templates/partials/analytics.html` 的注释、
  它的 `| lower` 实现与 `sep-site` 夹具 F4c 三处都承诺不敏感 —— 门禁是唯一的少数派，按承诺修正。

### 收紧

- `sep-site.toml` 的 `active_match` 改用 Rust `regex` 引擎校验：不再接受反向引用与
  lookaround（`(?=…)`/`(?<=…)`）。与 Tera `matching()` 实际使用的引擎一致，避免"门禁通过、
  构建失败"。现有站点与夹具均不受影响。
- `sepctl i18n` 的"未被模板直接引用"从 `warn` 升级为 `error`，只有显式白名单
  （`sepctl_core::i18n::UNREFERENCED_ALLOW`）里的动态键可豁免。旧脚本打的是 8 条没人会读的
  warn，漏登记的键实质上没有被任何门禁看着。
- `sepctl lock` 新增 `count` 比对：旧脚本在锁文件里写了 `count` 却从不校验，"少一个字体
  文件"只要聚合值没被重算过就发现不了。

### 模板行为

- `math` 与 `pagefind` 在**模板侧的默认值**由 `true` 改为 `false`，与 `theme.toml`、
  README 一直写的默认值一致。
  影响面：只把 `templates/` 复制进站点、**不装成主题**的用法会看到行为变化——不再默认
  加载 MathJax（17 MB）与搜索界面。把主题装进 `themes/` 的站点取 `theme.toml` 的
  `[extra.sep]`，本项对其无影响。
  原因是历史遗留：`base.html` 的 `fallback="true"` 与 `default(value=true)` 写死了
  "默认开启"，而主题文档声明的是"通用主题默认关闭、SEP 预设按需开"。现在两份默认值
  经 `sep-defaults.html` 单点收敛并由 `sepctl theme-contract` 的 E03/E04 守住。

## 1.2.3 — 2026-12-11

### 字体

- 全部 114 个自托管 `@font-face` 由 `font-display: swap` 改为 `optional`：首访不再先显示回退字形再换字（回退字形闪烁），命中缓存后仍用霞鹜文楷／Source Sans；不做字体子集精简。preload Source Sans 400/600/700 三个拉丁文件，界面文字首帧即用；CJK 分包过多不逐个 preload。延迟字体 1.5 s 实测 CLS 0。

### 布局

- 宽屏右栏页内 TOC 跟随正文右缘：`.sep-main` 钉住 `--sep-doc-max`＋两侧内边距，`.sep-layout` 改为左对齐。1280–2560 全宽度实测，正文到左右 TOC 的视觉间距恒定（左 89 px／右 88 px），2560 宽屏不再把右 TOC 拉到正文外 480 px。

### 无障碍与前端标准

- 修 WCAG 2.5.3（Label in Name）：搜索快捷键 `K` 改由 CSS 生成（屏幕阅读器本已 `aria-hidden`），语言切换器 `aria-label` 补当前语言（“语言 简体中文”）。
- 窄屏本地导航由 `div` 改为 `<nav aria-label="本页导航">`（新增 i18n 键 `local_nav`），消除 axe `region` 违规；404 增加隐藏 `h1`，消除 `page-has-heading-one`。
- axe（home／entry／404 × 桌面/移动 × 深浅色）0 违规；壳仓 `tests/quality` 13/13 通过。

## 1.2.2 — 2026-12-10

### 数学

- **恢复 MathJax 4.1.3**（npm `mathjax@4.1.3`，当前最新），撤销 1.2.1 的 3.2.2 降级：
  1.2.1 为绕开 CSP 而降级，属功能换版本，按用户裁定“禁止无安全、功能外的降级”不成立。
- 自托管字形分片 `static/mathjax/fonts/mathjax-newcm-font/`（`@mathjax/mathjax-newcm-font@4.1.3`
  的 `package.json`＋`svg.js`＋`svg/dynamic/*.js`，40 个分片），`static/js/math.js` 设
  `loader.paths.fonts` 指向本地；动态字形不再访问 `cdn.jsdelivr.net`，CSP `script-src 'self'` 下可用。
  同步恢复 `static/mathjax/sre/`（4.1.3 组合件默认启用语音/盲文）。
- 预算：新增 `mathjax_fonts_gzip_kb ≤ 3600`（实测 3,412.6），`mathjax_gzip_kb` 602.8、
  `sre_worker_gzip_kb` 122.4 不变。
- 移除 `options.safe`：MathJax 4 的 tex-svg 单文件不再包含 Safe 扩展（`ui/safe`
  需单独分发并配置 `loader.load`），继续配置会在每个公式页触发
  `MathJax: Invalid option "safe" (no default value).` 控制台告警。公式来自受控
  内容层，站点 CSP 为 `script-src 'self'`，故不再设置该项。
- 补齐 MathJax 4 按需加载的 8 个 TeX 扩展（boldsymbol／braket／bussproofs／mhchem／
  extpfeil／unicode／color／html）与 mhchem 字体扩展：全站扫描中 65 处扩展 404 与对应
  控制台错误清零；`html` 由转换层展开 `\class` 宏时触发。新增文件纳入
  `THIRD-PARTY.lock`（npm `mathjax@4.1.3` /
  `@mathjax/mathjax-mhchem-font-extension@4.1.3`）。

### 搜索

- 修复移动端（及桌面贴顶状态）搜索弹窗按钮几乎不可见：贴顶态白字规则
  `html.sep-at-top .sep-search-btn` 误伤弹窗内同名图标按钮（返回／详细列表／清空），
  近白 `#f9f5f3` 落在羊皮纸底上；规则收窄为 `html.sep-at-top .sep-header .sep-search-btn`，
  弹窗按钮恢复 `--sep-text-muted`（深色主题为对应色）。
- 修复 Pagefind 前缀回退召回过宽：查询词以索引词为前缀时会回退到最长索引词，
  `zzzz`／`xxxx` 召回含单字母 `z`／`x` 的页面（公式与 A–Z 列表），`thesaurus` 回退到 `the`。
  搜索层按公开 API 复核命中证据：正文或标题有词以查询词开头（正常前缀扩展），
  或页面在 `"查询词"` 精确搜索结果内（同词干，保留 running／run／runs 一类词形变化）；
  两者皆无即视为截断回退并丢弃。中文／日文／泰文按字或词典分词，精确集只是前缀集的
  子集（哈贝马斯 7 条 vs 精确 5 条），查询含 CJK 时跳过此门。

### 布局

- 正文宽表包一层横向滚动容器（`theme.js` + `.sep-table-wrap`）：人名表／术语表等
  多列表在桌面端不再把整页撑宽（实测 84／241 px 文档溢出归零，表格在容器内滚动，
  宽度按内容固有尺寸展开）；无 JS 时保留窄屏 `display:block` 兜底。
- 窄屏 MathJax：SVG 容器自带 `min-width=公式宽度`，`max-width` 压不住；让外层
  `.sep-math` 成为横向滚动容器（display 公式块级、行内公式行内块），宽公式在自身
  容器内滚动，不撑宽正文也不裁切（移动端全站 110 个溢出页复测归零）。

### 性能

- 贴顶态类从 `<html>` 收窄到顶栏、本地导航与目录按钮：`sep-at-top` 原先每次跨过
  滚动阈值都触发整页样式重算（39 页抽样火焰图累计 1.45 s，大页面单次 50–70 ms）。
  首帧类仍由 `theme-init.js` 设在 `<html>` 上，`theme.js` 随后转到局部元素再移除；
  样式选择器同时保留 `html.sep-at-top` 回退（无 JS 时仍可用）。

## 1.2.1 — 2026-12-10

### 数学

- `static/mathjax/tex-svg.js` 换为 **MathJax 3.2.2 单文件版**（gzip 659 KB，低于 700 KB 预算），
  删除 `static/mathjax/sre/`（4.6 MB）。原因：4.1.3 的 SVG 输出会按用字向
  `cdn.jsdelivr.net` 动态取 `@mathjax/mathjax-newcm-font` 字形脚本，被本站
  `script-src 'self'` CSP 拦截，公式静默不渲染；3.2.2 把字形路径与 SRE 规则全部内嵌，
  零外联、渲染确定。运行期契约（`span.sep-math`、`options.safe`、`svg.fontCache`）不变。

### 侧栏

- 修正分组标题字号：`.sep-nav-group-link` 被 `.sep-nav a`（0,1,1）压回 14px，
  改为 `.sep-nav .sep-nav-group-link`，回到与 book.bsdcn.org 对齐的 12px／600。

## 1.2.0 — 2026-12-08

### 功能（对齐 zola-vitepress-theme）

- 新增功能开关 `[extra.sep].math` / `.lightbox` / `.copy_code`：页面 → 最近父分区 → 站点
  三级覆盖（`templates/components/setting.html`）；`pagefind` 与 `integrity` 为站点级。
- 新增 `outline_level`（2.0 规范名；1.x 与 `outline` 并存，同名时 `outline` 优先）与
  `[extra.sep].i18n.<lang>` 文案层（词典之上的最高优先层）。
- 代码块复制按钮（`static/js/copy-code.js`，文案走词典 `copy_code_label` / `copied_label`）；
  语言标签读 `pre[data-lang]`。
- 图片缩放：medium-zoom 1.1.2（MIT，`static/js/medium-zoom.min.js` 与许可全文）；
  链接图片、`data-no-zoom`、`prefers-reduced-motion` 不启用；`image` / `figure` 支持 `zoom={false}`。
- 本地 CSS/JS 输出 sha384 SRI（`integrity`，默认开），404 骨架同样带 SRI。
- 结构化数据改为 JSON-LD（`json_encode` + `<` 转义），替换微数据。
- 404 输出 `noindex, follow`；首页补视觉隐藏 h1；导航与侧栏的 `href` / `url` 过滤
  `javascript:` / `data:` / `vbscript:` / `file:`。

### 侧栏

- 新增数据驱动侧栏：`sidebar.<lang>.json` → `sidebar.json` 优先，支持顺序、逐语言标题、
  外部链接、`collapsed` 与活跃高亮；没有数据文件时保持 section 树／片段回退。
- 演示站新增代码块页（中英）；删除两处正文一级标题（题名由模板渲染），产物审计恢复
  “每页恰好一个 h1”。

### 工具与契约

- 新增 Rust 产物审计器 `tools/audit/`：主题资源零外联、引用存在、img alt、h1 数量、
  id 唯一、页内锚点可达与可选的 SRI 检查。
- `check-i18n.sh` 增加 `[extra.sep.i18n.*]` 键集校验。
- fixture 新增 5 个用例（开关、文案配置层、导航 scheme、父分区覆盖、数据侧栏），共 12 个。
- 快照归一化 SRI 哈希；测试快照随演示页与 SRI 更新。

## 1.1.3 — 2026-12-08

### 安全（全量审计修复）

- 站点身份 URL scheme 白名单：`check-site.py` 拒绝 `javascript:`/`data:` 等
  （`github`/`edit_base`/`logo`/`logo_dark`/`og_image`/`nav.url`），fixture 增加拦截用例。
- Vercel 安装链按版本校验 SHA-256（0.23.6 musl x64），未知版本需显式 `ZOLA_SHA256`；
  下载后校验哈希并核对 `zola --version`。
- Vercel 增加安全响应头：HSTS、nosniff、X-Frame-Options、CSP `frame-ancestors 'none'`、
  Referrer-Policy、Permissions-Policy。
- CSP 与 GA 解耦：GA 改为自托管 `static/js/analytics.js` 读取 `meta[name="sep-analytics"]`，
  不再输出内联脚本；`csp.html` 在启用 GA 时自动追加 `googletagmanager.com` 与
  `*.google-analytics.com` / `*.analytics.google.com`，无需 `'unsafe-inline'` 或哈希。
- MathJax 显式钉住 `options.safe`（`\href`/`\class`/`\style`）。
- CI checkout 关闭凭据持久化，三个 job 加超时。
- 新增 `THIRD-PARTY.lock` 与 `verify-third-party-lock.py`，CI 校验第三方产物完整性。
- `.gitignore` 补 `zola`、`.vercel/`。
- 新增 `SECURITY.md`、`.github/CODEOWNERS` 与 README「信任边界」；分析节补同意管理说明。

### 文档

- 全量审计与修复记录见 `SECURITY-AUDIT-2026-12-08.md`。

## 1.1.2 — 2026-12-08

### 配置写法

- `theme.toml` 的 `[extra.sep]` 集中托管全部行为默认值（`outline`、`sidebar`、`aside`、
  `site_title`、`edit_link`、`last_updated`、`og_image`、`sidebar_source`、`csp`），
  写法与 zola-vitepress-theme 一致：站点只写覆盖，Zola 递归合并主题与站点的 `[extra]`，
  把 `templates/` 复制进站点时取模板内置回退。
- 演示站 `zola.toml` 按同一写法列出全部 `[extra.sep]` 选项，并补 `minify_html`、
  `lazy_async_image`、`skip_content_templating` 的注释。
- `sep-site.toml` 按键分组（单值 → 本地化表 → 导航 → 统计）整理注释，补可选键示例与
  `edit_base`（页面带 `source` 时启用编辑链接；演示站页面无 `source`，渲染不变）。
- README 配置章改为“键 / 类型 / 默认值 / 说明”全表，新增与上游写法的对照（采纳项与保留差异）。
- 产物逐字节不变：显式写出的默认值与 `theme.toml` 原值一致，`zola build` 的 179 个产物文件
  SHA-256 全部相同；i18n、站点身份、结构快照与契约 fixture 均通过。

## 1.1.1 — 2026-12-08

### 数学

- MathJax 升级为 **4.1.3 完整分发包**：补 `static/mathjax/sre/`（`speech-worker.js` 与
  `mathmaps/`），修复只带 `tex-svg.js` 时 worker 404、公式不渲染的问题；语音/盲文等
  无障碍能力保留。
- 运行期契约改为 `span.sep-math`：`math.js` 认构建器标记的类名，保留 `$...$` 兜底；
  不再用正则识别 `\(`／`\[`，避免把 Markdown 链接文字里的转义方括号当公式。
- 构建器（壳仓）在数学区把反斜杠/方括号写成 HTML 实体，防止 Markdown 吞掉 `\(`/`\[`；
  闭合 `\]`/`\)` 后紧跟 `](` 的链接文字不参与公式包装。

### 安全与 CSP

- 新增 `[extra.sep].csp = true`：在 `<head>` 最前输出 meta CSP（GitHub Pages 不能设响应头）。
  允许 Pagefind 的 `'wasm-unsafe-eval'`＋同源 worker，MathJax 的 `blob:` worker 与
  `data:` 字体；`style-src` 保留 `'unsafe-inline'`。meta 形式不支持 `frame-ancestors`。
- 首帧主题初始化从内联脚本移到 `static/js/theme-init.js`，CSP 无需维护内联哈希。
- 显式 `target="_blank"` 的导航项与上一篇/下一篇都补 `rel="noopener"`。

### 站点身份与版式

- `sep-site.toml` 新增 `logo_dark`（明暗双 logo）与页脚 `license` 展示；
  `[extra.sep].site_title = false` 可只显示 logo。
- `[extra.sep].sidebar_source` 可指向构建后生成的侧栏全树片段目录（如 `nav`），
  避免每页拉整页首页 HTML；不写则保持首页回退。

### 工程

- 新增 `scripts/check-site.py`（Python 标准库 `tomllib`）校验 `sep-site.toml` 未知键、
  nav 的 path/url 二选一、labels/target/active_match 与 analytics 配置。
- 新增 `scripts/snapshot.py`：导航、侧栏、TOC、题区、文末、页脚与 head 关键片段的结构快照；
  `--update` 重写。
- 契约 fixture 增加组件属性白名单（`onerror`/`onclick` 丢弃）与 `javascript:` 图片地址用例；
  CI 增加结构快照、站点身份校验、latest Zola canary 与 Windows 构建。

## 1.1.0 — 2026-12-08

### 工具链

- 移除 `package.json` 与 Bun/Node 工具链：i18n 契约校验改为 `scripts/check-i18n.sh`（bash/awk），
  CI 不再安装 Bun；主题使用与仓库开发都不需要 Node、npm 或 Bun。
- 主题使用只需 Zola 0.23.6。搜索索引在构建后由 Pagefind 独立二进制生成，中文用
  `pagefind_extended`（GitHub Releases／pip／cargo 均可，无需 npx/npm），README 已写明。

### 分析

- 新增 `templates/partials/analytics.html`：可选 Google Analytics 4（gtag.js）集成。
  默认关闭，未配置时零请求；由 `head.html` 引入，404（`base-bare.html`）不加载。
- 配置放站点根 `sep-site.toml` 的 `[analytics]`：`service`（默认 google）、`id`（GA4 `G-` 格式）、
  可选 `respect_dnt`（Do Not Track / Global Privacy Control）与 `send_page_view`。
  兼容 Zola 生态的 `zola.toml [extra.analytics]`，`sep-site.toml` 优先。
- ID 做 `^G-[A-Z0-9]+$` 格式校验，不合法时整段不输出，避免配置值进入脚本。
- 输出官方写法：`preconnect` + `async gtag.js` + `gtag("config", id)`；启用后浏览器向
  `googletagmanager.com` 发请求，合规由站点负责。
- 契约 fixture 增加分析用例：默认无请求、配置后输出（含 preconnect）、非法 ID 不输出、
  `config.extra.analytics` 回退、`respect_dnt` 命中时连 preconnect 都不发、`send_page_view=false`
  参数；CI smoke 增加“演示站默认零分析请求”断言。
- `base.html` / `base-bare.html` 增加 `head_start` block（`<head>` 最前），站点可先放 CSP meta；
  分析脚本位于 `head_extra` 之后。

## 1.0.1 — 2026-12-07

- **字体（全部自托管，SIL OFL 1.1）**：简体中文正文与界面改用霞鹜文楷 GB，代码等宽改用
  霞鹜文楷等宽 GB（`cn-font-split` 按 unicode-range 分包，`fonts.css` 约 340 个 `@font-face`）；
  英文正文与界面改用 SEP 官网同款 Source Sans Pro（拉丁／拉丁扩展，400/600/700）。
  移除原 LXGW WenKai Screen 的 97 个子集。
- **首页搜索框与 H1 对齐**：`body.is-home` 下搜索按钮改为绝对定位，按正文盒居中几何计算左缘
  （`100%` 以 sticky 顶栏为基准，不引入滚动条误差）；1024–2560 实测与 H1 同列。
- **左侧目录全站一致**：入口页服务端仍渲染当前分支作无脚本兜底，脚本从同语言首页取同一份
  完整目录换入并把当前行滚到侧栏中部；完整树约 300 KB，逐页内联会使产物超过 GitHub Pages
  1 GB 上限，故采用一次同源文档解析。分组折叠状态与 `sessionStorage` 继续沿用。
- **译文首页识别**：`section.relative_path` 带语言后缀（`_index.en.md`）时也置 `is_home`，
  英文首页不再误判为文档页（此前左栏不展开、搜索框不对齐）。

## 1.0.0 — 2026-12-07

主题契约冻结。模板层按 Tera 2.4（Zola 0.23.6）重排，页面输出与 0.4.x 兼容，
但 i18n 文件位置与覆盖方式有迁移项（见 `MIGRATION-1.0.md`）。

### i18n

- 主题词典从 `i18n/` 迁到 `static/sep-i18n/`：`load_data` 会按“站点根 → 站点 static →
  主题 static”解析，主题不再需要知道自己的目录名；站点把主题装到任意目录都能取到默认词典。
- 界面文案改为六层合并：主题 en → 主题默认语言 → 主题当前语言 → 站点 en →
  站点默认语言 → 站点当前语言。站点根 `i18n/<lang>.toml` 只写差量即可，缺键自动回退。
- `anchor-link.html` 同样读主题词典与站点覆盖；不再硬编码 `themes/zola-sep`。
- 语言菜单的 `lang_*` 键加运行时兜底；`og:locale` 缺键时不输出。
- 新增 `bun run check:i18n`：键集一致性、模板引用完整性、值不得含引号/反斜杠（CSS 注入约束）。

### 组件

- `templates/components.html` 拆为 `templates/components/{util,nav,sidebar,toc,content,error}.html`，
  共 14 个组件；Tera 全局注册，调用方无需改动。
- 组件补类型标注（`items: array`、`min/max: integer`、`@config: map` 等）。
- `{% set x = <component /> %}` 取代 `{% set x %}...{% endset %}`，减少空白控制噪音。
- `image`：深浅色两张图各自读取 `get_image_metadata`（修复浅色图复用深色图宽高的缺陷）；
  支持 `...attrs` 透传少量合法属性。
- `figure`：支持 `...attrs` 与块形式 body 图注（body 以 HTML 输出，调用方需确保内容可信）。
- `badge`：`type` 白名单归一，未知值按 `tip` 处理。
- `sep.rel_path`：`mailto:`/`tel:`/`ftp:`/`data:` 等 scheme 与空 href 输出空串，不参与高亮比较。
- 侧栏与分区卡片的 `get_section` 加 `allow_missing` 并回退默认语言；缺译文不再中断构建。
- 首页侧栏 `expand_all` 在递归中正确传递（“展开整棵目录”语义成立）。

### 骨架与可访问性

- 新增 `base-bare.html`（无导航骨架）与 `partials/head-assets.html`、`partials/scripts.html`；
  `404.html` 改为 `extends base-bare`，样式只加载一份。
- `base.html` 增加 `head_extra`、`content_before`、`content_after`、`body_end` 扩展 block，
  站点可用 `super()` 追加而不必复制整份模板。
- `<html>` 增加 `dir="{{ text_direction() }}"`；RTL 语言开箱可用。
- 导航屏加 `role="dialog"`、`aria-modal` 与 Tab 焦点陷阱；搜索结果为 `aria-live`；
  TOC 当前项带 `aria-current="location"`；正文宽表格补 `tabindex` 便于键盘横向滚动；
  补 `forced-colors` 边框。
- 词条页输出 schema.org `ScholarlyArticle` 微数据；补 `hreflang="x-default"`。

### 工程

- 新增 `package.json`（bun）：`build`、`check`、`check:i18n`。
- 新增 `scripts/fixture-build.sh`：主题改名、无 `sep-site.toml`、单语、RTL 四条契约路径；
  CI 在构建后运行 i18n 校验与 fixture。
- README 重写为契约文档；`MIGRATION-1.0.md` 给出 0.4.x 升级步骤。

## 0.4.3 — 2026-12-07

- **移动端宽表格**：`<60rem` 时 `.sep-entry-body table` 改为 `display:block; overflow-x:auto`。
  此前多列表格（如 `cellular-automata` 的 10 列表）把 320px 视口撑到 515px，整页横向滚动、
  右侧列不可达；修复后视口回到 320，表格在正文列内横向滚动。
- **移动端汉堡按钮**：`.sep-hamburger` 加 `flex: none`，顶栏空间紧张时不再被压到 22.7px 宽
  （320px 实测恢复 36px）。
- **安全加固**：搜索结果摘录不再直接 `innerHTML`，改为白名单重建（只保留文本与 `<mark>`）；
  畸形 URL hash 的 `decodeURIComponent` 不再中断大纲与脚注脚本。

## 0.4.2 — 2026-12-07

- **顶栏导航基线**：`.sep-topnav-list > li` 显式 `margin: 0`，挡住 `base.css` 正文规则
  `li + li { margin-top: .25em }` 的外溢。此前第二项起整体下移 4px，首项（如“首页”）
  与后续项（如“分类目录”）文字基线相差 2px；1280px 实测四项 top／文本基线现已一致。
- **脚注锚点与返回原文**：`footnotes.js` 不再覆盖 Zola 原引用 id（`fr-<key>-<n>`），
  References 列表的“返回正文引用”指向它；气泡回链则指向另插的 `fnref` 锚点，
  避开 littlefoot 按引用 id 剥离回链的规则，气泡内“↩”得以保留。列表回链由
  builder 输出 `data-key` 占位，脚本运行时解析，避免 Zola 链接检查器把自生成锚点
  判为缺失。

## 0.4.1 — 2026-12-06

- 题区不再硬编码 `en`／`zh`：镜像／译文按 `page.lang != default_language` 判断；作者分隔符与版次格式
  改由 i18n 键 `author_separator`、`edition_format`／`edition_format_short` 提供。
- 深浅色初始化与跟随系统不再写 `localStorage`；只有用户点击切换才持久化，系统偏好变化继续生效。
- 标题标签在 `doc_title == config.title` 时不再重复拼接站点名。
- 品牌 logo 支持绝对 URL，本地路径加 `cachebust`。
- `zola.toml` 的 `compile_sass`／`build_search_index`／`generate_feeds` 补审计说明
  （原生 CSS；Pagefind 中文分词；feed 需逐语言开启）。

## 0.4.0 — 2026-12-06

- **界面文案随主题交付**：新增 `i18n/zh.toml`、`i18n/en.toml`，base／组件／404／anchor-link 统一用
  `load_data` 读取（站点根 `i18n/<lang>.toml` 可整份覆盖，缺语言退英文）。站点 `zola.toml`
  不再需要复制 `[translations]` 与 `[languages.<code>.translations]`，翻译键只留在主题仓。
- **站点身份与主题解耦**：品牌、副标题、仓库、编辑入口、分享图与顶部导航改由站点根目录的
  `sep-site.toml` 提供，主题用 Zola 官方 `load_data` 读取（按修改时间缓存），不再依赖
  `config.extra` 或构建器注入；本地化字段统一写成 `{ zh = "...", en = "..." }`，导航标签写 `labels`。
  主题演示站自带 `sep-site.toml`，CI 覆盖此契约。
- **品牌链接按语言回家**：英文页顶栏品牌此前指向中文首页（`config.base_url`），改用
  `get_url(path="/", lang=lang, trailing_slash=true)`。
- **根 404 双语**：Zola 0.23.6 全站只生成一个根 404.html，模板拿不到访问路径语言；
  改为静态列出 `config.languages` 全部语言（同 tabi／abridge 做法），不再用脚本嗅探路径。
  新增翻译键 `not_found_title`、`not_found_body`、`not_found_home`。
- **首页起点高度**：<80rem 首页恢复本地导航条，与分类目录等页面内容起点一致（此前首页少 48–52px）。
- **资源缓存**：CSS、JS、MathJax、littlefoot 的 `get_url` 加 `cachebust=true`；littlefoot 地址经
  `<meta name="sep-littlefoot">` 注入，主题更新后不再命中旧缓存。
- **大纲跟随**：`toc.js` 改用 `getBoundingClientRect()+scrollY` 计算标题位置，底部判定改用
  `document.documentElement.scrollHeight`，避免定位祖先与 `body` 高度造成偏差。
- **主题默认值**：`theme.toml` 只保留 `[extra.sep] outline` 默认；演示站 `zola.toml` 不再重复站点身份。
- **CI**：Zola 安装改用 `taiki-e/install-action`（`zola@0.23.6`，按 SHA 钉 action），
  不再 `curl | tar` 后 `sudo install`。

## 0.3.3 — 2026-12-06

- 窄屏（用户 2026-12-06 缺陷清单）：
  - 顶栏品牌长题在 `<48rem` 自动换行（三行封顶），320px 可完整显示“斯坦福哲学百科全书”。
  - “本页目录”浮动面板改以本地导航条为定位上下文：`<60rem` 铺满整条（390px 实测 343px，原 107px），`≥60rem` 右侧 20rem。
  - 导航屏背景保留顶部 4rem `--sep-band` 色带，浅色主题下顶栏白字不再落到纸色背景上。
- 题区元信息统一为 `0.9rem`、去掉斜体（作者／译自／首发／修订同一字号）。
- 英文界面文案：主题按钮 aria/title 由 `data-label-light`／`data-label-dark` 注入；脚注回链 aria 取 `body[data-footnote-back]`；新增翻译键 `theme_to_light`、`theme_to_dark`、`footnote_back`。
- 修复顶栏快捷键提示与搜索弹窗共用 `.sep-search-keys` 导致 `48–60rem` 溢出：顶栏改用 `.sep-search-shortcut`。
- 修复 littlefoot 从未初始化：Zola 0.23 脚注链接为绝对 URL，原选择器 `a[href^="#"]` 恒空；改为从 URL hash 取定义 id，并清理 Zola 原生空脚注区与重复回链。

## 0.3.1 — 2026-12-05

- 合规复核（对照 Zola 0.23.6 官方文档、Tera v2 与 Pagefind 文档）后的修正：
  - `section.html` 的子分区取数补 `lang`（英文分区页此前会串到默认语言的子分区卡片）。
  - `hreflang` 与语言菜单对“默认语言条目 `lang` 为空串”的文档契约做兼容（0.23.6 实测是真实语言码，两种都接受）。
  - 去掉冗余的 Pagefind `lang` 过滤与隐藏标记：Pagefind 按 `<html lang>` 自动分索引并只搜当前语言（官方文档）。
  - `image` 组件的 `src/dark/light` 接受绝对 URL。
  - 锚点 `aria-label` 本地化（新增翻译键 `anchor_link`）；`html.has-local-nav` 只在渲染顶栏时挂。
- 演示站新增“英文分区页子分区卡片全在 /en/”验收项。

## 0.3.0 — 2026-12-05

- 版面改按 FreeBSD-ask `.vitepress/theme/custom.css`：侧栏 17rem／≥1200px 18rem／≥1440px `clamp(18rem, 15vw, 22rem)`；
  正文列 `min(68rem, 100%)`；版心 90／110／120…130rem 三档（≥1920px 110rem、≥2560px 130rem）；右栏 ≥1280px 出现。
  撤掉 75vw／1200px 封顶。
- 侧栏：分组可折叠（折叠按钮、ARIA 状态），状态记入 sessionStorage；当前页分组及祖先自动展开；
  分区可用 `[extra] sidebar = "open"/"closed"` 控制。修复英文页侧栏取到默认语言内容的缺陷（`get_section` 需带 `lang`）。
- 窄屏本地导航条：打开目录、本页大纲下拉（原生 `<details>`）与回到顶部；<48rem 的导航屏列出导航链接（分组为手风琴）。
- 顶部导航：支持 `items` 下拉分组、嵌套分组、当前页高亮；外链标记与图标。
- 逐页开关：`sidebar/aside/outline/prev/next/edit_link/last_updated/layout/navbar/page_class/image`。
- 提示块（GitHub alerts）、`badge`/`image`/`figure` 组件、外链图标（`external_links_class`）、
  分享卡片 OG/Twitter meta（含 `og_image`）。
- 搜索框重写：结果按“词条 › 小节”面包屑、详细列表（localStorage 记忆）、限并发渐进渲染、
  查询记忆、清空/关闭按钮、快捷键提示；`data-pagefind-ignore` 标记标题锚点，标题与摘录不再带 `#`。
- 移除 `content-visibility: auto`（长词条页里占位高度会让大纲高亮错位）；移除 CSS 隐藏正文 H1 的兜底规则，
  构建器已剥离重复 H1，分类目录等页面的分区 H1 现在正常显示。
- 主题仓补 `.gitattributes`（`* text=auto eol=lf`），全仓行尾归一为 LF。

## 0.2.0 — 2026-12-04

- 版面：正文列 `min(75vw, 1200px)`、壳宽放开；1500px 以下左右栏收窄为 224/200px。
- 顶栏：品牌居左栏中线，搜索按钮起于左栏末端再右移 10%，语言/深浅色/GitHub 居右栏中线。
- 题区：作者、译自（中文页指向本站英文词条）、首发、实质修订按序置顶；文末不再重复版本钉。
- 文末：对齐 VitePress VPDocFooter，编辑此页在左、翻译项目最后更新在右，上一篇/下一篇用 Zola `page.lower`/`page.higher`。
- 搜索：VitePress 式按钮与快捷键，弹窗桌面 900px／移动整屏，结果键盘导航与查询保持，Pagefind 按语言过滤。
- 目录：右栏 TOC 只取 2–3 级；侧栏与 TOC 当前项自动滚入视野。
- 背景：顶部色带改为随文档滚动，不再固定覆盖正文。

## 0.1.0 — 2026-12-03

- 初始主题骨架：顶部导航、左栏 section 目录、右栏 `page.toc`、页脚。
- SEP 配色：羊皮纸底、cardinal 红、题区横幅、版本钉、深浅色。
- 不做中英文比较阅读（2026-12-03 裁定），只保留单语阅读版式。
- Pagefind 搜索入口（按需加载）；MathJax 按需加载。
- 演示站与 GitHub Actions 构建。
