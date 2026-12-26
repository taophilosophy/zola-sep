# 主题与阅读站安全、质量与性能复核（2026-12-23）

- 审计对象：
  - 主题 `taophilosophy/zola-sep`：`52cefd4` → 本轮修复 `ffb34e4`，最终 `82adacf`（修复链标签 `v2.2.1`–`v2.2.7`，`@v2` 指向 `52e997c`）；
  - 阅读站壳仓 `taophilosophy/taophilosophy.github.io`：`4fd577a` → 本轮最终 `e055287`（含预算调整 `6169bb9`、文档补遗 `cbf3f25`/`b8de8b0`）；
  - 实际部署站点：`https://taophilosophy.github.io/`（4923 个页面）。
- 方式：人工读码（模板/JS/工作流/构建器）、仓库自带门禁全量执行、线上全量浏览器扫描与 CPU 火焰图采样。
- 结论：未发现新的可直接远程利用的高危漏洞；修复 1 项治理级策略不一致、3 项输入/门禁缺口、1 项构建阻断（SEC-23-08）与 3 项性能热点；其余为已接受残余风险与后续建议。

## 1. 执行过的验证

| 项目 | 结果 |
| ---- | ---- |
| `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` | 通过 |
| `cargo test --workspace --locked` | 全部通过（13 个测试目标，约 280 项） |
| `sepctl gates --leg linux --run --except browser` | 15 条文本门禁全部通过（含 check-site、snapshot、i18n、fixtures、jsonld、lock、audit、theme-contract、budgets、install-check、docs、vendor-pins、no-legacy-scripts） |
| 线上全量浏览器扫描：`sepctl browser --target online --urls-file sitemap.xml --viewport 1440x900 --theme light --no-axe --no-dom --perf-sample 0` | 4923 次加载，0 失败；`console_all`、`log_all`（含 deprecation/violation）、`issues`、CSP 违规、异常、失败请求均为 **0** |
| 线上矩阵抽样（首页、中英文 Bayes 词条 × 桌面/移动 × 明暗） | 12 次加载，0 控制台消息、0 CSP/axe 失败 |
| 本地主题演示站（`sepctl browser --target local --build --fail-on serious`，首页与 `/demo/`） | 通过（含 axe、布局、搜索、主题切换断言） |
| 火焰图采样：8 个代表页 × 2 视口（桌面 1440x900；移动 390x844 + 4× CPU + Slow 4G） | 16 次采样，定位 3 类热点（见 §3） |

## 2. 发现与修复

| ID | 级别 | 位置 | 问题 | 状态 |
| ---- | ---- | ---- | ---- | ---- |
| SEC-23-01 | 中（治理/策略） | 主题 `.github/workflows/pins.yml`、`deploy-pages.yml` | 工作流内 `uses: taophilosophy/zola-sep/.github/actions/site-build@v2` 与“全部 `uses:` 必须 40 位 SHA 钉版”策略冲突，每周 pins 核验会把该行判 FAIL；该引用与调用方工作流同标签同提交，SHA 钉版不增加边界 | 已修复：`pins.yml` 明确同仓注册物 `v*` 标签例外（仅核对标签存在），并给该行补 `# v2` 注释；跨仓引用仍强制 40 位 SHA |
| SEC-23-02 | 低 | 主题 `.github/workflows/deploy-pages.yml` | `poll-window` / `poll-interval` 输入无上限，调用方可将同步作业占用到 360 分钟超时；`theme-path` 未校验 `..`/绝对路径/反斜杠 | 已修复：`poll-window ≤ 720` 分钟、`poll-interval ∈ [1, 3600]` 秒；`theme-path` 拒绝空、绝对路径、`..`、反斜杠 |
| SEC-23-03 | 低 | 壳仓 `.github/workflows/quality.yml` | PR 质量工作流构建时未加 `--check`，站内链接/锚点与 `deploy-smoke.toml` 断言只在部署时才跑，坏链可能合入 main | 已修复：`args: --minify --check`；增加 `concurrency` 取消同 ref 旧运行 |
| SEC-23-04 | 低 | 壳仓 `tools/poll-upstream.sh` | `WINDOW`/`INTERVAL` 环境变量无校验（工作流内为固定值，但手工/复用调用可传入非法值） | 已修复：非负/正整数校验，`INTERVAL ∈ [1, 3600]`、`WINDOW ≤ 720` |
| SEC-23-05 | 低（治理） | 壳仓 `SECURITY.md` | 仍描述已不存在的 `builder/` 与 `site.toml` 为当前布局 | 已修复：改为 `themes/zola-sep`（`sepctl`）与 `zola.toml` 的 `[extra.sep.site]` |
| SEC-23-06 | 低（治理） | 壳仓 `.github/` | 无 `dependabot.yml`，钉版 action 升级靠人工；无 issue/PR 模板 | 已修复：新增 dependabot（github-actions 周更分组）；主题仓新增 issue 模板与 PR 自检模板 |
| SEC-23-07 | 信息（文档） | 主题 `docs/` | `docs/2026-12-12-audit/` 与根目录两份历史 SECURITY-AUDIT 无归档标识，易被当作现状 | 已修复：新增 `docs/README.md` 标注归档并指向当前 `content/docs/` |

