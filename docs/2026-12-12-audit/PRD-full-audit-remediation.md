# PRD：zola-sep 主题与部署站全量审计、评估与改进

| 项 | 值 |
| --- | --- |
| 文档编号 | PRD-2026-12-12-01 |
| 文档性质 | 产品需求文档（审计结论 + 需求池 + 验收标准），供架构师与工程师实施 |
| 版本 | 1.0（评审稿） |
| 日期 | 2026-12-12 |
| 撰写 | 许清楚（产品经理） |
| 上游输入 | 主理人齐活林核实的项目事实、用户七条硬性目标、四项已批准决策 |
| 审计对象 | `C:/Users/ykla/Documents/zola-sep`（main @ `026acd7`）及演示站 <https://taophilosophy.github.io/zola-sep/> |
| 范围内 | 主题源码、模板、静态资源、门禁脚本、CI/部署工作流、文档、许可证与供应链元数据；演示站四套 demo；线上只读测试（演示站 + 主阅读站） |
| 范围外 | 主阅读站源码改造（只测不改）、内容写作、视觉重设计、Zola 本体修改 |
| 交付物 | 本文件；不修改任何源码 |
| 复现方式 | 见 §7.3，全部结论均可由仓库内命令复算 |

---

## 0. 阅读方式（给架构师）

1. §1 是结论与评分，先看这一节即可决定投入。
2. §2 是按域的现状评估，每条结论后附证据（文件、行、命令输出），可直接转成 issue。
3. §3 是对标结论，回答"抄谁、不抄谁、为什么"，并说明上游生态在 0.23 之后处于什么状态。
4. §4 是需求池，P0 六条为阻断项；每条都有可机械判定的验收标准与影响文件域。
5. §5 是验收矩阵与阈值，工程师可直接把这些数字变成测试断言；架构师据此排测试分层。
6. §6 是必须由用户拍板的 8 条，每条附推荐选项。

术语：**门禁**（gate）= CI 中会失败并阻断合并的检查；**夹具**（fixture）= 在临时目录搭最小站点验证主题回退路径的构建测试；**产物**（artifact）= `public/`。编号约定：§2.x 表内第 y 条结论记为 **A x.y**，正文引用写作 §2.x.y（例：A3.8 写作 §2.3.8）。

---

## 1. 结论摘要

### 1.1 三句话

- 主题的**内容层与视觉层已经接近完成**：Zola 0.23.6 原生特性用得规范（组件、`load_data`、`get_hash`、`text_direction`、`get_image_metadata`），构建 747 ms 干净、链接检查通过、产物审计 31 个 HTML 零告警、第三方版本全部为当前最新。
- 短板集中在**验证层与交付层**：仓库内没有一条浏览器级断言，控制台零告警、移动端布局、axe、性能全部没有证据；门禁由 3 个 Python + 3 个 Bash 脚本组成（任务说明写 4 个 Bash，实测 `scripts/*.sh` 为 3 个），两条工作流里 `python3` 出现 5 次、`bash scripts` 出现 7 次，`fixture-build.sh` 自身还调用 `python3`；`canary` 腿 `continue-on-error: true`，Zola 升版一旦破坏主题不会有人知道。
- 主题作为**分发单元**存在契约漏洞：`theme.toml` 声明了 2 个代码中完全不存在的键（`toc_file`、`breadcrumbs`），模板读取的 2 个键从未声明（`catalog_switch`、`footer_meta`），`math` 与 `pagefind` 的 `theme.toml` 默认值与模板内置回退相反，而 `theme.toml` 自己写着"这些值同时是模板的内置回退"。下游站点会静默拿到与文档不同的行为，现有门禁（只测演示站）永远发现不了。

### 1.2 七条目标评分

| 目标 | 评分 | 判定依据（详见 §2） |
| --- | --- | --- |
| G1 契合上游 Zola 设计，少 hack，保留升级能力 | 4 / 5 | 全部模板使用 0.23 官方能力，无自造语法、无 CSS/JS 补 Zola 该做的事；扣分在 §2.1.4（语法高亮未启用、`[markdown.highlighting]` 缺配）、§2.2（主题契约死键）、§2.3.8（canary 静默） |
| G2 符合开源与行业规范、学术要求 | 4 / 5 | BSD-2-Clause + REUSE.toml + NOTICE + CITATION.cff + THIRD-PARTY.lock + SECURITY/CONTRIBUTING/GOVERNANCE/CODEOWNERS 齐备；扣分在 §2.3（无 tag、无 Release、CITATION 1.2.0 与 CHANGELOG 1.2.3 不一致、REUSE 官方工具需 Python）、§2.3.3（CODEOWNERS 指向不存在的 `vercel.json`） |
| G3 代码质量与测试覆盖，能用 Rust 不用 Python/Node，生产禁 Node | 2 / 5 | 门禁 100% 由 Python/Bash 承载（§2.5.1），唯一 Rust 构件 `tools/audit`（364 行）无一条单元测试；两条工作流共 12 处 Python/Bash 调用；`fixture-build.sh:10` 依赖 `PYTHON` |
| G4 全量测试（移动 + Web）与全站控制台零告警 | 1 / 5 | 仓库内零浏览器测试；README 明确把浏览器验收外包给壳仓的 Bun/Playwright（`README.md:382`），本仓"全绿"不含任何运行时证据；控制台、axe、LCP/CLS 均无数据（§2.6） |
| G5 全部使用最新版本，禁止非显式降级 | 4 / 5 | Zola 0.23.6、Pagefind 1.6.0、MathJax 4.1.3、littlefoot 4.1.4、medium-zoom 1.1.2 均为当前最新（§7.2 实测 npm registry）；扣分在无自动新鲜度门禁、Dependabot 只覆盖 GitHub Actions（§2.3.2） |
| G6 功能与非功能建议 | — | 见 §4（P0 6 条 / P1 12 条 / P2 9 条 / 非功能 9 条） |
| G7 力求最佳与完美 | — | 见 §5 阈值与 §4 P1/P2 |
| **综合** | **3.2 / 5** | 内容层 4.3，验证层 1.4 |

### 1.3 已批准约束（不再讨论，直接作为设计输入）

| 决策 | 内容 | 对 PRD 的约束 |
| --- | --- | --- |
| 工作流 | 产品经理 → 架构师 → 工程师 → QA 全流程 | 本文只给需求与验收，不排实现顺序之外的工时 |
| Rust 化 | 全量 Rust 单一 CLI，3 个 `.py` + 3 个 `.sh` 门禁逻辑并入一个子命令制工作区（实测脚本数，任务说明写 4 个 `.sh`）；CI 与部署只跑 `cargo`；仓库内零 Python、零 Bash 门禁 | P0-01、P0-04 |
| 浏览器测试 | Rust CDP（chromiumoxide）+ 自托管 axe-core；全页 × 6 视口；console/网络/JS 异常全采；WCAG 2.2 AA；CDP 采 LCP/CLS/TBT；零 Node | P0-02、P0-03 |
| 站点范围 | 演示站 + 主阅读站（只测线上）+ 安装侧（submodule 纯净站点） | P0-06、§5.1 |

---

## 2. 现状评估（A. 带证据）

### 2.1 上游 Zola 契合度

| 编号 | 结论 | 证据（文件 / 行 / 命令） | 影响 |
| --- | --- | --- | --- |
| A1.1 | `theme.toml` 字段符合官方 `creating-a-theme` 规定：`name`/`description`/`tags`/`license`/`homepage`/`min_version`/`demo`/`[author]`/`[extra]` 全部存在 | `theme.toml:1-15`；官方字段表见 §3.1 | 可达标，无需改动结构 |
| A1.2 | 模板全部使用 0.23 官方能力，无自造语法。统计：`get_url` 36、`load_data` 30、`get_hash` 21、`get_section` 15、`json_encode` 9、`get_page` 4、`get_image_metadata` 4、`text_direction` 2 | `grep -rho` 模板统计（§7.3 R4） | 契合度高 |
| A1.3 | `load_data` 的路径解析假设与官方一致：站点根 → `static/` → `content/` → 输出目录 → 主题 `static/`。`templates/base.html` 的词典分层注释（主题 en → 主题默认语言 → 主题当前语言 → 站点 en → 站点默认语言 → 站点当前语言）成立 | 官方 Overview「File searching logic」；`templates/base.html` i18n 层 | 无 |
| A1.4 | **语法高亮完全未启用**：`zola.toml` 没有 `[markdown.highlighting]`，产物代码块只有 `<code data-lang="python">`，无 token 类或内联色；`error_on_missing_language` 未设 | `public/demo/code/index.html` 片段：`<pre><code data-lang="python">def greet…` | 文档主题缺高亮，属明显功能缺口；P1-11 |
| A1.5 | 已正确依赖的 `[markdown]` 官方选项：`bottom_footnotes`、`lazy_async_image`、`insert_anchor_links="right"`、`external_links_class`、`github_alerts`（`smart_punctuation` 在 `zola.toml` 中为 `false`，本行旧稿误记为已依赖；2027-01-01 更正：生产 SEP-CN 暂存内容（非本仓演示内容）含约 122 万 ASCII 双引号，全站开启属独立排印迁移，2027-01-01 审计裁定维持关闭） | `zola.toml` `[markdown]` 段；产物 `markdown-alert-note`、`zola-anchor` 均出现 | 无（表述已更正） |
| A1.6 | 未使用任何 Zola 未公开或易碎特性：没有 `get_env` 依赖、没有 `load_data(url=)` 远程构建时抓取、无 `skip_content_templating` 假设、无 Tera 私货 filter | `grep` 模板全文 | 无 |
| A1.7 | 无"靠 CSS/JS 补 Zola 该做的事"的典型 hack：目录来自 `page.toc`/`section.toc` 与 `load_data`，外链图标来自 `external_links_class`，锚点来自 `insert_anchor_links`，图片尺寸来自 `get_image_metadata`（`templates/components/content.html` 的 `image` 组件输出 `width`/`height`） | 同名文件 | 无 |
| A1.8 | 唯一"自造"的横向能力是 `sep-site.toml` 站点身份契约与 `sep.setting` 三级解析组件，两者都建立在官方 `load_data` / 组件之上，未侵入 Zola 语义 | `sep-site.toml`、`templates/components/setting.html` | 需在 README 明示这是主题约定而非 Zola 约定（已做） |

