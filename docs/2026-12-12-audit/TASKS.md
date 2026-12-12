# TASKS：zola-sep 门禁 Rust 化、浏览器测试与 CI 重架构

| 项 | 值 |
| --- | --- |
| 上游 | `ARCH-rust-gate-toolchain.md`（ARCH-2026-12-12-01）+ `PRD-full-audit-remediation.md` |
| 日期 | 2026-12-12 |
| 任务总数 | **20**（T01–T20），分 5 个工作包 |
| 组织方式 | 顶层 5 个工作包 = 交付单元（对齐团队流程的 5 个硬性工作包上限）；包内每个任务 = 工程师一次能做完并可用一条命令验证的最小粒度 |
| 优先级 | P0 = 阻断本轮交付；P1 = 本轮必须完成但非最早阻断；P2 = 挂点/文档 |

## 工作包与任务对照

| 工作包 | 任务 | 目标 |
| --- | --- | --- |
| A 骨架与流水线 | T01, T02, T20 | 先有一条能跑的流水线，即使子命令还是 stub |
| B 脚本迁移 | T03, T04, T05, T06, T07 | 6 个脚本 + `tools/audit` 逐条迁入 `sepctl`，每条附等价性验证 |
| C 浏览器子系统 | T10, T11, T12, T13 | 静态服务器 → 事件采集 → axe → 性能与报告，四步走 |
| D 主题侧修正 | T08, T09, T14, T15 | 契约单一真源、性能预算、语法高亮、fonts 关键路径、a11y |
| E 收口 | T16, T17, T18, T19 | CI 对齐、文档同步、主站方案、清理与 2.0.0 |

关键路径（不可并行）：`T01 → T10 → T11 → T12 → T13 → T16 → T17 → T19`；`T02 → T16`。其余任务只依赖 T01，可从第一天铺开并行。

**命令写法约定**：下文的验收命令为省版面写作 `cargo run --locked -p sepctl -- …`。实际落到 `gates.toml`、README、CI 时必须写全 `cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- …`（workspace 根在 `tools/`，省略后从仓库根执行会找不到包）。同理 `cargo test -p sepctl-core` 需带 `--manifest-path tools/Cargo.toml`。

---

## 工作包 A：骨架与流水线

### T01 工作区骨架与 CLI 骨架

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | 无 |
| 产出文件 | `tools/Cargo.toml`（workspace）、`tools/Cargo.lock`、`tools/rust-toolchain.toml`、`tools/sepctl-core/{Cargo.toml,src/lib.rs,src/exit.rs,src/format.rs}`、`tools/sepctl/{Cargo.toml,src/main.rs,src/proc.rs}`、`tools/sepctl-browser/{Cargo.toml,src/lib.rs}`（空壳）、`.gitignore`（`target/`、`reports/`） |

内容要求：
1. workspace 三个 member；`sepctl` 的 `[features] browser = ["dep:sepctl-browser","dep:tokio"]`、`net = ["dep:reqwest","dep:tokio"]`，`sepctl-browser` 为 optional path 依赖。
2. `clap` derive 注册 §2.2 的 18 个子命令（全部 stub：打到 stderr `未实现` 并返回 `4`），全局 `--format=human|json`。
3. `sepctl-core::exit` 定义 `EXIT_OK=0 / EXIT_FAIL=1 / EXIT_USAGE=2 / EXIT_SKIPPED=3 / EXIT_INTERNAL=4` 与 `Finding{level,code,path,line,message,hint}`。
4. `sepctl-core::format` 的 human 渲染必须与旧脚本的措辞**逐字**一致（`error:` / `warn:` / 末行汇总），因为文档与 issue 里到处引用这些字符串。

验收：

```bash
cargo build --locked --manifest-path tools/Cargo.toml -p sepctl
cargo run  --locked --manifest-path tools/Cargo.toml -p sepctl -- --help   # ≥ 18 个子命令
cargo tree --locked -p sepctl | grep -E 'chromiumoxide|tokio|reqwest|tiny_http' && exit 1 || echo "默认构建无浏览器依赖 ✓"
cargo run  --locked --manifest-path tools/Cargo.toml -p sepctl -- browser ; test $? -eq 2
```

### T02 `gates.toml` 单一真源 + `gates`/`docs` 子命令 + 可复用 workflow

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01 |
| 产出文件 | `tools/gates.toml`、`tools/sepctl/src/cmd/gates.rs`、`tools/sepctl/src/cmd/docs.rs`、`.github/workflows/gates.yml`、`tools/sepctl-core/src/gates.rs`（解析 + 腿比对 + 允许可执行文件集校验） |