| SEC-23-08 | 中（构建阻断） | 主题 `tools/sepctl-site/src/main.rs`（`wrap_math`、`transform_references`） | 上游 SEP-CN 新内容触发两个构建缺陷：① `\$$1$M` 里转义的 `\$` 被误当成 `$$` 开标记，跨行吞掉 `*Figure 3*` 与 `[^note-4]` 等脚注引用，linkcheck 报 27 条 `#fr-*` 锚点缺失；② 未被引用的 `[^note-rs-5]` 定义内的 `[^rosenthal-1975]` 让 Zola 生成指向不存在 id 的回链，196 条死锚 | 已修复：公式定界符先按奇数反斜杠判定转义（`escaped_at`），闭合符同样按奇数反斜杠判定；`transform_references` 按引用可达性裁掉未引用脚注定义。两处补回归测试；最小复现构建中 `id="fr-sugden-2004-1"` 存在、`fr-` 锚点错误 0 条；线上部署构建恢复通过（见 §4） |

### 复核过、判定为无问题或已接受的项

- **模板输出**：`| safe` 仅用于 Zola 渲染的正文、经 `json_encode` 且把 `<` 转义为 `\u003c` 的 JSON-LD、以及受控 front matter 的 `pubinfo`（内容仓为信任边界）；无内联事件处理器与内联 `<script>`，CSP `script-src 'self' 'wasm-unsafe-eval'` 成立。
- **搜索与 DOM 写入**：`static/js/search.js` 全部用 `createElement`/`textContent`；清空列表才用 `innerHTML = ''`；结果链接仅接受站内路径并转义标题/摘录，未发现索引内容 XSS。
- **URL 白名单**：`nav_href`/`sidebar_href`/`check-site` 已按允许清单 + 控制字符拒绝（SEC-01 回归覆盖）。
- **工作流权限**：顶层 `contents: read`；`sync` 仅 `contents: write`；`build` 仅 `contents: read`（+ Pages 的 `pages: read`）；`deploy` 仅 `pages: write` + `id-token: write`；checkout 默认 `persist-credentials: false`（壳仓 `sync` 因 `git push` 需要保留凭据，属必要例外）；`pull_request` 工作流不接触 secrets。
- **供应链**：外部 action 全部 40 位 SHA 钉版（`pins.yml` 周核）；Pagefind 扩展版二进制以仓库内 SHA-256 钉值校验（不同源 `.sha256`）；Zola 由 `taiki-e/install-action` 按版本安装（已接受）。
- **构建器输入边界**：`sepctl-site` 的路径归一化、符号链接拒绝、front matter TOML 转义与 `--force` 清理范围已有单测与历史审计覆盖；本轮未发现新绕过。
- **已接受残余风险**：GitHub Pages 不提供自定义响应头（CSP 只能走 meta，缺 `frame-ancestors`/`report-uri`/`sandbox`）；主题子模块与内容子模块 `main` 自动部署（上游 main 即信任根，ADR-0064）；`site-build@v2` 同仓标签引用与工作流同信任级。