### 2.2 主题分发自洽性

| 编号 | 结论 | 证据 | 影响 |
| --- | --- | --- | --- |
| A2.1 | **声明但无实现（死键）**：`toc_file`（"强制指定全站 TOC 文件"）与 `breadcrumbs`（"面包屑…默认开启"）在模板、组件、JS、CSS 中零引用 | `theme.toml:34`、`theme.toml:49`；`grep -rn 'toc_file\|breadcrumbs' templates static/js` 空 | 文档承诺功能不存在；下游按文档配置无效；P0-05 |
| A2.2 | **模板读取但从未声明**：`catalog_switch`、`footer_meta` 在 `theme.toml` 与 `README.md` 均不存在，只以 `default(value=true)` 隐含；`outline_level` 只在 README 有（`README.md:217`），`theme.toml` 里是注释行 | `grep -n` 见 §7.3 R5 | 下游无法发现这两个开关；P0-05 |
| A2.3 | **默认值自相矛盾**：`theme.toml` 注释断言"这些值同时是模板的内置回退"，但 `math = false`（`theme.toml:66`）对 `templates/base.html:99` 的 `fallback="true"`，`pagefind = false`（`theme.toml:74`）对 `templates/base.html:105` 的 `default(value=true)` | 同名文件 | 复制 `templates/` 而不装主题的站点会静默开启 MathJax（6.3 MB）与搜索框（无索引时空框）；P0-05 |
| A2.4 | `static/` 23 MB 全量随主题分发，且 Zola 规定"主题 `static` 总是复制"（`hard_link_static` 不适用主题）。即使站点 `math = false`、只用一种正文字体，部署产物仍带 17 MB MathJax 与 5.7 MB 字体 | `du -sh static/*`：mathjax 17M、fonts 5.7M、css 237K、js 100K；官方 Configuration「theme's static files are always copied」 | 下游站点产物膨胀、部署上传变慢；P1-07 |
| A2.5 | 主题仓自带 30 篇演示内容与 `public/`，作为 submodule 安装时是死重；Zola 不读取主题 `content/`，因此不会污染站点，但会放大克隆体积与阅读成本 | `find content -name '*.md'` 计数 = 30；README 已注明"安装时不复制" | 低；可在 README 加一句"submodule 可 `--depth 1`" |
| A2.6 | i18n 词典位于 `static/sep-i18n/`，站点 `i18n/` 只写差量即可合并，键集与模板引用由 `check-i18n.sh` 校验（64 键 / 模板引用 56） | `bash scripts/check-i18n.sh` → 通过，2 条 warn（`nav_library`、`nav_zola` 未被直接引用） | 机制正确；2 条 warn 应显式登记为"数据侧键"而非告警；P1-06 |
| A2.7 | 主题装入纯净站点时 `sep-site.toml` 缺失会回退到 `config.title`，`brand`/`tagline`/`description` 逐级回退逻辑完整 | `templates/base.html` site 段；`scripts/fixture-build.sh` 的 renamed/单语用例 | 无 |
| A2.8 | 契约夹具覆盖改名、无站点身份、单语、RTL 双语四条路径，但由 Bash 驱动且内部调用 `python3` | `scripts/fixture-build.sh:10`（`PYTHON="${PYTHON:-python3}"`） | 夹具价值高、实现形态违反 G3；P0-01 |

### 2.3 工程规范、供应链与发布卫生

| 编号 | 结论 | 证据 | 影响 |
| --- | --- | --- | --- |
| A3.1 | CI 最小权限到位：两条工作流顶层 `permissions: contents: read`（Pages 构建 job 单独声明 `contents: read`，部署 job 仅 `pages: write` + `id-token: write`）；所有 action 均以 40 位 SHA 钉版并带版本注释 | `.github/workflows/ci.yml`、`pages.yml` | 达标 |
| A3.2 | 依赖自动更新只覆盖 GitHub Actions；`tools/audit/Cargo.lock` 与 12 组随主题分发的第三方产物（MathJax、SRE、字体、littlefoot、medium-zoom）无自动更新通道，靠人工改 `THIRD-PARTY.lock` | `.github/dependabot.yml`（仅 `github-actions`）；`THIRD-PARTY.lock` 12 组 | 版本会静默落后，与 G5 冲突；P1-03 |
| A3.3 | `CODEOWNERS` 指向不存在的 `vercel.json`；且未覆盖 `templates/`、`static/`、`content/` | `.github/CODEOWNERS`；`ls vercel.json` 无此文件 | 变更无人强制评审；P1-06 |
| A3.4 | 发布卫生缺失：`git tag` 只有 `v1.0.0`，CHANGELOG 已到 1.2.3，CITATION `version: 1.2.0`，无 GitHub Release | `git tag`；`CHANGELOG.md:3`；`CITATION.cff` | submodule 使用者无法按版本锁定；语义化版本无法追溯；P1-05 |
| A3.5 | 文档引用失效：`specs/079*` 在 6 处被引用（`pages.yml:6`、`CONTRIBUTING.md:33`、`scripts/fixture-build.sh:42`、`scripts/snapshot.py:24`、`templates/components/sidebar-data.html:2`、`templates/partials/sidebar.html:2`），仓库内无 `specs/`；`SECURITY-AUDIT-2026-12-09.md:229` 引用不存在的 `tools/metrics.py`；`README.md:382`、`CHANGELOG.md:17`、`MIGRATION-2.0.md:52` 引用仓外的壳仓 `tests/quality/` | 同名文件；`ls specs` → 不存在；`ls tools/` → 仅 `audit/` | 审计痕迹不可复核，等于没有；P1-06 |
| A3.6 | 许可证合规材料齐备：`LICENSE`(BSD-2)、`NOTICE`、`REUSE.toml`（含 8 组 annotations）、`THIRD-PARTY.lock`（12 组 sha256）、`CITATION.cff`、`SECURITY.md`（含支持版本表） | 同名文件 | 达标；但 `reuse lint` 需 `pipx/uv`（Python），与 G3 冲突；P1-04 |
| A3.7 | 可重复性未验证：无 `SOURCE_DATE_EPOCH`、无跨平台产物哈希比对，Windows 腿只跑 build/check/i18n/fixture，缺 `check-site`/`snapshot`/`third-party-lock`/`audit` | `.github/workflows/ci.yml` windows job | 跨平台差异不可见；P1-02 |
| A3.8 | 三条 CI 腿的覆盖面不对称：`canary` 只 build + check；`windows` 缺 4 道门禁；只有 ubuntu 主腿跑全部门禁 | 同上 | 局部绿≠整体绿；P0-04 |

### 2.4 可访问性与 Web 标准

| 编号 | 结论 | 证据 | 影响 |
| --- | --- | --- | --- |
| A4.1 | 语义骨架规范：`<header>`、`<main id="sep-main" tabindex="-1">`、`<nav aria-label>`、`<footer>`、跳转链接 `.sep-skip`、`dir="{{ text_direction() }}"`、`<html lang>` 正确；31 个 HTML 每页恰好 1 个 `h1` | `public/index.html` landmark 统计（§7.3 R6）；`grep -o '<h1'` 全页计数全为 1 | 达标 |
| A4.2 | 已修过一轮 a11y：WCAG 2.5.3（Label in Name）、`region` 违规、`page-has-heading-one` 均见 CHANGELOG 1.2.3 | `CHANGELOG.md` 1.2.3 段 | 说明 axe 曾跑过，但只在仓外 |
| A4.3 | **i18n 遗漏**：搜索弹窗加载指示器写死英文 `aria-label="Loading"`（中文界面下屏幕阅读器读英文），未走词典 | `templates/partials/search.html` 的 `data-search-loading` 元素 | 小但确定；P1-09 |
| A4.4 | 404 页语言固定为默认语言：`base-bare.html` 用 `config.default_language`，`/en/` 下的 404 仍是 `lang="zh"` | `public/404.html` → `<html lang="zh">` | GitHub Pages 只认根 `404.html`，可接受；但报告里应说明；P2 |
| A4.5 | `a11y.css` 只有 13 行、仅 6 个按钮的 `forced-colors` 边框；焦点指示、选中态、图表/表格在 `forced-colors: active` 下无覆盖 | `static/css/a11y.css` 全文 | Windows 高对比模式风险；P1-09 |
| A4.6 | CSP 只能走 meta：GitHub Pages 无响应头。实测线上无 `Content-Security-Policy`、`X-Frame-Options`、`X-Content-Type-Options`、`Referrer-Policy`、`Permissions-Policy` 响应头 | `curl -I` 输出（§7.3 R7） | `frame-ancestors`、`report-uri`、`sandbox` 不可用；`style-src 'unsafe-inline'` 因 MathJax 写内联样式与提示块 CSS 变量无法移除；P1-09 附注 |
| A4.7 | CSP 的 `img-src 'self' data:` 会静默拦截外链图片；当前 30 篇内容无外链图片（`grep '!\[' content` 无命中） | `templates/partials/csp.html`；`grep` | 对下游站点是隐性陷阱，需在 README 写明并可配置；P1-09 |
| A4.8 | 深浅色双图用 `display:none` 择一（`html[data-theme="light"] .sep-entry-body img.dark`），a11y 树只留一张；但两张 `<img>` 都会发起请求 | `static/css/components.css:619-627`；`public/demo/components/index.html` 两张同 src | 同 src 时无额外开销，不同 src 时双下载；P2-09（改 `<picture>` + `prefers-color-scheme`） |
| A4.9 | 移动端可用性无运行时证据：窄屏抽屉、`local-nav` 下拉、TOC 滚动高亮、搜索弹窗贴顶态都只有 CSS/JS 代码，没有断言 | §2.6 | G4 的核心缺口；P0-02 |