内容要求：`gates.toml` 的 schema 与 14 条 gate 见 ARCH §5.1；`gates --leg L --format json` 输出 `[{"id","run","timeout_min"}...]` 供 `fromJSON` 用；`gates --diff-legs` 输出各腿差异；`gates --verify` 断言 gate 数量 == 常量（初始 **14**，T19 增加 `no-legacy-scripts` 后改为 **15**，两处必须同步改）且每条有 `timeout_min` 与合法 `run[0]`。`docs --check-commands` 本轮允许"文档尚未改完"——先只校验 `gates.toml` 内部一致性，README 校验在 T17 打开。

验收：

```bash
cargo run --locked -p sepctl -- gates --leg linux  --format json | head -c 200
cargo run --locked -p sepctl -- gates --diff-legs        # 差异集合必须只有 {"browser"}
cargo run --locked -p sepctl -- gates --verify
# 造一条 run = ["python3","x"] 的假 gate，--verify 必须红
```

### T20 挂点骨架：`links` 与 `reuse`

| 项 | 值 |
| --- | --- |
| 优先级 | P2 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl/src/cmd/{links,reuse}.rs`、`tools/sepctl-core/src/{allowlist.rs}`、`tests/links/allowlist.toml`、`tests/browser/allowlist.toml`（占位与 schema 注释） |

内容要求：两者只做 ① 参数与退出码 ② allowlist 解析与 `expires` 到期校验（这条本轮就要可用，因为 `browser` 也用它）③ 单元测试（含过期条目失败）。真正执行留空返回 `4` 并写明后续任务的挂点。`allowlist.rs` 是 T12 的依赖，所以本条要早做。

验收：

```bash
cargo test  --locked -p sepctl-core allowlist      # 过期/缺 reason/缺 issue 三种失败用例
cargo run --locked -p sepctl -- reuse ; test $? -eq 4
```

---

## 工作包 B：脚本迁移（每条都附等价性验证）

### T03 `check-site` + `i18n`

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl-core/src/{site.rs,i18n.rs}`、`tools/sepctl/src/cmd/{site,i18n}.rs`、`tools/sepctl/tests/{site,i18n}.rs` |

内容要求：`site.rs` 逐条搬 `check-site.py`（见 ARCH §6.1 字段表），`active_match` 改用 `regex` crate 校验（比 Python `re` 更严格，且与 Tera 的 `matching()` 语义一致——这是**行为改进**，需写进 CHANGELOG），F7/F13 两个坏文件用例进单测。`i18n.rs` 搬 `check-i18n.sh`：词典解析（**按行正则的语义必须保留**：只认 `^[A-Za-z0-9_]+ *= *".*"$`，值含 `"`/`\`/换行报错）、键集比对、模板引用抽取（`i18n.<key>`，含 BOM/CRLF 处理）、`zola.toml [extra.sep.i18n.*]` 交叉校验、2 条 warn 改为**显式白名单**（`nav_library`、`nav_zola`），白名单空则 warn 数为 0（PRD P1-06 ③）。

验收：

```bash
cargo run --locked -p sepctl -- check-site sep-site.toml
cargo run --locked -p sepctl -- i18n                 # 输出 "64 个键，模板引用 56 个"，warn 0 条
cargo test  --locked -p sepctl                       # 每子命令 ≥ 3 条用例（正常/边界/失败）
# 等价性：旧脚本与新命令对以下 6 个输入判定一致
#   sep-site.toml / F7 坏文件 / 类型错文件 / 缺文件 / 后缀非 toml / 含 ..
```

### T04 `snapshot` + `lock`

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl-core/src/{snapshot.rs,lock.rs}`、`tools/sepctl/src/cmd/{snapshot,lock}.rs` |

内容要求：`snapshot.rs` 严格照 ARCH §6.7 的 8 个模式 + 4 条归一化 + `CASES`；`lock.rs` 照原 `GROUPS`（12 组）+ `--print` 渲染（注释文字沿用，仅把 `python3 scripts/verify-third-party-lock.py` 改成 `sepctl lock`）；新增 `count` 参与校验。

验收：

