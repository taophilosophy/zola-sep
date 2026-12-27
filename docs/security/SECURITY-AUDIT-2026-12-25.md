# 主题与部署站点全量审计与修复（2026-12-25）

- 审计对象：
  - 主题仓 `taophilosophy/zola-sep`：基线 `a031caf`（`v2.2.7` 之后 21 个提交），
    发布目标 `v3.0.0`
  - 部署壳仓 `taophilosophy/taophilosophy.github.io`：基线 `d1f9094`（含
    `zola.toml`、`deploy.yml`、`quality.yml`、`tests/`）
  - 实际内容站 `SEP-CN` 与线上 `https://taophilosophy.github.io/`（只读审计；
    不修改内容仓与词条数据）
  - 上游 `getzola/zola` `v0.23.6` 源码（`components/templates`、`components/content`、
    `components/site`、`components/config`、`tools` 文档）与其他主题的对照
- 范围：功能、安全、标准化/规范化、测试覆盖、Zola 原生适配与去 hack
- 结论：修复 **17 项确认缺陷/规范问题**（含 2 项高、6 项中、其余低/信息），
  主题仓升至 **3.0.0**；线上部署链纳入质量前置与产物清洁断言。未声明任何未核证的
  标准认证；“符合”仅指本项目基线内的可验证判据。

## 1. 范围与方法

- 只读审计基线：`git -C zola-sep archive a031caf` 全量跟踪文件（424+ 文件）；
  壳仓 `d1f9094` 与 `10d9038` 差异；线上以 HTTP 实际抓取核验，不以配置宣称代替。
- Zola 行为一律以 **v0.23.6 源码**为准，并在临时目录实跑验证，包括：
  - `ignored_content` 用 globset 对完整路径匹配，`toc.*.json` 命不中 `content/` 下文件，
    必须写 `**/toc.*.json`（实测复现）；
  - `load_data` 搜索路径 = 站点根 → `static/` → `content/` → 输出目录 → 主题 `static/`；
  - 内置 `internal/alias.html` 由主题层无法覆盖（主题前缀只对未注册名生效），
    **站点层 `templates/internal/alias.html`** 才覆盖（实测）；
  - Zola 的 `alias` 模板上下文只有 `url`，不引用 `config`/`lang`。
- 线上核验（修复前）：
  - `https://taophilosophy.github.io/toc.doc.a.zh.json` → 200（58,710 B）；
  - `https://taophilosophy.github.io/metrics.json` → 200，含 `public_mb/html_mb` 等内部指标；
  - `/a/abduction/` JSON-LD `datePublished` 为「2011年3月9日」；`/summary/`、`/progress/`
    等非词条页同样输出 `ScholarlyArticle`；
  - `/en/` 标题重复品牌：「Stanford Encyclopedia of Philosophy — English source text —
    Stanford Encyclopedia of Philosophy — English Source」；
  - 词条页无自引用 `hreflang`；`/zh/a/abduction/` 别名页 200、无 `noindex`/`canonical`；
  - 历史 `quality.yml` 在 `10d9038` 失败（`/a/abduction/` 6/12 次失败、`readyState=interactive`、
    15–19 个在途未响应请求）而同一提交 `deploy.yml` 成功。

## 2. 发现与处置