### 2.5 测试与门禁现状

| 编号 | 结论 | 证据 | 影响 |
| --- | --- | --- | --- |
| A5.1 | 7 道门禁、5 种语言/运行时：`check-site.py`(187)、`snapshot.py`(107)、`verify-third-party-lock.py`(195)、`check-i18n.sh`(113)、`fixture-build.sh`(554)、`jsonld-fixture.sh`(52)、`tools/audit`(Rust 364) | `wc -l scripts/* tools/audit/src/*.rs` | 语言碎片化，维护成本高，违反 G3 |
| A5.2 | 本地实测全部通过，耗时：`zola build` 747 ms、`zola check` 74 ms、`check-site` <1 s、`snapshot` 1 s、`check-i18n` 6 s、`third-party-lock` <1 s、`cargo audit` 31 HTML 0 告警 | §7.3 R1-R3 输出 | 现有门禁有效但覆盖的是"文本与结构"，不是"行为" |
| A5.3 | 测试金字塔缺两层：无单元测试（`tools/audit` 零 `#[test]`）、无集成/端到端（零浏览器）；只有"产物 grep 断言"与"结构快照" | `grep -rc '#\[test\]' tools/audit/src` = 0；`tests/` 仅 4 个 `.html` 快照 | P0-01/P0-02 必须补齐 |
| A5.4 | 控制台断言用 `grep` 代替：`ci.yml` 的 Smoke test 校验 `! grep -q "<script>"`、`grep -q "Content-Security-Policy"` 等 20 条 | `.github/workflows/ci.yml` Smoke test 步骤 | 只能证明字符串存在，不能证明浏览器不报错 |
| A5.5 | 浏览器验收寄生在仓外：README 明说在壳仓 `tests/quality/`，由 Bun/Playwright 运行（`README.md:382`），而壳仓 `zola-vitepress-theme` 的 CI 确实全量使用 Bun（`build.ts`、`bun.lock`、`oven-sh/setup-bun`） | 见 §3.2 表；壳仓 `ci.yml`/`pages.yml` 实际内容 | 本仓"全绿"与他仓状态耦合；G3 与 G4 同时失守 |

### 2.6 性能与资源

| 编号 | 结论 | 证据 | 影响 |
| --- | --- | --- | --- |
| A6.1 | 静态资源 23 MB：MathJax 17 MB（tex-svg 1.8 MB + fonts 11 MB + sre 4.6 MB + input 88 KB，共 72 文件）、字体 5.7 MB（115 文件、114 个 `@font-face`） | `du -sh`、`find` 计数、`grep -c '@font-face'` | 见 A2.4 |
| A6.2 | 阻塞渲染的 CSS 8 个文件合计 65 KB gzip，其中 `fonts.css` 单文件 143 KB 原始 / 44.5 KB gzip（114 条 `@font-face`），占关键路径 CSS 的 68% | §7.3 R8 逐文件 gzip 统计 | 首屏关键路径的最大单项；P1-08 |
| A6.3 | 每页 12 个 `<script>`（9 个 module + 3 个 defer）+ 8 个 `<link rel=stylesheet>` + 3 个字体 preload = 23 个请求起步；全部带 `cachebust` 与 `integrity` | `public/demo/entry/index.html` 的 `<script src>` 列表 | HTTP/2 下可接受，但请求数与 SRI 计算量偏高；P1-08 设预算 |
| A6.4 | 首页 HTML 5.6 KB gzip、原始 17.8 KB；`minify_html = false`（演示站刻意保留可读产物） | `gzip -c public/index.html` 后 `wc -c` | 生产站可开 `minify_html`；P2-05 |
| A6.5 | MathJax 按需加载条件明确（`.sep-math` 或 `$…$`），只有命中页才注入脚本；字体走本地 `loader.paths.fonts`，CSP 下可用 | `static/js/math.js`；CHANGELOG 1.2.2 | 设计正确；但 17 MB 仍随主题分发（A2.4） |
| A6.6 | Pagefind 索引本地未生成（`public/pagefind` 不存在），只有 Pages 工作流生成；本地打开演示站搜索会 404 | `ls public/pagefind` → 无 | 本地验证与 CI 验证不等价，浏览器测试必须先跑 pagefind；P0-02/P0-03 的流程约束 |
| A6.7 | 线上缓存策略：`cache-control: max-age=600`，无 immutable；`access-control-allow-origin: *`；`strict-transport-security` 由 Pages 提供 | `curl -I`（§7.3 R7） | `cachebust` 是唯一有效失效手段；已正确使用 |
| A6.8 | 无性能预算门禁：`SECURITY-AUDIT-2026-12-09.md:229` 记录 `tools/metrics.py` 输出 `max_html_kb` / `js_gzip_kb`，但该文件不存在于本仓 | `ls tools/` | 预算只在文档里；P1-12 |

### 2.7 文档真实性

| 编号 | 结论 | 证据 |
| --- | --- | --- |
| A7.1 | README 26 KB，含功能表、安装、配置全表、i18n 契约、信任边界、已知取舍，结构完整，达到主题画廊"thorough README"要求 | `README.md` 目录（20 节） |
| A7.2 | 配置表与代码存在四处不一致：`toc_file`/`breadcrumbs` 有文无码；`catalog_switch`/`footer_meta` 有码无文；`outline_level` 在 README 是正式键、在 `theme.toml` 是注释 | §2.2 |
| A7.3 | 文档中的命令与实际门禁一一对应，这一点是优点，但命令形态（`python3`/`bash`）将随 P0-01 全部替换，README/CONTRIBUTING/SECURITY 必须同步改写 | `README.md` 开发段、`CONTRIBUTING.md`、`SECURITY.md` |

---

## 3. 对标（B. 上游与同类主题，全部为联网核实的当前状态）

### 3.1 Zola 官方要求与事实

| 项 | 官方事实 | 对本项目的含义 |
| --- | --- | --- |
| `theme.toml` 字段 | `name`、`description`、`tags`、`license`、`homepage`、`min_version`、`demo`、`[extra]`、`[author]`、`[original]`（移植来源）。Zola 构建期实际消费的主要是 `[extra]`（与站点 `[extra]` 递归合并） | 我们字段齐全；`[original]` 不适用 |
| 画廊硬性要求 | `screenshot.png` ≤ 约 2000×1000；仓库内含可构建的默认站点与 `{zola,config}.toml`；详尽的 README；质量合格 | 我们 `screenshot.png`=1600×1000 ✓、`zola.toml` ✓、README ✓ → **已具备提交条件，只差提交动作**（P2-02） |
| 0.23.0 破坏性 | Tera 升至 v2；**shortcode 全部移除**，改用 Tera 组件；内容中的 Tera 语法需 `{% raw %}` 或 `skip_content_templating`；`get_page`/`get_section` 不再接受带语言码的路径 | 我们全部用组件、无 shortcode、`get_section` 用手工去语言码的规范路径 → 已迁移完成 |
| 0.23.0 新增能力 | `text_direction()`、`get_page/get_section` 的 `allow_missing`、`hidden`、`aliases` 暴露、`include_in_feeds`、`get_image_metadata` 增 `description`/`created`、`data_attr_position`、`resize_image` 的 `filter` | 已用 `text_direction`/`allow_missing`；未用 `resize_image`（当前无大图需求） |
| 0.23.5/0.23.6 | 修 `text_direction` 未接线导致的编译错误；Tera 更新支持组件隐式参数；`get_hash` 结果缓存 | 我们 `min_version = "0.23.6"` 与"用到组件隐式参数"一致，取值正确 |
| 配置文件 | `zola.toml` 为首选，`config.toml` 作为回退；主题仓库文档仍写 `{zola,config}.toml` | 安装侧应同时测两种文件名（P0-06） |
| `load_data` | 路径解析顺序：站点根 → `static/` → `content/` → 输出目录 → 主题 `static/`；`required=false` 时缺文件返回 null；按文件 mtime 缓存 | 我们的 i18n 分层与 `sep-site.toml` 回退成立 |
| `get_hash` | 本地文件 SHA-256/384/512，`base64` 默认 true，明确用途含 SRI；不支持远程资源 | 我们全部本地资源 SRI，成立 |
| 主题 `static` 复制 | `hard_link_static` 对主题 `static` 无效，主题 static 总是复制 | 23 MB 会进入每个下游站点产物（A2.4） |
| `min_version` 的现实 | 社区统计（Zola 论坛 2026-01）显示 0.4.0 被 23 个主题照抄，且多数与真实兼容性无关；维护者回复称"下个版本很可能会破坏所有主题，正好重来"。据社区对 `theme.rs` 的分析，构建期只消费 `[extra]`，`min_version` 更多是画廊元数据 | **不能依赖 `min_version` 表达兼容性**；必须自建兼容矩阵（P1-01），并在 `theme.toml` 之外给出真实支持范围 |