```bash
cargo run --locked -p sepctl -- snapshot            # 4 个用例通过，且与现有快照零 diff
cargo run --locked -p sepctl -- lock                # 12 组 ok
# 等价性（ARCH §6.7）：
python3 /tmp/legacy-gate/snapshot.py --update && git diff --exit-code tests/snapshots
cargo run --locked -p sepctl -- snapshot --update && git diff --exit-code tests/snapshots
# 篡改检测：改一个字节 static/js/littlefoot.js → 两版都红且报同一组名 → git checkout 恢复
```

### T05 `audit` 并入 core

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl-core/src/audit.rs`、`tools/sepctl/src/cmd/audit.rs`；**删除** `tools/audit/`（全部） |

内容要求：照 ARCH §1.4，7 类检查原样搬 + 6 条以上 `#[test]`（内联 HTML）。新增 Zola 生成物白名单（`giallo.css`、`giallo-light.css`、`giallo-dark.css`、`pagefind/*`）用于 `--expect-integrity`，注释写明理由与 ARCH §9-3。

验收：

```bash
cargo run --locked -p sepctl -- audit public --expect-integrity   # 31 HTML / 0 错误 / 0 告警
cargo test  --locked -p sepctl-core audit                          # alt 缺失、id 重复、锚点丢目标、h1=0/2、外联资源、缺 integrity
test ! -d tools/audit && echo "旧 crate 已删 ✓"
```

### T06 `fixtures` + `jsonld`

| 项 | 值 |
| --- | --- |
| 优先级 | P0（最大一块） |
| 依赖 | T01、T03（内部调 `site::validate`） |
| 产出文件 | `tools/sepctl-core/src/fixtures/{mod.rs,site.rs}`、`tools/sepctl/src/cmd/{fixtures,jsonld}.rs`、`tools/sepctl/src/proc.rs`（`zola` 调用与超时） |

内容要求：**先照 ARCH §3.1 建 15 个 `CaseSpec`，断言编号写进结构体**，再实现。`make_theme` 用"一次复制 + 硬链接树"，排除 `static/mathjax/`。`--keep` 保留临时目录并打印路径。`fixtures --list-cases` 输出 `id/name/assertion_count`。

验收：

```bash
cargo run --locked -p sepctl -- fixtures --list-cases      # 16 个 case，断言合计 49
cargo run --locked -p sepctl -- fixtures                   # 全绿，≤ 30 s（time 计时）
cargo run --locked -p sepctl -- jsonld
# 等价性四步（ARCH §3.3）：旧 bash 与新命令同时全绿；故意把 theme.toml 的 math 改 true 后两边同红且红的 case 一致
```

### T07 `install-check` + `prune`

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl/src/cmd/{install,prune}.rs`、`tools/sepctl/src/proc.rs`（`git` 调用） |

内容要求：
- `install-check`：`tempdir` 内 `git init` → `git -c protocol.file.allow=always submodule add <本仓本地路径> themes/zola-sep`（见 ARCH §10-8） → 只写 `zola.toml` + 3 篇内容 → **PATH 净化**（剔除 `node`/`npm`/`bun`/`python*`）后 `zola build` → 断言 5 条（`css/tokens.css`、`js/theme.js`、字体文件存在、`has-sidebar`、无 `content/demo` 演示页）+ 用 `config.toml` 文件名再构一次 + `math=false` 时 `public/mathjax` 不存在。
- `prune`：默认 `--dry-run` 打印将删字节数；`--yes` 才删；拒绝在仓库根执行（防止误删主题源）。

验收：

```bash
cargo run --locked -p sepctl -- install-check            # 2 次构建，0 warning
cargo run --locked -p sepctl -- prune --target /tmp/x --mathjax      # dry-run，仅打印
cargo run --locked -p sepctl -- prune --target . --mathjax --yes ; test $? -eq 1   # 必须在仓库根被拒
```

---

## 工作包 C：浏览器子系统

### T10 静态服务器 + 浏览器启动 + preflight

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T01、T20（allowlist 解析） |
| 产出文件 | `tools/sepctl-browser/src/{lib.rs,server.rs,launch.rs}`、`tools/sepctl-core/src/mime.rs`、`tools/sepctl/src/cmd/browser.rs`（`--preflight`、`--build`、`--port`、`--chrome-path`） |

内容要求：ARCH §4.1、§4.2 全部落地。`--build` 必须按 §9-6 用 `http://127.0.0.1:<port>/` 重建产物（**这是本任务最容易做错的一步**）。`--preflight` 输出 JSON 并按可用性返回 0/3。服务器把未命中 MIME 的路径记入 `mime_fallbacks`。

验收：