| ID | 级别 | 位置 | 问题 | 处置 |
| --- | --- | --- | --- | --- |
| SEC-085-01 | high | 壳仓 `zola.toml`、`sepctl`、线上 | 构建期 TOC JSON 与 `metrics.json` 随站点公开（115 个 TOC 约 11 MB） | 壳仓与演示站 `ignored_content` 改为 `**/toc.*.json`/`**/sidebar*.json`；`site build` 渲染后清理 `public/` 的 `toc.*.json`/`sidebar*.json`；`site-metrics` 改写 `--out`（默认 `reports/metrics.json`）并拒绝写入 `public/`；部署链加产物清洁断言。单测覆盖清理安全（拒符号链接）与输出边界 |
| SEC-085-02 | high | 壳仓 `quality.yml` / `deploy.yml`；`sepctl-browser` | 质量门禁与部署链游离，质量失败仍可上线；浏览器门禁因本地服务器队头阻塞与同页多变体自竞争产生假红 | `quality.yml` 增加 `workflow_call` 并调整任务级 `concurrency`；`deploy.yml` 新增 `quality_gate` 前置；本地静态服务器改为“接收 worker + 每请求线程写响应”，同页变体串行、跨页并发；报告新增 `stall` 诊断（不放宽判定）；补服务器并发回归测试。E2E 词条页 12 次加载 0 失败 |
| SEC-085-03 | medium | `templates/presets/sep-cn/page-meta.html`、`sepctl-site` | JSON-LD/`citation_publication_date` 写入本地化日期；所有页面被标成 `ScholarlyArticle` | 构建器新增 `first_published_iso`/`substantive_revision_iso`（`YYYY-MM-DD`）与展示文本并列；模板优先机器字段、`citation_publication_date` 输出 `YYYY/MM/DD`；非学术页改输出 `WebPage`，`citation_*` 仅学术页输出；单测覆盖日期解析与缺省回退 |
| SEC-085-04 | medium | `templates/base.html` | 内容标题已含品牌时重复追加站点名，英文首页长标题重复品牌 | 拼接前比较 ` — ` 首段，任一方向包含即不追加；保留 `config.title` 缺省夹具兼容；快照与 smoke 回归 |
| SEC-085-05 | medium | `templates/partials/head.html` | `hreflang` 缺少自引用（仅输出其他语言版本） | 每个语言版本输出指向自身的 `hreflang`（默认语言页同时拥有自引用与 `x-default`） |
| SEC-085-06 | medium | 别名页（Zola 内置 `internal/alias.html`） | `/zh/...` 跳转页无 `noindex`、无 `canonical`，可被索引为重复入口 | `sepctl site build` 在站点 `templates/internal/alias.html` 缺失时写入 `noindex, follow` + `canonical` 脚手架（已有则覆盖保护），单测覆盖“仅写一次、不覆盖” |
| SEC-085-07 | medium | 骨架词条页 | 1,865 条仅 H1 的占位页进入索引与 sitemap，薄内容页污染检索 | 构建器按原始正文判定 `stub`（恰一行 H1）写入 `[extra].stub`；`head.html` 对 `[extra].stub` / `[extra].noindex` 输出 `noindex, follow`；`body_is_stub` 单测覆盖真/假形态 |
| SEC-085-08 | low | `templates/base.html`、`theme.toml`、`theme_contract.rs`、README/docs | `outline_level` 旧别名：文档宣称 `outline` 优先而代码 `outline_level` 优先，且 3.0 前兼容层口径漂移 | 3.0 移除 `outline_level`（模板/schema/README/豁免表/测试清理），迁移见 `MIGRATION-3.0.md`；theme-contract 全绿 |
| SEC-085-09 | low | `templates/base-bare.html` | SRI 默认值写字面量 `true`，绕过 `sep-defaults.html` 单点 | 改为捕获 `sep.default key="integrity"` 后判定；404 产物 SRI 行为不变 |
| SEC-085-10 | low | `MIGRATION-3.0.md` | 文件内容误为 2.0 迁移稿 | 重写为真实 3.0 迁移指南（破坏性变更、迁移清单、`@v3`）；2.2.x 滚动标签补录 CHANGELOG |
| SEC-085-11 | low | `CHANGELOG.md` | v2.2.0–v2.2.7 标签无对应条目；Unreleased 未收口 | 新增 `[3.0.0]` 条目与本轮审计摘要；补录 2.2.x 滚动补丁 |
| SEC-085-12 | low | `.github/workflows/deploy.yml` | 部署 build 固定 `ref: main`，触发提交与实际构建内容可漂移 | push 事件检出 `github.sha`，schedule/dispatch 用 `main`；写 `public/build-info.json` 与运行摘要记录三仓 SHA（只含公开哈希） |
| SEC-085-13 | low | `tools/sepctl/src/cmd/sitecmd.rs` | `site init` 生成 `@v2` 工作流与旧模板，3.0 站点会引用旧主版本 | 更新为 `@v3`，文档与 README 示例同步；`pins.yml` 同仓标签示例同步 |
| SEC-085-14 | info | `content/docs/configuration.md` 等 | 新增行为缺少文档说明 | 补 3.0 变更节（`outline_level`、产物清理、`metrics` 输出、`noindex/stub`、JSON-LD 分型、机器日期）；`deployment.md` 补清洁/别名页说明 |
| SEC-085-15 | info | 壳仓 `tests/deploy-smoke.toml`、主题 smoke | 既有烟雾断言未覆盖本次回归 | 主题 smoke 增至 14 条（含 `WebPage`、自引用 `hreflang`、`datePublished`）；壳仓 smoke 增至 6 条（词条 ISO 日期、`/summary/` `WebPage`、`/zh/...` 别名 `noindex`+`canonical`、stub `noindex`、英文首页标题与三向 `hreflang`） |
| SEC-085-16 | info | SEP-CN `AGENTS.md`、`rules/05/site.md` | 部署机制描述仍为旧的「30 分钟定时 / push 已撤除 / builder CLI」 | 记录为残余：内容仓正在并行作业（085 审计规格卡），本轮不修改内容仓规则文档；建议按壳仓 `README.md`/`deploy.yml` 同步 |
| SEC-085-17 | info | 壳仓 `tools/poll-upstream.sh`、`zola.dev.toml`、`pins.yml` | `poll-upstream.sh` 对远端失败静默（`changed=false`）；`zola.dev.toml` 为本地忽略的旧配置；`pins.yml` 不扫描主题子模块 action | 记录为残余风险（未改变行为）；建议后续单独加固 |
| SEC-085-18 | low | `tools/sepctl/src/cmd/browser.rs` | `browser --build` 的 Pagefind 索引超时 300 s；4864 页未压缩站点在慢盘本机实测超过 300 s 被终止（压缩版全量构建索引 143 s） | Pagefind 超时与 zola build 对齐为 600 s（注释记录实测依据）；不改变判定口径 |
| SEC-085-19 | high | `tools/sepctl-browser/src/lib.rs` 预热段 | 部署流程 `quality_gate` 在 2-vCPU runner 上：首页 12 次通过、`/a/abduction/` 前 9 个加载（按视口/主题顺序）全部停在 `readyState=loading`，唯一在途为带 SRI 的 `js/theme-init.js`，后 3 个通过；原预热 `new_page(base_url)` 后立即 `close()` 并未等待加载，等于未预热还中止了一次 SRI 请求 | **3.0.1 修复**：预热显式导航并轮询到 `readyState=complete` 且 `sepSyncHighlight` 已定义再关闭，失败重试一次（75 s/次，总上限约 180 s）；本地 5 轮重复 + 新预热 12/12 通过。报告摘要增服务器 `respond_errors` 与 `theme-init.js` 计数；壳仓 quality 失败时上传 `reports/` 工件 |