### 3.2 同类主题横比（6 个，均为实际存在的仓库）

| 主题 | `min_version` | 构建依赖 | CI | a11y/性能做法 | 可抄 | 不可抄 |
| --- | --- | --- | --- | --- | --- | --- |
| `welpo/tabi` | **0.23.6**（与本主题同步） | Sass（由 Zola 内建编译），未见打包器 | GitHub Actions | 主打"可选 JavaScript""Lighthouse 满分"；skin 主题色 + `lowcontrast_*` 变体并明确标注对比度风险；按页追加 `stylesheets`；`browser_theme_color` 支持明暗双值；`theme_switcher` 可关 | ①"JS 可选"的显式开关语义；②按页/按篇追加样式表；③把对比度风险写进配置注释；④面板化的设置文档 | Sass 依赖（我们已原生 CSS，引入无收益） |
| `getzola/after-dark` | 0.19.1 | Sass + 静态 | 上游 getzola 仓库 | 官方示例主题 | 作为"官方主题也落后于 0.23"的反证 | 陈旧 `min_version` 与长期不升版 |
| `aaranxu/adidoks` | 0.15.0 | Sass + Netlify + `config.toml`；`[original]` 指向 Doks | 仓库内无 CI 工作流 | 无 a11y/性能声明 | 文档站的侧栏信息架构 | 无 CI、`min_version` 停在 0.15.0、Bootstrap 移植的体量 |
| `isunjn/serene` | 0.23.4 | 无 Node | — | 极简博客，CSS 与 JS 都极少 | "少量默认功能"的取舍写法 | 博客导向的页面模型（我们是文档模型） |
| `Speyll/anemone` | 0.23.5 | 无 Node | — | 以"clean CSS、避免重 JS、加载快"为卖点 | 零 JS 基线的自觉（我们的目录/搜索是 JS 增强，应保证无 JS 可读） | **GPL-3.0**，与 BSD-2 项目不可混用代码 |
| `FreeBSD-Ask/zola-vitepress-theme`（同组织壳仓） | 未核（仓库 2026-12-03 新建） | **Bun + TypeScript**（`build.ts`、`bun.lock`、`package.json`）+ Sass | 两条：`ci.yml`（`rust-tools` 腿跑 `cargo fmt/clippy/test`；`build` 腿全程 `bun install` / `bun run bin/*.ts` / `bun run build`）、`pages.yml`（`setup-bun` + `bun run bin/gitbook2zola.ts` + `sh build.sh`） | 无 a11y/性能声明；部署期以 `NODE_OPTIONS=--disable-warning=DEP0040` 抑制 Node 告警 | 预设 JSON 契约、`setting` 组件形态、`rust-tools` 腿的三件套结构 | 整个 Bun 构建链（与 G3 直接冲突）；以环境变量压掉告警的做法 |

### 3.3 结论：抄什么、不抄什么、为什么

1. **抄 `tabi` 的"能力开关要显式"**：`theme_switcher` / `stylesheets` / `browser_theme_color` 都是"能关、能换、注释写清风险"。我们的 `catalog_switch`、`footer_meta` 恰好属于"能用但没人知道"的反面案例。
2. **抄 `tabi` 与 `anemone` 的零 JS 基线**：两者都把"没有 JS 也能读"当作卖点。我们的搜索、目录折叠、TOC 高亮是 JS 增强，需在验收里加"禁用 JS 后正文/目录可读"的断言（P1-09）。
3. **抄同组织壳仓的 `rust-tools` 三件套（fmt/clippy/test）结构**，但**不抄其 Bun 构建链**。壳仓是"内容转换 + 部署"，我们是"主题 + 门禁"；把门禁做成 Rust CLI 即可与壳仓解耦，同时满足 G3。
4. **不抄 `adidoks` / `after-dark` 的维护形态**：`min_version` 停在旧版且无 CI 的主题在 0.23 生态里等于不可用。我们要反过来：`min_version` 必须是"真实最低"，兼容性用矩阵与 canary 表达。
5. **不抄 `anemone` 的许可**：GPL-3.0 与 BSD-2-Clause 主题混用会造成许可传染，只借鉴思路不借鉴代码。
6. **生态空窗是机会**：0.23.0 把 shortcode 全部移除，绝大多数主题尚未迁移（社区统计里 0.22.0 仅 1 个、0.23.x 极少）。本主题是少数 0.23 原生主题之一，完成 G3/G4 后可提交画廊（P2-02），并获得"0.23 参考实现"的位置。

---

## 4. 需求池（C. P0 / P1 / P2）

### 4.0 需求总览

| 优先级 | 数量 | 主题 |
| --- | --- | --- |
| P0 | 6 | Rust 单一 CLI、浏览器测试套件、控制台零告警门禁、CI/部署去 Python/Bash、主题契约修正、安装侧验收 |
| P1 | 12 | 兼容矩阵、可复现构建、供应链、REUSE 去 Python、发布卫生、文档真实性、载荷可裁剪、CSS/字体关键路径、a11y 补全、外链检查、语法高亮、性能预算门禁 |
| P2 | 9 | 搜索增强、画廊提交、多语言/RTL、打印、结构化数据、内容 lint、404 就近建议、脚手架子命令、双图改 `<picture>` |

### 4.1 P0（阻断项，本轮必须完成）