```bash
cargo run --locked -p sepctl --features browser -- browser --preflight --format json
cargo run --locked -p sepctl --features browser -- browser --build --only / --viewport 375x667 --theme dark --format json
# 服务正确性：起服务后手工核对（脚本化进单测）
curl -sI http://127.0.0.1:8899/fonts/sourcesanspro/sourcesanspro-400-latin.woff2 | grep -i 'content-type: font/woff2'
curl -sI -H 'Range: bytes=0-99' http://127.0.0.1:8899/css/tokens.css | grep -i '206'
curl -sI http://127.0.0.1:8899/nope.js | grep -i '404'
curl -sI http://127.0.0.1:8899/../../etc/passwd | grep -i '400'
```

### T11 事件采集 + 就绪判定 + 导航矩阵

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T10 |
| 产出文件 | `tools/sepctl-browser/src/{collect.rs,ready.rs,matrix.rs}`、页面枚举（`public/**/*.html` → 路由，**不许硬编码清单**） |

内容要求：ARCH §4.3、§4.4 全部落地，含 `Log.enable`（CSP 只在 Log 域）、`ERR_ABORTED` 两遍后处理、L3 的 7 条 `waitFor`。并发 6，`fail-fast` 关闭。页面枚举要把 `public/index.html` → `/`、`public/demo/entry/index.html` → `/demo/entry/`、`public/404.html` → `/404.html`。

验收：

```bash
cargo run --locked -p sepctl --features browser -- browser --build --format json --out reports/browser-local.json
# 断言：report.environment.chrome_version 非空；summary.loads == 372；pages 数量 == 372
# 断言：某页 network.aborted_ignored 与 aborted_never_succeeded 的规则在小样本（--only /demo/math/）上验证
```

### T12 axe 注入 + allowlist + 报告

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T11 |
| 产出文件 | `tools/sepctl-browser/src/{axe.rs,report.rs}`、`tests/vendor/axe-core/axe.min.js`、`THIRD-PARTY.lock`（新增 `[axe-core]` 组）、`REUSE.toml`（MPL-2.0 标注）、`NOTICE` |

内容要求：vendored axe（先复算哈希，ARCH §10-5），`addScriptToEvaluateOnNewDocument` 注入，`runOnly` 六标签，48 次抽样，归一化去重，`reports/*.json` / `.summary.md` / `.junit.xml` 三份。

验收：

```bash
sha256sum tests/vendor/axe-core/axe.min.js          # 与 ARCH 记录的 2934899... 一致
cargo run --locked -p sepctl -- lock                # 13 组全 ok（新增 axe-core）
cargo run --locked -p sepctl --features browser -- browser --build --axe-sample 8 --format json
ls reports/browser-local.json reports/browser-local.summary.md reports/browser-local.junit.xml
```

### T13 性能采集 + 视口/主题矩阵 + 失败注入自测

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T12 |
| 产出文件 | `tools/sepctl-browser/src/{perf.rs,matrix.rs}`（扩展）、`tests/browser/fixtures/*.html`（5 个故意违规页） |

内容要求：ARCH §4.6、§4.7、§4.9。性能串行；CLS 用"稳定窗口"而非固定 5 s；五个 fixture 的负向测试（命令返回 1 为通过）。

验收：

```bash
cargo run --locked -p sepctl --features browser -- browser --target fixture --fixture-dir tests/browser/fixtures --fail-on serious --format json ; test $? -eq 1
cargo run --locked -p sepctl --features browser -- browser --build --perf-sample 5 --format json
# 断言：summary.perf 有 10 条（5 页 × 2 视口）；lcp/cls/tbt 均非 null
# 断言：csp-violation.html 的 log_entries.source == "security" 且 console 数组为空
```

---

## 工作包 D：主题侧修正

### T08 `theme-contract` + `theme.toml` 修正（P0-05）

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T03 |
| 产出文件 | `tools/sepctl-core/src/theme_contract.rs`、`tools/sepctl/src/cmd/theme.rs`、`templates/partials/sep-defaults.html`（新增）、`theme.toml`、`templates/base.html`、`templates/base-bare.html`、`templates/partials/{head-assets,head,sidebar,csp}.html`、`templates/page.html`、`README.md`（配置表） |

内容要求：ARCH §6.2、§6.6 全部落地 —— 删 `toc_file`；声明 `catalog_switch`/`footer_meta`；`math`/`pagefind` 默认值与模板对齐；`breadcrumbs` **实现**（数据取 `page.ancestors`，新增 DOM 与 i18n 键 `breadcrumbs`）；14 处 `default(value=…)`/`fallback=` 收敛到 `sep-defaults.html`；`theme-contract` 六类规则 + 单测。