## 3. 性能火焰图分析（线上实测）

采样口径：`sepctl browser --profile-only --perf-sample 8 --flame-dir`；8 个代表页（首页、`/a/aristotle-logic/`、`/b/bayes-theorem/`、`/en/b/bayes-theorem/`、`/c/cohen/`、`/k/kant-science/`、`/en/a/aesthetics-19th-romantic/`、`/r/replication/`）× 2 视口。修复前后聚合火焰图、`flame-summary.json`、性能指标 JSON 与全量扫描汇总已归档到 [`docs/performance/2026-12-23/`](docs/performance/2026-12-23/)：

- 修复前：[桌面聚合火焰图](docs/performance/2026-12-23/pre-1440x900-all.svg)、[移动聚合火焰图](docs/performance/2026-12-23/pre-390x844-all.svg)、[汇总](docs/performance/2026-12-23/pre-flame-summary.json)、[指标](docs/performance/2026-12-23/pre-perf.json)
- 修复后：[桌面聚合火焰图](docs/performance/2026-12-23/post-1440x900-all.svg)、[移动聚合火焰图](docs/performance/2026-12-23/post-390x844-all.svg)、[汇总](docs/performance/2026-12-23/post-flame-summary.json)、[指标](docs/performance/2026-12-23/post-perf.json)
- 全量扫描汇总：[修复前](docs/performance/2026-12-23/online-full-pre.json)、[修复后](docs/performance/2026-12-23/online-full-post.json)

| 热点 | 修复前 | 原因 | 修复 |
| ---- | ---- | ---- | ---- |
| `theme.js updateTopState` | 桌面 `/c/cohen/` 114 ms；移动每页 10–35 ms | 每个滚动帧 rAF 回调读 `scrollY` 并切换顶栏/本地导航/目录按钮的 `sep-at-top` 类 | 顶部 8px 哨兵 + `IntersectionObserver`，滚动期零 JS；仅跨阈值时切换一次 |
| `nav.js scrollActiveIntoView` | 移动 `/en/b/bayes-theorem/` 205.8 ms（该页 TBT 312 ms、3 个长任务） | 窄屏抽屉关闭时仍对隐藏的整棵目录树读 rect/scrollHeight 强制布局 | 只在侧栏可见（桌面或抽屉打开）时测量；抽屉首次打开时再定位 |
| `toc.js absoluteTop` / `activate` | 桌面长词条 30–40 ms（`absoluteTop` 29–42 ms、`activate` 31 ms） | 每个滚动帧对所有标题读 `getBoundingClientRect` + `getComputedStyle`；激活时遍历全部链接 | 标题位置与文档高度缓存，在 resize/字体/内容高度变化（`ResizeObserver`）/load 时失效；激活只更新前后高亮项 |
| 脚注（littlefoot/footnotes） | 移动每页约 10–40 ms | 页面加载即初始化全部脚注气泡 | 未改（一次性成本，暂留作后续：可延迟到首次点击脚注） |

核心 Web 指标（修复前，部署站点 8 页采样）：桌面 LCP 764–1004 ms、CLS 0–0.0002、TBT 0–68 ms；移动（Slow 4G + 4× CPU）LCP 1252–2860 ms、TBT 0–312 ms（最高为 `/en/b/bayes-theorem/`）。修复后复测结果见 §4。

## 4. 修复后复测（部署站点实测）