| 编号 | 标题 | 问题与证据 | 方案要点 | 验收标准（可机械判定） | 影响域 | 风险 |
| --- | --- | --- | --- | --- | --- | --- |
| P0-01 | Rust 单一 CLI `sepctl`：合并 3 个 `.py` + 3 个 `.sh` 门禁 | §2.5.1；`fixture-build.sh:10` 自带 `python3` 依赖；`tools/audit` 已是 Rust 但独立成 crate、无子命令、无测试 | 建 `tools/sepctl` 工作区（bin `sepctl`），子命令：`check-site`、`snapshot [--update]`、`i18n`、`fixtures`、`jsonld`、`lock [--print]`、`audit [--expect-integrity]`、`theme-contract`、`metrics`、`browser`、`links`。把 `tools/audit` 逻辑并入 `audit` 子命令并补单元测试；夹具用 `tempfile` + 调 `zola` 二进制，内部生成站点用 Rust 模板字符串，不落 `.py`/`.sh`。依赖建议：`clap`、`serde`+`toml`、`serde_json`、`sha2`、`walkdir`、`globset`、`scraper`、`url`、`anyhow`；浏览器子命令再加 `chromiumoxide`+`tokio`（feature 隔离，默认不编入） | ① `git ls-files '*.py' '*.sh'` 输出为空；② `rg -n -e python3 -e 'bash scripts' -e '\.py' .github/workflows` 0 命中；③ `cargo run -p sepctl -- --help` 列出 ≥9 个子命令；④ `cargo test -p sepctl` 通过且每个子命令至少 3 条用例（正常/边界/失败）；⑤ 本地与 CI 全部门禁由 `cargo run --locked -p sepctl -- <子命令>` 触发 | `scripts/*`（删除）、`tools/audit/*`（并入）、`.github/workflows/*`、`README.md`、`CONTRIBUTING.md`、`SECURITY.md`、`THIRD-PARTY.lock` 注释 | 迁移期语义漂移（如 `snapshot` 的片段抽取规则）；`fixtures` 554 行 Bash 的行为细节多，需先写"行为清单"再实现 |
| P0-02 | 浏览器测试套件（chromiumoxide + 自托管 axe-core） | §2.6：仓库零浏览器测试；G4 无证据；移动端布局与控制台完全未测 | 新 crate `tools/browser`（`sepctl browser` 子命令）：① 起本地静态服务（Rust `tiny_http`/`axum`）指向 `public/`；② CDP 采集 `Runtime.consoleAPICalled`、`Runtime.exceptionThrown`、`Log.entryAdded`（**CSP 违规只出现在 Log 域**）、`Network.loadingFailed`、`Network.responseReceived`（status ≥ 400）；③ axe-core 以 vendored 文件注入（`tests/vendor/axe-core/axe.min.js`，sha256 入 `THIRD-PARTY.lock`），`runOnly: {type:'tag', values:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa','best-practice']}`；④ 性能：`Performance.getMetrics` + `PerformanceObserver` 采 LCP/CLS/TBT，`Emulation.setCPUThrottlingRate(4)` 与 `Network.emulateNetworkConditions` 模拟移动；⑤ 视口 375/390/768/1280/1536/1920，DPR 2/3，明暗双主题（`Emulation.setEmulatedMedia` 或 `?theme=`）；⑥ 并发 4-8 上下文，输出 JSON 报告 + JUnit XML | ① 覆盖 §5.1 全部 31 个页面 × 6 视口；② 报告文件含每个组合的 console 计数、失败请求、axe 违规、LCP/CLS/TBT；③ `sepctl browser --fail-on violation` 在没有违规时退出 0、有 serious/critical 时退出非零（用故意注入 `<img>` 无 alt 的 fixture 页验证失败路径）；④ CI 内全套 ≤ 5 min；⑤ 不依赖 Node（`git grep -nE -e node -e npm -e bun tools/` 0 命中，文档除外） | 新增 `tools/browser/*`、`tests/vendor/axe-core/*`、`THIRD-PARTY.lock`、`.github/workflows/ci.yml`、`.github/workflows/pages.yml` | Chrome 版本漂移导致结果抖动 → 用 `chromiumoxide` 的下载器钉 Chrome for Testing 版本，或固定使用 runner 自带 Chrome 并在报告里记录版本；axe-core 是新第三方依赖，需 REUSE 标注与锁 |
| P0-03 | 全站控制台零告警门禁（含线上两站） | §2.5.4：现有"控制台断言"是 `grep` 字符串；G4 要求"解决所有页面所有控制台告警/提示/错误" | 在 P0-02 基础上定义策略：`error`/`warning`/`assert` → 一律失败；`log`/`info`/`debug` 计数必须为 0（仓内 JS 无 `console.*`，`grep` 已证）；第三方不可避免项写入 `tests/browser/allowlist.toml`，每条必须带 `reason` + `issue` + `expires`，过期即失败；覆盖三套目标：本地产物（**必须先跑 pagefind**，否则搜索 404）、演示站线上、主阅读站线上 | ① 31 页 × 6 视口 × 2 主题 = 372 次加载，`error+warning+assert` 总数为 0；② allowlist 为空或每条均在有效期内；③ 线上站点按 sitemap 枚举页面，结果落盘为 `console-report.json` 并作为 CI artifact 保留 90 天；④ 任一条不满足 → 非零退出 | `tests/browser/*`、`tools/browser/*`、`.github/workflows/*`、`README.md` | 线上页面含第三方（GitHub Pages 注入、GA 若开启）可能产生不可避免告警 → 必须区分"自身"与"第三方"，allowlist 只对第三方开放；主阅读站源码不可改，若其存在真实告警，只能记录并移交（§6-01） |
| P0-04 | CI 与部署去 Python/Bash，三腿覆盖对齐 | §2.3.8、§7.3 R9：`python3` 5 处、`bash scripts` 7 处；`canary` 仅 build+check；`windows` 缺 4 道门禁 | 重写两条工作流：① 所有门禁调用 `cargo run --locked -p sepctl -- …`，`cargo` 缓存用 `Swatinem/rust-cache`（SHA 钉版）；② 三腿（linux 主 / windows / canary）执行同一份门禁清单，仅"浏览器套件"在 windows 腿跳过并记录原因；③ GitHub Actions 自身的 node 运行时（如 `deploy-pages` 内部 `punycode`）作为**唯一例外**显式写入文档；④ 加 `concurrency`（按 ref 分组、`cancel-in-progress: true`）、`push` 限 `main` + `pull_request` | ① `rg -n -e python3 -e 'bash scripts' .github/workflows` 0 命中；② 三腿跑同一份门禁清单（用 workflow 内共享 `matrix.gates` 或复用 `workflow_call`），清单字符串在三条腿完全一致；③ CI 日志中出现的可执行文件仅 `cargo`、`zola`、`pagefind`、`git`、`choco`(win)；④ 单 leg ≤ 8 min，全 workflow ≤ 15 min；⑤ `actions/*` 全部 SHA 钉版，`permissions` 仍为最小集 | `.github/workflows/ci.yml`、`pages.yml`、新增 `rust-cache` 引用、`README.md` 开发段 | Rust 工具首次编译会拉长 CI（~1-2 min）→ 用缓存 + `--locked`；Windows 下 `chromiumoxide` 可能不可用，需明确跳过策略并记录 |
| P0-05 | 主题契约单一真源 | §2.2.1-2.2.3：2 个死键、2 个未声明键、2 处默认值相反，且 `theme.toml` 明文承诺"默认值=模板回退" | ① 决定 `breadcrumbs` 与 `toc_file` 的去向：`breadcrumbs` 建议**实现**（数据在 `page.ancestors`，模板已有祖先解析），`toc_file` 建议**删除**（`toc_per_doc` + 自动探测已覆盖）；② 把 `catalog_switch`、`footer_meta`、`outline_level` 补进 `theme.toml` 与 README 配置总表；③ 消除双份默认值：模板不再写死 `fallback="true"`/`default(value=true)`，改为读 `sep_cfg`（缺省由 `theme.toml` 提供）；④ 新增 `sepctl theme-contract`：解析 `theme.toml` 的 `[extra.sep]` 与模板中 `sep_cfg.<key>` / `fallback=` / `default(value=)` 的键集与字面量，输出差异 | ① `sepctl theme-contract` 0 差异；② `theme.toml` 键集 == README 配置表键集（脚本比对，允许 README 多出 `outline_level` 别名说明）；③ 对 `math`、`pagefind`、`catalog_switch`、`footer_meta` 各有一个夹具用例：装主题时行为 = `theme.toml` 值，复制模板时行为 = 同一值；④ 删除键后全仓 `grep` 0 命中 | `theme.toml`、`templates/base.html`、`templates/partials/*.html`、`README.md`、`scripts/*`（并入 sepctl）、新增夹具 | 改默认值会改变下游行为 → 需按 SemVer 升主版本（§6-05）；`breadcrumbs` 实现会新增 DOM 与 i18n 键，需同步 `check-i18n` |
| P0-06 | 安装侧验收（submodule 纯净站点） | §2.2.4-2.2.7：分发路径只有 fixture（cp 模板）覆盖，真实 `git submodule` 安装从未验收；README 声称"不需要 Node，只需要 Zola 0.23.6" | 新增 `sepctl install-check`：① `tempdir` 内 `git init` + `git submodule add <本地路径或 URL> themes/zola-sep`；② 只写 `zola.toml`（含 `theme = "zola-sep"`）+ 3 篇 `content/`，**不复制** `templates/`、`static/`；③ PATH 剔除 `node`/`npm`/`bun`/`python*` 后 `zola build`；④ 断言产物含 `css/tokens.css`、`js/theme.js`、字体、`has-sidebar` 等结构；⑤ 同一站点再用 `config.toml` 文件名构建一次（0.23 回退路径） | ① 两次构建均退出 0 且 0 warning；② 产物中不存在 `content/demo` 的演示页；③ 无 `templates/` 复制的站点与演示站同页的 DOM 结构片段快照一致（复用 `snapshot` 规则）；④ 在 `PATH` 中无 Node/Python 的条件下通过；⑤ `math = false` 时产物 `public/mathjax` 不存在（与 P1-07 联动） | `tools/sepctl` 新子命令、`README.md` 安装段、`.github/workflows/ci.yml` | submodule 在 CI 中需要网络或本地路径；用本地路径 + `--reference` 避免网络依赖 |

### 4.2 P1（显著提升质量、兼容性与可维护性）