验收：

```bash
cargo run --locked -p sepctl -- theme-contract          # E01–E08 全 0
rg -n 'toc_file' --glob '!docs/**' .                     # 0 命中
rg -n 'catalog_switch|footer_meta' theme.toml README.md  # 两处都有
cargo run --locked -p sepctl -- i18n                    # 新增 breadcrumbs 键后仍 0 错误
cargo run --locked -p sepctl -- fixtures                # F8/my math 用例仍绿，新增 math/pagefind 默认值夹具
cargo run --locked -p sepctl -- snapshot --update && git diff --stat tests/snapshots   # 预期变化，人工复核
```

### T09 `metrics` + `budgets`（P1-12）与清单生成（P1-02 挂钩）

| 项 | 值 |
| --- | --- |
| 优先级 | P1 |
| 依赖 | T01 |
| 产出文件 | `tools/sepctl-core/src/{metrics.rs,budget.rs}`、`tools/sepctl/src/cmd/{metrics,budgets}.rs`、`budgets.toml`、`docs/2026-12-12-audit/reports/budgets.md`（生成物进 `.gitignore`） |

内容要求：ARCH §6.4 的六项 + `--manifest`（posix 路径排序、排除 `pagefind/**` 与 `sitemap.xml`）。`critical_css_gzip_kb` 的计算前提是 T15 已拆分 `fonts.css`，所以本条**先按现状实现并允许该项阈值临时为 `null`**，T15 完成后回填。

验收：

```bash
cargo run --locked -p sepctl -- metrics --format json | head -c 400
cargo run --locked -p sepctl -- budgets --budgets budgets.toml
# 负向：把 js_gzip_kb 改成 1 → 必须退出 1
cargo run --locked -p sepctl -- metrics --manifest reports/manifest-linux.json
```

### T14 语法高亮（P1-11，D5）

| 项 | 值 |
| --- | --- |
| 优先级 | P1 |
| 依赖 | T01 |
| 产出文件 | `zola.toml`（`[markdown.highlighting]`）、`templates/partials/head-assets.html`、`static/css/components.css`、`tools/sepctl-core/src/audit.rs`（giallo 白名单，若 T05 未做则本条补） |

内容要求（ARCH 已核实的 Zola 语义）：

1. `style = "class"` + `light_theme`/`dark_theme`（选 `github-light`/`github-dark`，与现有配色对比度均可过 axe）。
2. `error_on_missing_language = true`。
3. Zola 会把 `giallo-light.css`/`giallo-dark.css` 生成到**输出根**。必须：① 用 `<link>` 带 `media="(prefers-color-scheme: …)"` 引入（不作 `@import`，减少请求链）；② **站点主题切换是 `data-theme` 属性驱动，与 `prefers-color-scheme` 无关**——所以 `theme.js`/`theme-init.js` 必须在切换时同步调整这两个 `<link>` 的 `media`（或 `disabled`），否则"系统浅色 + 用户选深色"会出现浅色代码块贴在深色页面里。③ `giallo-l`/`giallo-ln` 的最小样式必须补进 `components.css`（官方文档给的 4 条规则）。
4. `audit` 的 `--expect-integrity` 对 giallo 文件开例外（ARCH §9-3）。

验收：

```bash
zola build && grep -c 'giallo-light.css\|giallo-dark.css' public/demo/code/index.html   # 2
grep -o 'class="z-[0-9]*"' public/demo/code/index.html | head -3                        # 有 token 类
ls public/giallo-light.css public/giallo-dark.css
cargo run --locked -p sepctl -- audit public --expect-integrity    # 仍 0 错误
# 浏览器：暗色主题下代码块对比度
cargo run --locked -p sepctl --features browser -- browser --build --only /demo/code/ --theme dark --no-js=false --format json   # axe critical/serious = 0
```

### T15 `fonts.css` 关键路径拆分（P1-08/D6）+ a11y 补全（P1-09）

| 项 | 值 |
| --- | --- |
| 优先级 | P1 |
| 依赖 | T01（与 T14 并行；两者都动 `head-assets.html`，需约定先后：**T14 先合，T15 后合**，减少冲突） |
| 产出文件 | `static/css/fonts-latin.css`（6 条 `@font-face`）、`static/css/fonts-cjk.css`（108 条）、`static/js/theme.js`、`templates/partials/head-assets.html`、`static/css/a11y.css`、`templates/partials/search.html`、`static/sep-i18n/{zh,en}.toml`、`README.md` |