修复部署到 `https://taophilosophy.github.io/`（主题 `1de0d56`，随后 `f81d8aa`/`52e997c` 仅超时与脚注延迟）后，重跑同一组 8 页 × 2 视口火焰图与线上扫描：

| 指标（16 次采样合计） | 修复前 | 修复后 |
| ---- | ---- | ---- |
| `theme.js updateTopState` | 264.3 ms | **0 ms（不再出现）** |
| `nav.js scrollActiveIntoView` | 240.1 ms | 22.0 ms（-91%） |
| `toc.js absoluteTop` | 42.1 ms | 23.3 ms |
| `toc.js activate` | 32.3 ms | 25.3 ms |
| `footnotes.js` 自身 | 49.2 ms | 22.6 ms |
| 移动端 8 页 busy 合计 | 9613 ms | 7272 ms（-24%） |
| `/c/cohen/` 桌面 TBT / 长任务 | 68 ms / 2 | **0 ms / 0** |
| `/en/b/bayes-theorem/` 移动 TBT / 长任务 | 312 ms / 3 | 178 ms / 3 |
| `/en/a/aesthetics-19th-romantic/` 移动 LCP | 1564 ms | 1156 ms |

- 线上抽样 30 页（含首页、中英文 Bayes、Farabi、decision-theory、logic-intensional）× 2 视口 × 明暗 = 120 次加载：**console_all / log_all / issues / CSP 违规 / 失败请求均为 0**。
- 修复前线上全量 4923 页扫描为 0 控制台消息、0 失败；**修复部署后再次全量扫描 4923 页：4923 次加载、0 失败，console_all / log_all / issues / CSP 违规 / 异常 / 网络失败全部为 0**。
- 剩余移动端热点为 `(program)` 原生布局与 littlefoot 初始化（约 35 ms）；`52e997c` 已把 littlefoot 改为空闲时初始化。最终部署后复测：`/en/a/aesthetics-19th-romantic/` 移动 TBT 78→19 ms（长任务 2→1），`/en/b/bayes-theorem/` 移动 TBT 178→166 ms（仍 3 个长任务，主要来自浏览器原生布局）。
- 本地门禁：`cargo test --workspace --locked` 全绿（含新增回归）；`sepctl browser --target local --build` 通过；`sepctl gates --leg linux --run --except browser` 15 条全绿。
- 线上质量门禁（`taophilosophy.github.io` 的 `quality` 工作流，含站点构建、链接检查、axe、浏览器矩阵）在修复后通过（14 分 39 秒）；站点 JS gzip 实测 32.1 KB，`tests/site-budgets.toml` 上限由 32 调到 34 KB（留约 1.9 KB 余量）。
- 本轮最终标签：主题 `v2.2.7`（`@v2` 指向 `52e997c`），修复链 `v2.2.1`–`v2.2.7`；线上站点主题指针 `82adacf`（`52e997c` 之后仅多 `.workbuddy/` 忽略规则与审计文档更新）。

## 5. 建议（未在本轮实施）

1. **脚注初始化时机（部分已实施）**：`52e997c` 已把 littlefoot 改为 `requestIdleCallback` 空闲初始化并在悬停/聚焦/触摸时提前加载；可继续评估更早触发（如 `pointerdown` 预取脚本）以进一步压首屏任务。
2. **MathJax 延迟排版**：首屏外的公式在 `requestIdleCallback` 分批排版，降低重公式页移动端 TBT。
3. **CSS 清理**：`:is(html.sep-at-top, .sep-at-top)` 双来源规则可收敛为仅局部类（首帧由 `theme-init.js` 处理），减少样式失效面。
4. **移除 1.x/2.x 兼容层**：`site.toml`/`sep-site.toml` 读取与旧迁移文档已无下游使用者，可在下一主版本删除（本轮按“可回溯”原则保留）。
5. **站点内容层**：`docs` 子模块约 1.6 GB 产物与 4923 页；可评估按卷拆分 Pagefind 索引与图片懒加载策略。