| 编号 | 标题 | 问题与证据 | 方案要点 | 验收标准 | 影响域 | 风险 |
| --- | --- | --- | --- | --- | --- | --- |
| P1-01 | 真实兼容矩阵与向上兼容策略 | §3.1：`min_version` 在生态中普遍失真，Zola 下一版"很可能破坏所有主题"；当前 `canary` 腿 `continue-on-error: true`，破坏不可见 | ① `theme.toml` 保留 `min_version`（画廊展示），另建 `COMPATIBILITY.md`：`0.23.6`=支持、`<0.23.6`=不支持（Tera2 不兼容）、`>0.23.6`=追踪中；② 新增 `compat.yml`：每日 cron + 手动，跑 canary（最新 Zola）全套门禁，失败时用 `gh issue create` 自动开工单并写 job summary；③ `MIGRATION-3.0.md` 模板：每次升版记录"Zola 变更 → 主题改动 → 下游动作" | ① canary 失败时 24 h 内存在自动工单（可用 `workflow_dispatch` + 人为制造失败验证）；② `COMPATIBILITY.md` 的版本区间由 `sepctl theme-contract` 校验与 `theme.toml` 一致；③ 每次 Zola 新版本发布后 7 天内矩阵有结论（`COMPATIBILITY.md` 的 `last_checked` 字段 ≤ 7 天） | `theme.toml`、新增 `COMPATIBILITY.md`/`MIGRATION-3.0.md`、`.github/workflows/compat.yml` | 每日 cron 消耗 Actions 分钟 → 用 `paths`/`schedule` 控制频率；自动开 issue 需要 `issues: write` 权限，需与"最小权限"权衡（单独 workflow 授权） |
| P1-02 | 可复现构建与跨平台一致性 | §2.3.7：无 `SOURCE_DATE_EPOCH`、无产物哈希比对；Windows 腿覆盖不全 | ① `zola build` 前后设 `SOURCE_DATE_EPOCH`（固定为最近一次 commit 时间）；② `sepctl metrics --manifest` 生成 `public` 的 `path+sha256` 清单（排除 `sitemap.xml` 的 lastmod 与 Pagefind 索引中的随机字段）；③ linux 与 windows 两腿各上传清单，第三个小 job 比对 | ① 同平台连续两次构建清单完全一致；② 跨平台清单差异集合为空（Pagefind 产物除外，单独记录）；③ CI 中该比对失败即红 | `tools/sepctl`、`.github/workflows/ci.yml` | 行尾差异（`.gitattributes` 需确认 `* text=auto` 策略）会导致跨平台 diff；SVG/字体为二进制无影响 |
| P1-03 | 供应链补齐 | §2.3.2：Dependabot 只覆盖 Actions；vendored 资产无更新通道 | ① Dependabot 增 `cargo`（`/tools/*`）生态；② `sepctl lock --check-latest` 查询 npm registry / GitHub Releases，输出"当前 vs 最新"表（只报告不改文件）；③ CI 加 `zizmor`（GitHub Actions 静态审计，Rust 二进制，可 `cargo install`）与 `actionlint`；④ 可选：OpenSSF Scorecard | ① Dependabot 配置含 `cargo`；② `sepctl lock --check-latest` 输出的 12 组全部 `current == latest` 或差异进入工单；③ `zizmor` 0 high/critical；④ 无未 SHA 钉版的 action（脚本校验 `uses:` 行） | `.github/dependabot.yml`、`.github/workflows/ci.yml`、`tools/sepctl`、`THIRD-PARTY.lock` | `zizmor` 与 `actionlint` 是新增二进制依赖，需钉版本 + 校验 sha256 |
| P1-04 | REUSE 合规去 Python | §2.3.6：`reuse lint` 需 `pipx/uv`（Python），与 G3 冲突；`REUSE.toml` 已写但无自动校验 | 在 `sepctl` 实现 `reuse` 子命令：解析 `REUSE.toml` 的 `[[annotations]]`、校验每个被跟踪文件的归属覆盖率为 100%、校验 SPDX 标识在允许清单内、可选生成 `LICENSES/` 目录 | ① `sepctl reuse` 覆盖率 100%；② 故意新增一个未标注文件后命令失败；③ 不需 Python（`git grep python` 0 命中） | `tools/sepctl`、`REUSE.toml`、`LICENSES/`（新增） | 自实现与 REUSE 3.3 规范的偏差 → 以官方 `reuse lint` 输出作对照一次性校准，之后只跑 Rust 版 |
| P1-05 | 发布卫生 | §2.3.4：仅 `v1.0.0` tag，CHANGELOG 1.2.3，CITATION 1.2.0，无 Release | ① 回溯打 tag `v1.1.0`/`v1.2.0`/`v1.2.1`/`v1.2.2`/`v1.2.3`（按 CHANGELOG 日期对齐 commit）；② 发布 GitHub Release（正文取 CHANGELOG 段）；③ 版本三处一致：CHANGELOG 顶部、`CITATION.cff` 的 `version`/`date-released`、Release tag；④ CONTRIBUTING 写明 SemVer 规则 | ① `git tag` 含 1.2.3；② `sepctl version-check` 校验三处一致；③ 每个 tag 有对应 Release（`gh release list` 数量匹配） | `CHANGELOG.md`、`CITATION.cff`、`CONTRIBUTING.md` | 回溯 tag 需要准确的 commit 对应关系，历史 101 个 commit 需人工确认 |
| P1-06 | 文档真实性 | §2.3.5、§2.7：6 处 `specs/079`、1 处 `metrics.py`、3 处壳仓 `tests/quality`、CODEOWNERS 的 `vercel.json`、2 条 i18n warn | ① 删除或改写失效引用（`specs/079` 改成"历史设计稿，未随仓发布"或直接去掉）；② CODEOWNERS 增 `templates/`、`static/`、`content/`，删 `vercel.json`；③ `check-i18n` 对"数据侧键"给显式白名单而不是 warn；④ 新增 `sepctl docs` ：校验 README/CONTRIBUTING 代码块里的命令在 workflow 中真实存在 | ① `rg -n -e 'specs/079' -e 'metrics\.py' -e 'tests/quality' -e 'vercel\.json'` 只剩说明性文字且指向可访问位置；② `sepctl docs` 0 不符；③ i18n warn 为 0 | `README.md`、`CONTRIBUTING.md`、`SECURITY.md`、`MIGRATION-2.0.md`、`scripts`→`sepctl`、`.github/CODEOWNERS`、`SECURITY-AUDIT-*.md` | 历史审计文档是记录，不应篡改结论 → 只在文首加"现状已变更，见 PRD-2026-12-12"提示 |
| P1-07 | 载荷可裁剪（MathJax/字体） | §2.2.4：17 MB MathJax 与 5.7 MB 字体对每个下游站点无条件复制 | 三种方案择一（§6-02）：① `static/mathjax` 移出主题 `static`，改为独立子模块/可选目录，站点按需 `cp`；② 保留但文档化"不需要数学就删目录"，并给 `sepctl prune` 子命令；③ 拆成 `optional/mathjax/`，`zola.toml` 的 `ignored_static` 无法按站点生效（主题侧），故只能靠 ①/② | ① `math = false` 的安装侧站点产物 ≤ 8 MB；② `math = true` 时 `public/mathjax` 存在且公式页零 404；③ 主题仓 `git clone --depth 1` 体积下降 ≥ 50%（或文档明确不下降的原因） | `static/mathjax/**`、`README.md`、`tools/sepctl`（`prune`）、`.gitmodules`（若用子模块） | 子模块嵌套会让安装路径变复杂（submodule 内的 submodule 需 `--recursive`）→ 优先 ② |
| P1-08 | 关键路径 CSS/字体与请求数 | §2.6.2-2.6.3：`fonts.css` 44.5 KB gzip 占关键 CSS 68%；12 脚本 + 8 样式 | ① `fonts.css` 拆分：拉丁 UI 字体（3 文件）与 CJK 分包分开，CJK 部分改为 `font-display: optional` + 条件加载（如 `@supports` 无法解决，改为构建期按语言生成）；② 8 个 CSS 由 `sepctl build` 拼成 1 个（保留源文件）；③ 12 个脚本按"首屏必需/交互增强/按需"三档合并为 ≤ 5 个（module 顺序语义需保持）；④ 保留 SRI（对拼接产物重新 `get_hash`） | ① 关键路径 CSS gzip ≤ 25 KB；② 每页请求数 ≤ 32（不含按需字体分片）；③ JS gzip ≤ 45 KB；④ 首访字体字节 ≤ 300 KB（CJK 只加载命中分片）；⑤ 拼接后 `integrity` 仍通过（`sepctl audit --expect-integrity`） | `static/css/*`、`templates/partials/head-assets.html`、`templates/partials/scripts.html`、`tools/sepctl`、`zola.toml` | 拼接产物会破坏"原生无构建"的简单性，与 G1"少 hack"有张力 → 只在有预算证据支持时做，且拼接由 Rust CLI 完成（不引入 Node） |
| P1-09 | a11y 补全 | §2.4.3-2.4.8：硬编码 `Loading`、`a11y.css` 仅 13 行、CSP `img-src` 陷阱、无 JS 可读性未验证 | ① `aria-label="Loading"` 改词典键（新增 `search_loading`）；② `a11y.css` 扩到覆盖：`:focus-visible` 统一轮廓、`forced-colors` 下选中态/表格/代码块/脚注引用、`prefers-contrast: more`；③ README 增加"外链图片需自行放宽 `img-src`"；④ 加"禁用 JS"验收：正文、目录链接、脚注、代码块可读 | ① axe serious/critical=0（§5.2 全矩阵）；② `grep -c 'Loading' templates` = 0；③ 禁用 JS 后 6 类信息仍可获取（`sepctl browser --no-js` 断言 DOM 与可见文本）；④ `forced-colors: active` 模拟下 axe 无新增违规 | `templates/partials/search.html`、`static/css/a11y.css`、`static/sep-i18n/*.toml`、`README.md`、`tools/browser` | `forced-colors` 的自动化模拟有限（CDP 无原生开关）→ 用 `Emulation.setEmulatedMedia` 的参数支持情况需在实现期确认，否则降级为人工清单 |
| P1-10 | 外链健康检查 | §2.5.2：`zola check --skip-external-links` 永不检查外链；`link_checker.external_level = "warn"` 形同虚设 | ① `sepctl links`：抽取外链 → HEAD/GET（超时、重试、并发上限、UA）；② flaky 主机白名单（`tests/links/allowlist.toml`）；③ 每周 cron 跑，失败开 issue 不阻断合并 | ① 外链失败数 = 0（白名单外）；② 单次运行 ≤ 60 s；③ 白名单每条带 `expires` | `tools/sepctl`、`tests/links/*`、`.github/workflows/compat.yml` | 外链检查本身脆弱（403/429）→ 只做"报告 + 周级工单"，不进 PR 门禁 |
| P1-11 | 语法高亮 | §2.1.4：`[markdown.highlighting]` 缺配，代码块无高亮 | 启用 `style = "class"` + `light_theme`/`dark_theme` 双主题（0.23 会把高亮 CSS 生成到输出目录），`error_on_missing_language = true`（Zola 文档明确推荐）；主题侧只为 `data-lang` 标签与复制按钮排样式 | ① 代码页 `<code>` 内有 `class="z-…"` 或等价 token 类；② `error_on_missing_language=true` 下 `zola build` 通过；③ 明暗主题下代码块对比度 ≥ 4.5:1（axe 覆盖）；④ 高亮 CSS 文件进入 `sepctl audit` 的引用存在性检查 | `zola.toml`、`static/css/components.css`、`templates/partials/head-assets.html` | 视觉基线变化 → 需用户确认（§6-03）；双主题 CSS 增加体积，需计入预算 |
| P1-12 | 性能预算门禁 | §2.6.8：预算只存在于一份不存在的 `metrics.py` 的输出记录里 | `sepctl metrics`：解析 `public/` 计算 HTML/CSS/JS/字体字节与 gzip、每页请求数、每页字体字节，对照 `budgets.toml` 阈值，超出即非零退出；CI 每腿执行 | ① `budgets.toml` 至少含 §5.3 的 6 项；② 故意把阈值调小后命令失败；③ CI 输出表格化预算报告并写入 job summary | `tools/sepctl`、新增 `budgets.toml`、`.github/workflows/ci.yml` | 阈值需按实测留 10-15% 余量，否则频繁红 |