内容要求：
1. `fonts.css` 按 family 拆成 `fonts-latin.css`（Source Sans Pro 6 条，进关键路径）与 `fonts-cjk.css`（LXGW 108 条）。**`unicode-range` 与 `url("../fonts/…")` 相对路径一字不动**（源文件由 `cn-font-split` 生成，文件头注明"勿手改"）。CJK 由 `theme.js` 动态插入 `<link rel=stylesheet>`（module 脚本不阻塞渲染；不用内联 `onload`，CSP 下不可用）。无 JS 时退化为系统字体，正文可读——写进 README。
2. `a11y.css` 从 13 行扩到覆盖：`:focus-visible` 统一轮廓、`forced-colors: active` 下选中态/表格/代码块/脚注引用、`prefers-contrast: more` 边框强化。
3. `search.html` 的 `aria-label="Loading"` → `i18n.search_loading`（zh/en 两词典都加键）。

验收：

```bash
grep -c '@font-face' static/css/fonts-latin.css   # 6
grep -c '@font-face' static/css/fonts-cjk.css     # 108
! test -f static/css/fonts.css && echo "旧文件已删（或保留为空壳并说明）"
grep -c 'Loading' templates/partials/search.html  # 0（用 rg 'aria-label="Loading"' → 0）
cargo run --locked -p sepctl -- i18n && cargo run --locked -p sepctl -- budgets
# 关键路径 CSS gzip ≤ 25 KB（budgets 回填该项阈值后判定）
# 无 JS 可读性
cargo run --locked -p sepctl --features browser -- browser --build --no-js --format json
```

---

## 工作包 E：收口

### T16 CI 三腿对齐 + Windows preflight + canary 迁移 + 时长压测

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T02、T03、T06、T09、T13、T14、T15 |
| 产出文件 | `.github/workflows/{ci.yml,pages.yml,compat.yml}`、`gates.yml`（收尾）、`tests/vendor/chrome/cft.lock.toml`、CfT 下载与缓存步骤 |

内容要求：ARCH §5.2–§5.6。`pages.yml` 去掉 `fixtures`/`install-check`；`ci.yml` 三腿（linux 全、windows 除 browser、canary 移出）；新增 `manifest-compare` job；`compat.yml` 持 `issues: write`；`SOURCE_DATE_EPOCH` 在 plan 步骤写入 `$GITHUB_ENV`；所有新 action SHA 钉版（`rust-cache@d1527c8f…`、`upload-artifact@cf430e03…`，其余从官方 tag 取，**不许写 `@v4`**）。

验收：

```bash
rg -n -e 'python3' -e 'bash scripts' .github/workflows   # 0 命中
rg -n 'continue-on-error' .github/workflows              # 0 命中（canary 不再静默）
rg -n 'uses: [^#]+@v[0-9]' .github/workflows             # 0 命中（全部 SHA 钉版）
# CI 实跑：linux ≤ 8 min、windows ≤ 8 min、全 workflow ≤ 15 min；记录到 PR 描述
# manifest-compare 必须能红：故意让 windows 腿产物多一个字节的测试（临时改一个 static 文件后两端不一致）验证
```

### T17 文档同步 + 版本 2.0.0 材料

| 项 | 值 |
| --- | --- |
| 优先级 | P1 |
| 依赖 | T16 |
| 产出文件 | `README.md`、`CONTRIBUTING.md`、`SECURITY.md`、`CHANGELOG.md`、`MIGRATION-3.0.md`（新增）、`COMPATIBILITY.md`（新增）、`CITATION.cff`、`.github/CODEOWNERS`、`docs/2026-12-12-audit` 两份旧审计文档的文首提示 |