## 3. 测试与回归验证

主题仓（`C:\Users\ykla\Documents\zola-sep`，2026-12-25）：

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings -D unsafe_code` | 通过 |
| `cargo test --workspace --locked` | **326 passed / 0 failed**（17 sepctl + 10 i18n + 8 site + 81 browser + 139 core + 64 site + 7 security） |
| `sepctl theme-contract` | 通过：31 模板，26 键，23 默认值，README 26 键 |
| `sepctl snapshot` | 通过：4 用例（无 diff） |
| `sepctl smoke public --cases tests/deploy-smoke.toml` | 通过：14 条用例 |
| `sepctl i18n` / `fixtures` / `jsonld` / `lock` / `audit public --expect-integrity` | 通过（含在 16 条文本门禁） |
| `zola build` + `zola check --skip-external-links` | 通过；`public/` 无 `toc.*.json` |
| `sepctl browser --target local --build --only /demo/entry/ --fail-on serious` | 12 次加载，0 失败（串行同页变体） |

壳仓与部署站（本地实跑，2026-12-25，主题 `ef1f46c` + 内容 `f2886c31`）：

| 检查 | 结果 |
| --- | --- |
| `sepctl site build --minify --check`（壳仓） | 通过：stage sep-cn → zola build → purge → Pagefind → linkcheck → smoke |
| 全量 linkcheck | `pages=7395 links=1511396 broken=0 ignored=29` |
| 部署烟雾断言（`tests/deploy-smoke.toml`） | 通过：6 条用例（ISO 日期、`WebPage`、别名/骨架 `noindex`、英文标题与三向 `hreflang`） |
| 产物清洁 | `public/` 无 `toc.*.json` / `sidebar*.json` / `metrics.json`；`templates/internal/alias.html` 已生成并生效（别名页含 `noindex, follow` + `canonical`） |
| 站点体积预算（`--out reports/metrics.json`） | `budget=ok`（`public_mb=788.2` ≤ 900，`html_mb=511.1` ≤ 520，`js_gzip_kb=33.1` ≤ 34） |
| 页面抽检 | `/a/abduction/` JSON-LD `datePublished=2011-03-09`、`citation_publication_date` 存在；`/summary/` 为 `"@type":"WebPage"`；`/en/` 标题为 `Stanford Encyclopedia of Philosophy — English source text` 且 `hreflang=en/zh/x-default` 齐全；`/a/abelard/` 骨架页 `noindex, follow` |
| 壳仓质量门禁浏览器部分 | 主题演示站 `/demo/entry/` 12 次加载 0 失败；壳仓 `/a/abduction/` 的 `browser --build` 本机因 Pagefind 300 s 超时暴露（已修至 600 s，CI runner 复跑确认） |

## 4. Zola 原生适配结论（保留与新增）

- **新增原生机制**：`ignored_content = ["**/toc.*.json", "**/sidebar*.json"]`（利用 Zola
  自带资产过滤，而不是仅靠构建后删除）；站点层 `templates/internal/alias.html` 覆盖内置
  别名模板（主题层无法覆盖，已实测）；`[extra].noindex` + `[extra].stub` 走普通模板；
  JSON-LD 机器日期使用 Zola 暴露的 front matter 字段。
- **保留的非原生实现及理由**：SEP-CN 内容后处理（H1 去重、文献/脚注重排、数学隔离、
  相对链接改写）必须在构建器完成，Zola 0.23.6 无对应内容钩子；Pagefind 承担中日韩搜索
  （Zola 内置索引无 CJK 分词）；MathJax 按需加载与 SVG 可访问名补全；`sepctl-browser`
  的 CDP 就绪判定与 axe 注入。
- **上游约束**：`load_data` 不设独立 `data/` 根，构建期 JSON 必须放 `content/`（或
  主题 static）并由 `ignored_content` 排除；`page.extra` 在模板中以 `extra` 暴露；
  404 模板无 `current_url`/`page` 上下文；浏览器测试在 Chrome 159 下验证。

## 5. 残余风险与未在本轮实施

1. **SEP-CN 内容仓文档漂移**（SEC-085-16）：并行会话仍在编辑内容仓，本轮不改
   `AGENTS.md`／`rules/05/site.md`；已在 §7 补遗中用隔离 worktree 关闭。
2. **进度页与骨架页内容策略**：骨架页已自动 `noindex, follow`，但 `/progress/` 仍是
   2026-12-18 的静态快照（由内容仓 `sep progress` 生成）；该页对读者的公开范围与
   生成时机由内容仓决定。
3. **体积预算**：`tests/site-budgets.toml` 的 `html_mb` 与 `public_mb` 余量偏低
   （实跑约 `511.1/520` 与 `788.2/900`）；本轮未修改阈值，后续若超限优先拆分大索引页
   或按实测放宽，不要静默改门禁。
4. **部署缓存/SRI**：GitHub Pages 的 10 分钟 HTML 缓存窗口与 `?h=` SRI 存在旧 HTML
   引用新资源的理论窗口；需要 Pages 层缓存策略或资源保留机制才能根治，本轮只记录。
5. **`poll-upstream.sh` 静默失败与 `pins.yml` 未覆盖主题子模块 action**：已在 §7 补遗
   修复；`zola.dev.toml` 过期配置仍列入后续治理（本地预览档，不进入部署）。
6. **CSP 嵌入边界**：meta CSP 不支持 `frame-ancestors`；GitHub Pages 无法下发响应头，
   维持已知边界并在 `content/docs/standards.md` 记录。
7. **未核证声明**：本轮不宣称 WCAG/ISO/SOC 等认证；标准对接仅做条款级检查与本地实测。

## 6. 关联产物

- `MIGRATION-3.0.md`（3.0 迁移指南）
- `CHANGELOG.md`（`[3.0.0]`、`[3.0.1]`、`[3.1.0]` 与 2.2.x 补录）
- 主题代码与测试（见 `git diff a031caf`，发布提交 `v3.0.0`／`v3.0.1`／`v3.1.0`）
- 壳仓 `taophilosophy.github.io` 的 `zola.toml`、`.github/workflows/deploy.yml`、
  `.github/workflows/quality.yml`、`tests/deploy-smoke.toml`（同轮提交）

## 7. 补遗（2026-12-26，v3.1.0／壳仓／SEP-CN）

1. **sitemap 与抓取策略对齐**（承接 SEC-085-07）：新增 `templates/sitemap.xml`，按与
   `partials/head.html` 相同判据排除 `[extra].stub` 与 `[extra].noindex = true` 页面；
   F16 `sitemap` 契约夹具（6 断言）实测保留页在 sitemap、stub/noindex 不在 sitemap 且
   页面本身仍输出 `noindex, follow`。主题契约夹具增至 18 用例 / 59 断言 / 18 次构建。
2. **smoke 支持非 HTML 产物**：`sepctl smoke` 的 `path` 可直接命中已存在的文本文件
   （如 `/sitemap.xml`），单测覆盖；壳仓 `tests/deploy-smoke.toml` 增加 sitemap 断言。
3. **壳仓 `poll-upstream.sh` 不再静默失败**：远端读取失败或返回空值、`submodule update`
   失败、子模块 `pin_to_main` 的 fetch/checkout/merge 失败均显式报错并在窗口结束以退出码 3
   失败，不再输出 `changed=false`；用临时本地仓库验证 `changed=false`／`changed=true`、
   指针推进与子模块保持 `main` 分支（ALL PASS）。
4. **壳仓 push 与 sync 解耦**：`deploy.yml` 的 `sync` 仅在定时档或手动档
   `sync_docs=true` 时运行；push 直接校验并部署触发提交 `github.sha`，不再受上游同步
   滞后或外部仓库可用性影响；`quality_gate`／`build` 的 `skipped` 分支语义不变。
5. **`pins.yml` 覆盖主题子模块**：仅初始化 `themes/zola-sep` 子模块（避免拉取 GB 级
   `docs`），把主题 `.github/workflows/*.yml` 与 `.github/actions/*/action.yml` 纳入
   钉版核验。
6. **SEP-CN 文档漂移修复**（关闭 SEC-085-16 残余项）：在隔离 worktree（不触碰本机
   未提交 WIP）更新 `AGENTS.md` 与 `rules/05/site.md` 的部署链、构建命令、URL 与静态源
   描述，提交推送后由 SEP-CN CI 核验。