### 4.3 P2（增强与可选）

| 编号 | 标题 | 说明与验收要点 |
| --- | --- | --- |
| P2-01 | 搜索增强 | 结果按"词条 › 小节"已有；可加：分区过滤、搜索历史（sessionStorage 已有）、`Escape` 关闭后的焦点归还断言、空状态文案走词典 |
| P2-02 | 提交 Zola 主题画廊 | 已满足硬性要求（1600×1000 截图、`zola.toml` 演示站、26 KB README）；动作是把本仓作为 submodule 加入 `getzola/themes` 并发 PR，同时在 README 加"画廊条目"链接；验收：PR 合入或明确收到拒绝理由 |
| P2-03 | 多语言与 RTL | 当前 zh/en + fixture 的 RTL 双语；建议补 `ar` 或 `he` 的实测页面（`text_direction()` 已用），并把"新增语言要改哪些文件"写成 checklist；验收：新增语言的完整构建 + axe 0 违规 |
| P2-04 | 打印与 PDF | `print.css` 仅 72 行；建议覆盖：隐藏导航/侧栏/搜索、显示链接 URL、分页控制、脚注就地展开；验收：print 模拟下 `sep-doc` 单栏、无截断表格 |
| P2-05 | 结构化数据扩展 | 现有 `ScholarlyArticle`（预设内）；建议加 `WebSite`+`SearchAction`、`BreadcrumbList`（与 P0-05 的 breadcrumbs 实现联动）；验收：`json_encode` 转义用例覆盖 `</script>`（已有 `jsonld-fixture`） |
| P2-06 | 内容侧 lint | 标题层级跳跃、空 `alt`、表格无表头、锚点重复、外链缺文本；并入 `sepctl content-lint`；验收：演示内容 0 违规，故意注入 1 处即失败 |
| P2-07 | 404 就近建议 | 纯静态方案：构建期生成"路径 → 近似页"映射（前缀匹配 + 编辑距离），404 页给出 3 条候选；验收：随机 20 条错误路径中 ≥ 60% 给出正确候选 |
| P2-08 | 脚手架子命令 | `sepctl new <dir>` 生成最小可用站点（`zola.toml` + `sep-site.toml` + 3 篇内容）；验收：生成后 `zola build` 0 warning、`sepctl install-check` 通过 |
| P2-09 | 双图改 `<picture>` | 现用两张 `<img>` + `display:none`；改 `<picture><source media="(prefers-color-scheme: dark)">` 只下载一张；验收：不同 src 的双图页请求数减少 1 |

### 4.4 非功能需求（单列）

| 编号 | 类别 | 要求 | 阈值 / 判定 |
| --- | --- | --- | --- |
| N-01 | CI 时长 | 单 leg ≤ 8 min，全 workflow ≤ 15 min，浏览器套件 ≤ 5 min | 超时即红；连续 10 次运行取中位数 |
| N-02 | 可复现性 | 同平台重复构建清单一致；跨平台差异为空（Pagefind 除外） | `sepctl metrics --manifest` 比对 |
| N-03 | 可维护性 | 门禁语言种类 = 1（Rust）；新增门禁必须落在 `sepctl` 子命令内 | `git ls-files '*.py' '*.sh'` 为空；`tools/` 内只有 Rust |
| N-04 | 供应链 | 随主题分发的第三方文件 100% 在 `THIRD-PARTY.lock`；action 100% SHA 钉版；`zizmor` 0 high | `sepctl lock`、`sepctl supply-chain` |
| N-05 | 可访问性 | WCAG 2.2 AA：axe serious/critical = 0，moderate ≤ 5 且逐条登记 | §5.2 矩阵 |
| N-06 | 性能 | 移动模拟 LCP ≤ 2.5 s、CLS ≤ 0.02、TBT ≤ 200 ms；桌面 LCP ≤ 1.2 s | §5.3 |
| N-07 | 体积 | 首访传输 ≤ 350 KB（不含按需字体分片）；`math=false` 站点产物 ≤ 8 MB | §5.3 |
| N-08 | 文档一致性 | README 中的每条命令都在 CI 中真实执行；配置表键集 == `theme.toml` 键集 | `sepctl docs`、`sepctl theme-contract` |
| N-09 | 安全 | 线上响应头缺失项登记为已知限制；CSP `unsafe-inline` 的成因与移除路径写入文档 | `templates/partials/csp.html` 注释与 README 一致 |

---

## 5. 验收标准与度量（D）

### 5.1 测试矩阵

| 维度 | 取值 | 说明 |
| --- | --- | --- |
| 页面（31 个 HTML） | `/`、`/404.html`、`/generic/`、`/generic/intro/`、`/generic/advanced/`、`/generic/deep/`、`/manual/`、`/manual/chapter-one/`、`/manual/chapter-two/`、`/demo/`、`/demo/about/`、`/demo/entry/`、`/demo/code/`、`/demo/components/`、`/demo/layout-page/`、`/demo/switches/`、`/demo/math/`、`/demo/math-fallback/`、`/demo/volume/`、`/demo/volume/mind/`、`/demo/extra/`、`/demo/extra/ref-one/`、`/demo/extra/ref-two/`、`/en/`、`/en/demo/`、`/en/demo/entry/`、`/en/demo/code/`、`/en/demo/components/`、`/en/demo/extra/`、`/en/demo/layout-page/`、`/en/demo/switches/` | 以 `find public -name '*.html'` 为准；新增页面自动纳入（不许硬编码清单） |
| 视口 | 375×667、390×844、768×1024、1280×800、1536×864、1920×1080 | 375/390 覆盖主流手机，768 覆盖平板竖屏，其余覆盖桌面断点（主题断点 48rem/64rem/80rem） |
| 主题 | `light`、`dark` | 通过 `?theme=` 与 `Emulation.setEmulatedMedia` 双路验证 |
| 加载条件 | 冷缓存（新 context）、`Network.setCacheDisabled(true)` | 避免缓存掩盖请求失败 |
| 组合数 | 31 × 6 × 2 = **372** 次页面加载（console/网络/异常全量）；axe 抽样 8 页 × 3 视口 × 2 主题 = 48 次；性能 5 页 × 2 视口 = 10 次 | axe 抽样页：`/`、`/404.html`、`/demo/entry/`、`/demo/components/`、`/demo/math/`、`/manual/chapter-one/`、`/en/demo/entry/`、`/demo/layout-page/` |
| 目标站点 | ① 本地产物（先 `zola build` → `pagefind` → 本地 HTTP）；② 演示站线上；③ 主阅读站线上（只读） | 三者分别产出报告，互不掩盖 |

### 5.2 失败判定（硬性）

| 项 | 通过 | 失败 |
| --- | --- | --- |
| console | `error` = 0、`warning` = 0、`assert` = 0、`log/info/debug` = 0 | 任一 > 0 且不在 allowlist；allowlist 条目过期 |
| JS 异常 | `Runtime.exceptionThrown` = 0 | 任一异常（含 Promise rejection） |
| 网络 | 同源 4xx/5xx = 0；`loadingFailed` = 0（`ERR_ABORTED` 除外，需登记原因） | 任一失败请求 |
| axe | serious = 0、critical = 0、moderate ≤ 5 且逐条登记 | 超阈值或出现新规则未登记 |
| 结构 | 每页恰好 1 个 `h1`、1 个 `main`；多个 `nav` 允许，但必须有互不相同的 `aria-label`；无同名 landmark；无标题跳级（h1→h3） | 任一不满足 |
| 布局 | 每个视口下 `document.scrollWidth ≤ window.innerWidth + 1`（横向溢出 0） | 溢出 > 1 px |
| 交互 | 搜索：打开→输入→有结果→Esc 关闭→焦点回到触发按钮；侧栏：窄屏开→关；TOC：点击跳转到正确锚点 | 任一失败 |
| 无 JS | 禁用 JS 后正文、目录链接、脚注、代码块文本可获取 | 信息缺失 |

### 5.3 预算与阈值