内容要求：
1. 全部命令换成 `cargo run --locked -p sepctl -- <子命令>`；README 的"开发"段命令集与 `gates.toml` **集合相等**（`sepctl docs --check-commands` 打开并全绿）。
2. 删除 6 处 `specs/079`、1 处 `metrics.py`、3 处壳仓 `tests/quality` 的失效引用；`CODEOWNERS` 增 `templates/`、`static/`、`content/`，删 `vercel.json`。
3. `README` 新增「零 Node 边界」一节：`cargo`/`zola`/`pagefind`/`git` 之外的唯一例外是 GitHub 官方 action 内部 node（D9）；另写明"无 JS 时 CJK 字体回退系统字体"、"外链图片需自行放宽 `img-src`"、"不需要数学就 `sepctl prune --mathjax`"。
4. `MIGRATION-3.0.md`：破坏性变更清单（删 `toc_file`、`math`/`pagefind` 默认值语义、`outline_level` 降为别名、**删除 `scripts/`**）+ 旧命令 → 新子命令映射表 + F4c 类边界行为说明。
5. `COMPATIBILITY.md`：`0.23.6` 支持 / `<0.23.6` 不支持（Tera2）/ `>0.23.6` 追踪中 + `last_checked` 字段（`sepctl theme-contract` 校验其与 `theme.toml` 的 `min_version` 一致）。
6. `CITATION.cff` 版本改 `2.0.0`；`sepctl version-check` 校验三处一致。

验收：

```bash
cargo run --locked -p sepctl -- docs --check-commands
cargo run --locked -p sepctl -- version-check
rg -n -e 'specs/079' -e 'metrics\.py' -e 'tests/quality' -e 'vercel\.json' . --glob '!docs/**' --glob '!CHANGELOG.md'
```

### T18 主站去 Bun 改造方案文档（只写文档，不实施）

| 项 | 值 |
| --- | --- |
| 优先级 | P2 |
| 依赖 | T01（可早做，不阻塞） |
| 产出文件 | `docs/2026-12-12-audit/PLAN-debun-taophilosophy.md`（新增，**只写这一个文件**） |

内容要求（按已核实的现状写，不要臆测）：

| 现物 | 位置 | 替代 |
| --- | --- | --- |
| `bun run check` → `python3 themes/zola-sep/scripts/check-site.py` | 主站 `package.json` | `cargo run --manifest-path themes/zola-sep/tools/sepctl/Cargo.toml -- check-site sep-site.toml`（**并说明：本仓删 `scripts/` 后这条会立刻失效，属第一优先动作**） |
| `tools/linkcheck.py` | 主站 | `sepctl links`（本轮挂点，需 `--features net`） |
| `tools/metrics.py` | 主站 | `sepctl metrics` / `budgets` |
| `tools/eager_first_image.py` | 主站 | `sepctl content-lint --eager-first-image`（P2-06 挂点；本轮无实现，文档标注） |
| `tools/poll-upstream.sh` | 主站 | `sepctl poll-upstream`（或并入 `compat.yml` 的 cron；文档标注为待定） |
| `tests/quality/*`（Playwright + `@axe-core/playwright`） | 主站 | `sepctl browser --target reading`（D7 的顺序：先对照跑通，再下线） |
| `bun install` / `bun.lock` / `setup-bun` | 主站 + `deploy.yml`/`quality.yml` | 全部删除；`deploy.yml` 只留 zola + cargo + pagefind |

另需写明：迁移顺序、回滚点、"对照跑通"的判定口径（同一批页面在 Playwright 与 `sepctl browser` 下的 console/axe 结论一致）、预估工作量、风险（`gitbook2zola.ts` 内容转换器若仍在用，则 Bun 短期无法整体移除——文档必须先去读主站 `deploy.yml` 确认，**不许猜**）。

验收：

```bash
test -f docs/2026-12-12-audit/PLAN-debun-taophilosophy.md
rg -n 'cargo run|sepctl|plan|回滚' docs/2026-12-12-audit/PLAN-debun-taophilosophy.md | wc -l   # 非空结构
# 文档中列出的每个主站现状路径都必须真实存在（人工核对一次）
```

### T19 清理与终局

| 项 | 值 |
| --- | --- |
| 优先级 | P0 |
| 依赖 | T07、T17、T08（及所有前序） |
| 产出文件 | 删除 `scripts/`（6 个文件）；`tools/gates.toml` 新增 meta gate；`.gitignore` 收尾；`tools/Cargo.lock` 提交；`REUSE.toml`/`NOTICE` 增 axe-core |

内容要求：
1. 删除 `scripts/` 整个目录。
2. 新增门禁 `id = "no-legacy-scripts"`，run 为 `["cargo","run","--locked","-p","sepctl","--","docs","--check-no-legacy"]`：断言 `git ls-files '*.py' '*.sh'` 为空、`.github/workflows` 无 `python3`/`bash scripts`、`tools/` 下只有 Rust 源。
3. 清理 `tools/audit/target/`（磁盘）与任何残留 `target/`。
4. 版本 2.0.0 三处对齐（CHANGELOG/CITATION/tag），并把"删除 `scripts/`"写进破坏性变更。

验收：

```bash
git ls-files '*.py' '*.sh' | wc -l          # 0
rg -n -e 'python3' -e 'bash scripts' .github/workflows | wc -l    # 0
cargo run --locked -p sepctl -- docs --check-no-legacy
cargo run --locked -p sepctl -- gates --verify
# 终局全绿：本地完整跑一遍 gates.toml 的全部 14 条 gate
cargo run --locked -p sepctl -- gates --leg linux --format json | wc -c
```

---

## 全局 DoD（20 条全绿才可交付）

| # | 判据 | 命令 |
| --- | --- | --- |
| 1 | 仓库零 Python / 零 Bash 门禁 | `git ls-files '*.py' '*.sh'` 为空 |
| 2 | 工作流零 Python / 零 Bash 调用 | `rg -n -e python3 -e 'bash scripts' .github/workflows` 为 0 |
| 3 | 单一 CLI ≥ 18 子命令，每子命令 ≥ 3 条测试 | `cargo run -p sepctl -- --help` & `cargo test -p sepctl -p sepctl-core` |
| 4 | 默认构建不含浏览器依赖 | `cargo tree -p sepctl \| grep -E 'chromiumoxide\|tokio\|reqwest'` 为空 |
| 5 | 三腿跑同一份清单 | `sepctl gates --diff-legs` 差异 == `{browser}` |
| 6 | 浏览器：31 页 × 6 视口 × 2 主题 = 372 次加载，0 error/warning/assert | `browser --target local --build --format json` |
| 7 | axe：critical = 0、serious = 0、moderate ≤ 5 且全登记 | 同上（`--axe-sample`） |
| 8 | 失败注入自测能红 | `browser --target fixture --fail-on serious` 返回 1 |
| 9 | 结构断言：每页 1 个 h1 / 1 个 main / nav 标签互异 / 无标题跳级 | 报告 `dom` 段 |
| 10 | 布局：无横向溢出（`html` 与 `body` 都测） | 报告 `layout` 段 |
| 11 | 交互：搜索开→输→有结果→Esc→焦点归位；窄屏侧栏开→关；TOC 点击跳转 | 报告 `interaction` 段 |
| 12 | 无 JS：正文/目录/脚注/代码块文本可获取 | `browser --no-js` |
| 13 | 预算全绿（含 `critical_css_gzip_kb ≤ 25`） | `sepctl budgets` |
| 14 | 主题契约 0 差异，且 README 键集 == `theme.toml` 键集 | `sepctl theme-contract` |
| 15 | 安装侧两次构建（`zola.toml` / `config.toml`）0 warning | `sepctl install-check` |
| 16 | 第三方锁 13 组（新增 axe-core）全 ok | `sepctl lock` |
| 17 | 跨平台清单差异为空 | `manifest-compare` job |
| 18 | 单 leg ≤ 8 min、全 workflow ≤ 15 min | CI 记录 |
| 19 | 文档命令集 == 门禁清单 | `sepctl docs --check-commands` |
| 20 | 版本三处一致 2.0.0 | `sepctl version-check` |

## 需要主理人/用户确认的事项（挡住 T08、T16、T19 的细节）

| # | 事项 | 影响任务 | 建议 |
| --- | --- | --- | --- |
| 1 | ARCH §9-2：模板侧默认值保留为单点副本（而非 PRD 说的"删掉"） | T08 | 采纳 ARCH |
| 2 | ARCH §9-4：PRD P1-08 的 CSS/JS 拼接作废，按 D6 只拆 `fonts.css` | T15 | 采纳 ARCH |
| 3 | ARCH §9-1：CfT 用 CI 下载 + 钉 sha256，不用 `chromiumoxide_fetcher` | T16 | 采纳 ARCH |
| 4 | ARCH §9-9：`breadcrumbs` 本轮**实现**（新增 DOM 与 i18n 键），会改变产物结构 | T08、T17 | 采纳；若只想删死键，则 `theme.toml` 删 `breadcrumbs` 并把"实现面包屑"降为 P2 |
| 5 | ARCH §9-8：删 `scripts/` 会破坏主站 `bun run check`，本轮无法修（D3） | T18、T19 | 采纳；在 2.0.0 的破坏性变更里写明 |
| 6 | ARCH §9-10：`check-site` 的 `analytics.service` 改为大小写不敏感（原 Python 严格小写，与主题文档、模板、夹具三处不一致） | T03 | 采纳；记入 CHANGELOG 2.0.0 的"放宽"段 |