| 指标 | 阈值 | 采集方式 |
| --- | --- | --- |
| 首屏关键 CSS | gzip ≤ 25 KB | `sepctl metrics` |
| 全站 CSS | gzip ≤ 70 KB | 同上 |
| JS | gzip ≤ 45 KB | 同上 |
| 单页请求数 | ≤ 32（不含按需字体分片） | `sepctl metrics` |
| 首访字体字节 | ≤ 300 KB | CDP `Network.dataReceived` 汇总 `font` 类型 |
| 移动 LCP（4× CPU、Slow 4G） | ≤ 2.5 s | CDP PerformanceObserver |
| 桌面 LCP | ≤ 1.2 s | 同上 |
| CLS | ≤ 0.02 | 同上 |
| TBT | ≤ 200 ms | 同上 |
| 安装侧产物（`math=false`） | ≤ 8 MB | `du -sb public` |
| 演示站产物 | ≤ 26 MB | 现状 24 MB，留 8% 余量 |
| `zola build` | 0 warning，≤ 2 s（本地）/ ≤ 10 s（CI） | 构建输出解析 |
| 门禁总时长 | 单 leg ≤ 8 min | workflow 计时 |

### 5.4 报告产物

| 文件 | 内容 | 保留 |
| --- | --- | --- |
| `reports/browser-<target>.json` | 每组合的 console/网络/异常/axe/性能原始数据 | CI artifact 90 天 |
| `reports/browser-<target>.summary.md` | 人读摘要：失败清单、allowlist 命中、性能分位 | 同上 |
| `reports/budgets.md` | 各项预算实测值 vs 阈值 | 同上 |
| `reports/manifest-<os>.json` | 产物 `path+sha256` 清单 | 同上 |

---

## 6. 待确认问题（E，需用户拍板，共 8 条）

| 编号 | 问题 | 推荐选项 | 理由 |
| --- | --- | --- | --- |
| Q-01 | 主阅读站（`taophilosophy.github.io`，源码在壳仓）当前由 Bun/TypeScript 构建与部署，与 G3"生产禁 Node/Bun"直接冲突。本轮是否只做"线上只读测试 + 记录"，还是把壳仓改造纳入范围？ | **只读测试 + 记录**，另立项目改造壳仓 | 本 PRD 的范围是主题与部署站；壳仓改造涉及内容转换器（`gitbook2zola.ts`）重写，工程量与风险都远超本轮；先保证主题侧零 Node，避免两头同时动 |
| Q-02 | MathJax 17 MB 如何从"无条件分发"改为"按需"？ | **保留目录 + `sepctl prune` + README 明示**（方案②） | 子模块嵌套会让安装路径变复杂（需 `--recursive`），而裁剪命令零安装成本；若后续确有大量下游投诉，再改子模块 |
| Q-03 | 是否启用语法高亮（`style = "class"` + 明暗双主题）？这会改变现有代码块外观 | **启用** | 文档主题无高亮是明显功能缺口；0.23 已把高亮 CSS 生成到产物目录，不引入 Node；视觉变化写进 CHANGELOG |
| Q-04 | 浏览器测试用哪个 Chrome？ | **钉 Chrome for Testing 版本**（`chromiumoxide` 下载器） | 保证本地与 CI 结果一致；避免 runner 镜像升级导致红绿抖动；代价是首次下载 ~150 MB，需缓存 |
| Q-05 | 删除死键并修正默认值属于破坏性变更，版本号怎么走？ | **2.0.0** | `toc_file` 删除、`math`/`pagefind` 默认值语义变化，下游可能依赖旧行为（尤其"复制模板"用法）；按 SemVer 走主版本并给 `MIGRATION-3.0.md` |
| Q-06 | 外链检查的频率与失败策略？ | **每周 cron + 失败开 issue，不进 PR 门禁** | 外链失败多来自对方站点（403/429），进 PR 门禁会造成无关红；周级工单足以覆盖 |
| Q-07 | GitHub 官方 action 内部运行 Node（如 `deploy-pages` 的 `punycode` DEP0040）是否算违反"零 Node"？ | **算唯一例外，写入文档** | 该运行时由 GitHub 提供、不可替换；我们能控制的是"自己的命令不调用 node/npm/bun"。壳仓用 `NODE_OPTIONS` 抑制告警的做法不应模仿 |
| Q-08 | 壳仓 `tests/quality/`（Bun/Playwright）在 P0-02 完成后是否下线？ | **下线，并把它作为本仓 Rust 套件的回归对照一次性跑通** | 双套并行会长期分叉；先对照一次证明等价，再删，避免失去唯一现存的浏览器证据 |

---

## 7. 附录

### 7.1 现状事实表（供实现期对照）

| 项 | 实测值 | 命令 |
| --- | --- | --- |
| 模板 | 29 个（根 7 个、`components/` 8 个、`partials/` 12 个、`presets/sep-cn/` 2 个） | `find templates -type f` 计数 |
| CSS/JS | CSS 8 个文件 4,011 行；JS 14 个文件 1,279 行（另 1 个许可证文件；不含第三方 min 内容） | `wc -l static/css/*.css static/js/*.js` |
| 演示内容 | 30 篇 `.md` | `find content -name '*.md'` 计数 |
| 产物 | 31 个 HTML；`zola build` 报 20 pages / 9 sections；`public` 24 MB | `find public -name '*.html'` 计数；`zola build` |
| 静态 | 23 MB：mathjax 17 MB（72 文件）、fonts 5.7 MB（115 文件）、css 237 KB、js 100 KB | `du -sh static/*` |
| 字体 | 114 条 `@font-face`；`fonts.css` 143,104 B / 44,568 B gzip | `grep -c '@font-face' static/css/fonts.css` |
| 构建性能 | `zola build` 747 ms；`zola check` 74 ms | `time zola build` |
| 门禁耗时 | check-site <1 s、snapshot 1 s、i18n 6 s、lock <1 s、audit <1 s | 逐条计时 |
| 门禁结果 | 全绿：31 HTML 0 告警；i18n 64 键 / 56 引用（2 warn）；第三方 12 组通过 | 见 R1-R3 |
| 线上 | 200；`cache-control: max-age=600`；无 CSP/XFO/nosniff/Referrer-Policy 响应头；404 页面 404 状态 + 3,811 B | `curl -I` |
| CI | `python3` 5 处、`bash scripts` 7 处；三腿覆盖不对称；`canary` 为 `continue-on-error` | `grep -c` |

### 7.2 第三方版本核对（2026-12-12，npm registry `latest`）

| 组件 | 仓内版本 | 最新 | 结论 |
| --- | --- | --- | --- |
| Zola | 0.23.6 | 0.23.6 | 最新 |
| Pagefind | 1.6.0 | 1.6.0 | 最新 |
| MathJax | 4.1.3 | 4.1.3 | 最新 |
| `@mathjax/mathjax-newcm-font` | 4.1.3 | 4.1.3 | 最新 |
| littlefoot | 4.1.4 | 4.1.4 | 最新 |
| medium-zoom | 1.1.2 | 1.1.2 | 最新 |
| 字体 | LXGW WenKai GB 1.530 / Source Sans Pro v24 | — | 仓内钉值，需 `sepctl lock --check-latest` 定期核对 |

### 7.3 证据索引（复现命令）

1. **R1 构建与链接**：`zola build && zola check --skip-external-links` — 747 ms / 74 ms，0 warning。
2. **R2 四道文本门禁**：`python3 scripts/check-site.py sep-site.toml`、`python3 scripts/snapshot.py`、`bash scripts/check-i18n.sh`、`python3 scripts/verify-third-party-lock.py` — 全绿；i18n 6 s。
3. **R3 产物审计**：`cargo run --locked --manifest-path tools/audit/Cargo.toml -- public --expect-integrity` — 31 HTML，0 告警。
4. **R4 Zola 内建函数使用统计**：`grep -rhoE 'get_url|load_data|get_hash|get_section|get_page|get_image_metadata|text_direction|json_encode' templates` 后 `sort`、`uniq -c`。
5. **R5 配置键覆盖率**：`grep -nE 'catalog_switch|footer_meta|outline_level|toc_file|breadcrumbs' README.md theme.toml`。
6. **R6 语义骨架**：`grep -oE '<main|<nav|<header|<footer|<aside|aria-label="[^"]*"' public/index.html` 后 `sort`、`uniq -c`。
7. **R7 线上响应头**：`curl -sI https://taophilosophy.github.io/zola-sep/`。
8. **R8 关键路径 CSS**：对 `public/css/*.css` 逐个 `wc -c` 与 `gzip -c` 后 `wc -c`。
9. **R9 门禁语言分布**：`grep -c 'python3' .github/workflows/*.yml`、`grep -c 'bash scripts' .github/workflows/*.yml`。
10. **R10 版本新鲜度**：`curl -s https://registry.npmjs.org/<pkg>/latest`（mathjax、medium-zoom、littlefoot、pagefind）。

### 7.4 与七条目标的追溯矩阵

| 目标 | 对应需求 |
| --- | --- |
| G1 上游契合 / 少 hack / 可升级 | P0-05、P1-01、P1-11、P2-02 |
| G2 开源与行业规范 | P1-04、P1-05、P1-06、N-04 |
| G3 Rust 化 / 去 Node | P0-01、P0-04、N-03、Q-01、Q-07 |
| G4 全量测试 / 控制台零告警 | P0-02、P0-03、P1-09、§5.1-§5.2 |
| G5 最新版本 | P1-03、§7.2 |
| G6 功能与非功能建议 | §4.3、§4.4 |
| G7 力求完美 | P1-07、P1-08、P1-12、N-01…N-09 |

---

**变更记录**

| 版本 | 日期 | 变更 |
| --- | --- | --- |
| 1.0 | 2026-12-12 | 首版：现状评估、对标、需求池、验收矩阵、待确认问题 |
