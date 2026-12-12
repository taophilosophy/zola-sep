# ARCH：Rust 门禁工具链、浏览器测试与 CI 重架构

| 项 | 值 |
| --- | --- |
| 文档编号 | ARCH-2026-12-12-01 |
| 上游输入 | `PRD-full-audit-remediation.md`（PRD-2026-12-12-01）§4.1 P0-01…P0-06、§4.2 的 P1-04/P1-09/P1-11/P1-12、§5、§7.3；主理人实测的仓库事实；用户已批准决策 D1–D11 |
| 撰写 | 高见远（架构师） |
| 日期 | 2026-12-12 |
| 交付物 | 本文件（系统设计）+ `TASKS.md`（任务分解） |
| 边界 | 只出设计与任务分解；不写业务代码，不改任何源码与配置 |

---

## 0. 事实核实表

标「已核实」的条目在撰写当日联网确认；标「待核实」的不猜，交给工程师实现时用命令确认。核实时点：**2026-12-12**。

| 项 | 结论 | 来源 | 状态 |
| --- | --- | --- | --- |
| Rust 工具链 | `cargo 1.100.1` / `rustc 1.100.1`（2026-11-25） | 本机 | 已核实 |
| Zola | 0.23.6，`zola build` 523–747 ms | 本机 | 已核实 |
| `chromiumoxide` | **0.9.1** 为当前最新稳定版；`rust-version = "1.85"`、`edition = "2024"`；`tokio` 为**非可选**依赖（`rt`/`rt-multi-thread`/`time`/`fs`/`macros`/`process`）；`reqwest 0.13` 也是**非可选**依赖（`default-features = false`，不带 TLS）；Windows 下带 `windows-registry` 依赖（即库内已有注册表探测） | docs.rs `chromeoxide/0.9.1/source/Cargo.toml.orig` 与 features 页 | 已核实 |
| `chromiumoxide` 特性 | `default = ["bytes"]`；`fetcher = ["chromiumoxide_fetcher"]`；`rustls` / `native-tls` / `zip0` / `zip8` 只作用于 fetcher；官方 fetcher 示例要求 `["fetcher","zip8","rustls"]` | 同上 | 已核实 |
| `chromiumoxide_fetcher` 是否校验下载物哈希 | 文档未说明 | docs.rs | **待核实**（见 §9-1） |
| `tiny_http` | 0.12.0 | crates.io API | 已核实 |
| `axum` | 0.8.9 | crates.io API | 已核实 |
| `axe-core` | **4.14.1**（与主站仓 `@axe-core/playwright` 的 4.14.1 同版）；`axe.min.js` 实体 **653,780 字节**，`sha256 = 29348999450cdf2849a8e70b7912fc2da85a849da39c0d0d5394f51d4a9ed95c`（jsDelivr 分发，等价 npm tgz 内容；落地前须用 npm tarball 复算一次） | registry.npmjs.org + jsDelivr | 已核实 |
| `Swatinem/rust-cache` | **v2.9.3**（2026-10-20 发布），commit `d1527c8f67ef9af357290475d4af4b0fab8f12e0` | GitHub tags API | 已核实 |
| `actions/upload-artifact` | **v7.0.2**，commit `cf430e030ddbb5b0abf93d22962f4752f3646cd9` | GitHub tags API | 已核实 |
| 仓内已钉版 action | `actions/checkout` v7 `3d3c42e5…`、`taiki-e/install-action` v2.90.17 `9f78f439…`、`dtolnay/rust-toolchain` stable `39008827…`、`actions/configure-pages` v6.0.0、`actions/upload-pages-artifact` v5、`actions/deploy-pages` v5 | `.github/workflows/*.yml` | 已核实 |
| Chrome for Testing | Stable **159.0.8154.59**（revision 1739869），`last-known-good-versions-with-downloads.json` 时间戳 2026-12-11T21:14Z；提供 `linux64` / `win64` / `mac-arm64` 等 zip | googlechromelabs 官方 JSON | 已核实 |
| Zola 语法高亮语义 | `[markdown.highlighting]` 的 `style` 默认 `inline`；**双主题下 `style="class"` 会把 CSS 生成到输出目录根：`giallo-light.css`、`giallo-dark.css`**；单主题为 `giallo.css`；双主题 CSS 需自行用 `media="(prefers-color-scheme:…)"` 或 `@import` 接入；`add_color_scheme` 默认 true；`data_attr_position` 默认 `code` | getzola 官方 Configuration + Syntax Highlighting 页 | 已核实 |
| 主阅读站仓 | `C:/Users/ykla/Documents/taophilosophy.github.io` 存在；Bun 1.4.4，`devDependencies` 为 `@axe-core/playwright 4.14.1`、`@playwright/test 1.65.2`、`pagefind 1.6.0`；`tools/` 下另有 `linkcheck.py`、`metrics.py`、`eager_first_image.py`、`poll-upstream.sh`；`builder/` 已是 Rust | 本机实读 | 已核实 |
| 主站对本仓脚本的依赖 | 主站 `package.json` 的 `check` 直接调用 `themes/zola-sep/scripts/check-site.py` | 本机实读 | 已核实（影响见 §9-8） |
| `.gitattributes` | `* text=auto eol=lf` | 本机 | 已核实 |
| 现有门禁规模 | `scripts/` 3 个 Python（187/107/195 行）+ 3 个 Bash（113/554/52 行）；`tools/audit` 单文件 364 行、零 `#[test]` | 本机 | 已核实 |
| `fonts.css` 结构 | 143,104 B / 114 条 `@font-face`：LXGW WenKai GB 54 条、WenKai Mono GB 54 条、Source Sans Pro **6** 条 | 本机 | 已核实 |

---

## 1. 工作区拓扑

### 1.1 结论

**一个 Cargo workspace（`tools/`），三个 crate，浏览器能力由 crate 边界隔离，不用 cargo feature 隔离。** 但 `sepctl` 通过 **可选依赖 + feature `browser`** 引入浏览器 crate，保证默认构建不含 `chromiumoxide`/`tokio`/`reqwest`。

理由如下（对比见 1.2）：crate 边界给出编译期隔离与更清晰的测试边界；feature 只用来决定"`sepctl` 这个 bin 是否链接浏览器 crate"，而不是把浏览器代码塞进同一个 crate 用 `cfg` 切开。

```
                    ┌───────────────────────────────┐
                    │  sepctl-core（lib，默认编译）  │
                    │  TOML/HTML/哈希/正则/预算计算  │
                    │  纯逻辑：不碰网络、不碰浏览器   │
                    │  可被 cargo test 全覆盖         │
                    └───────────┬───────────────────┘
                        ▲       │       ▲
         ┌──────────────┘       │       └──────────────┐
         │                      ▼                      │
┌────────┴─────────┐   ┌──────────────────┐   ┌────────┴──────────┐
│ sepctl（bin）     │   │  （无第三方）      │   │ sepctl-browser    │
│ clap 子命令编排    │   │                  │   │ chromiumoxide     │
│ 文件/进程/临时目录 │   │                  │   │ tokio / reqwest   │
└────────┬─────────┘   └──────────────────┘   │ tiny_http / axe   │
         │  optional dep（feature = browser） │ 事件采集/报告      │
         └──────────────────────────────────► └───────────────────┘
```

### 1.2 crate 边界 vs feature 边界的取舍

| 方案 | 默认构建是否引入 chromiumoxide | `cargo test` 覆盖面 | 单 CLI（D1） | 编译期隔离 | 结论 |
| --- | --- | --- | --- | --- | --- |
| 单 crate + `#[cfg(feature)]` 全切 | 否 | 单元测试与浏览器测试挤在同一 crate，`--all-features` 才能全跑 | 是 | 弱（一份 Cargo.toml，依赖列表很长） | 否 |
| 双 crate，`sepctl` 不依赖浏览器 crate，另设 bin | 否 | 清晰 | **否**（两个 bin） | 强 | 否 |
| **三 crate + `sepctl` 可选依赖浏览器 crate** | **否** | 清晰 | **是**（只有一个 bin） | **强** | **采纳** |

硬要求验证：不 feature 时 `cargo tree -p sepctl | grep -E 'chromiumoxide|tokio|reqwest|tiny_http'` **必须为空**，该断言进 T01 验收。

### 1.3 文件清单

```
tools/
├── Cargo.toml                 # [workspace] members = ["sepctl-core","sepctl","sepctl-browser"]
├── Cargo.lock                 # 单一锁文件（迁移后删除 tools/audit/Cargo.lock）
├── rust-toolchain.toml        # channel = "1.85"（下限，跟随 rust-version；CI 用 stable）
├── gates.toml                 # 门禁清单单一真源（§5.1）
├── sepctl-core/
│   ├── Cargo.toml             # clap 不在此层；依赖 serde/toml/serde_json/sha2/regex/walkdir/scraper/url/anyhow/thiserror
│   ├── src/lib.rs
│   ├── src/exit.rs            # 退出码常量与 Error → ExitCode 映射
│   ├── src/format.rs          # Human/Json 双输出与 Findings 渲染
│   ├── src/report.rs          # 通用报告结构与 Markdown/JUnit 渲染
│   ├── src/site.rs            # sep-site.toml 契约校验（原 check-site.py）
│   ├── src/i18n.rs            # 词典解析、模板引用抽取、键集比对（原 check-i18n.sh）
│   ├── src/snapshot.rs        # 片段抽取 + 归一化（原 snapshot.py）
│   ├── src/lock.rs            # THIRD-PARTY.lock 分组聚合哈希（原 verify-third-party-lock.py）
│   ├── src/audit.rs           # 产物审计（原 tools/audit/src/main.rs）
│   ├── src/theme_contract.rs  # 模板 ←→ theme.toml 键集与默认值比对
│   ├── src/metrics.rs         # public/ 体积/gzip/请求数/字体字节计算
│   ├── src/budget.rs          # budgets.toml 求值与超限判定
│   ├── src/fixtures/          # 夹具站点文本生成器 + 断言（15 个用例，纯字符串与纯函数）
│   │   ├── mod.rs             #   CaseSpec 描述表（与 §3 行为清单一一对应）
│   │   └── site.rs            #   zola.toml / sep-site.toml / content 生成
│   ├── src/mime.rs            # 扩展名 → Content-Type 表（静态服务器与断言共用）
│   ├── src/allowlist.rs       # 三份 allowlist 的解析与到期校验
│   └── src/version.rs         # CHANGELOG/CITATION/tag 三处版本一致性
├── sepctl/
│   ├── Cargo.toml             # clap(derive) + sepctl-core；optional: sepctl-browser/tokio
│   ├── src/main.rs            # clap 定义、--format、子命令分发
│   ├── src/cmd/mod.rs
│   ├── src/cmd/{site,i18n,snapshot,lock,audit,theme,metrics,budgets,fixtures,jsonld,install,prune,docs,gates,version,links,reuse,browser}.rs
│   ├── src/cmd/browser.rs     # feature 关时返回 EXIT_UNSUPPORTED 并给出确切命令
│   └── src/proc.rs            # zola/git/pagefind 子进程调用、超时、PATH 净化
└── sepctl-browser/
    ├── Cargo.toml             # chromiumoxide 0.9.1(默认特性) + tokio + tiny_http + sepctl-core
    ├── src/lib.rs
    ├── src/launch.rs          # 浏览器启动、user-data-dir 生命周期、Chrome 探测
    ├── src/server.rs          # tiny_http 静态服务器（MIME/Range/目录索引）
    ├── src/collect.rs         # 四个 CDP 域的事件订阅与归一化
    ├── src/ready.rs           # 就绪判定状态机
    ├── src/axe.rs             # axe 注入、runOnly、结果归一化
    ├── src/perf.rs            # LCP/CLS/TBT 注入脚本与读取
    ├── src/report.rs          # BrowserReport / JUnit / summary.md
    └── src/matrix.rs          # 页面 × 视口 × 主题 的组合生成与并发调度
```

同步新增/改动（非 `tools/`）：

```
tests/vendor/axe-core/axe.min.js      # vendored（653,780 B），sha256 入 THIRD-PARTY.lock
tests/vendor/chrome/cft.lock.toml     # Chrome for Testing 版本 + 每平台 sha256（不进产物，故不入 THIRD-PARTY.lock）
tests/browser/allowlist.toml          # console/网络/axe 已知例外
tests/browser/fixtures/               # 失败注入用的故意违规页
tests/links/allowlist.toml            # 外链 flaky 例外
budgets.toml                          # 性能与时长预算
templates/partials/sep-defaults.html  # 模板侧默认值单点（§6.2）
.github/workflows/gates.yml           # workflow_call 可复用门禁
.github/workflows/ci.yml              # 重写：三腿复用 gates.yml
.github/workflows/pages.yml           # 重写：只剩 cargo
.github/workflows/compat.yml          # canary + 外链周任务（新增）
```

删除：`scripts/`（全 6 个文件）、`tools/audit/`（整个目录，含 `Cargo.lock`、`README.md`）、`tools/audit/target/`（应已 ignore，需从磁盘清掉）。

### 1.4 `tools/audit` 的去向

**删除该 crate，逻辑并入 `sepctl-core::audit`（lib），由 `sepctl audit` 子命令调用。不保留独立 lib crate。**

- 迁移要点：现有 364 行里的 `Options`/`Reports`/`classify`/`local_exists`/`allowed_external` 全部下沉为纯函数，签名改为显式入参（`base: &Url`、`site_dir: &Path`），去掉 `parse_args` 与 `read_base_url`（`clap` 与 `core::site` 接管）。
- 理由：`audit` 需要被两处复用（门禁子命令 + 浏览器套件里的 HTML 结构断言 §5.2「每页 1 个 h1 / 1 个 main」）；保留独立 crate 会多出第三份 `Cargo.lock` 与独立的 lint/测试面。
- 行为保全：现有 5 类告警（外联资源、本地资源存在性、img alt、h1 计数、id 重复、锚点可达、`--expect-integrity`）+ 404 豁免规则原样保留；新增 `#[test]` 覆盖每类，用内联 HTML 字符串作输入。
- **必须新增一处例外**：语法高亮开启后，Zola 会在输出根生成 `giallo-light.css` / `giallo-dark.css`，这两个文件不在 `static/` 里，`get_hash` 摸不到，模板无法给它们 `integrity`。因此 `--expect-integrity` 需要一份内置的"Zola 生成物"白名单（`giallo.css`、`giallo-light.css`、`giallo-dark.css`、`pagefind/*`），白名单以常量形式写死并附注释，而不是外部配置（防止被顺手放宽到别处）。见 §9-3。

### 1.5 编译预算

| 场景 | 预估 | 说明 |
| --- | --- | --- |
| `cargo build -p sepctl`（冷，不含 browser） | 45–70 s | `scraper`(html5ever) + `regex` + `toml` + `clap` 是主要成本 |
| `cargo build -p sepctl --features browser`（冷） | 110–170 s | 追加 `chromiumoxide_cdp` 的 ~60K 行生成代码、`tokio`、`reqwest 0.13`(含 rustls)、`tiny_http` |
| 上述两者热缓存（rust-cache 命中） | 5–20 s | 见 §5.3 缓存键 |
| `cargo test -p sepctl-core` | 8–15 s | 纯逻辑，无网络 |

结论：文本门禁腿**不要**带 browser feature，否则每次 PR 都吃 110 s 以上的冷编译。

---

## 2. 子命令契约表

### 2.1 全局约定

| 项 | 约定 |
| --- | --- |
| 二进制 | `sepctl`（唯一）。CI 与文档一律 `cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- <子命令>`；`--locked` 必带。**`--manifest-path` 不可省**：workspace 根在 `tools/`，省略后从仓库根跑会找不到包（本文与 `TASKS.md` 的示例为省版面常缩写为 `-p sepctl`，落到 `gates.toml`、README、CI 时必须写全） |
| 输出格式 | 全局 `--format=human|json`（默认 `human`）。`json` 时 stdout **只有**一个 JSON 对象，所有诊断进 stderr |
| 退出码 | `0` 通过；`1` 门禁失败（有 Findings）；`2` 用法/参数错误；`3` 显式跳过（环境缺失且已落盘原因）；`4` 内部错误（IO/解析/子进程异常）。沿用现有 `tools/audit` 的 `2 = 用法错误` |
| 失败输出 | human：逐条 `error:`/`warn:` 到 stderr + 末行汇总；json：`{"status":"fail","findings":[{"level","code","path","line","message","hint"}]}` |
| 默认超时 | 每个子命令内建；`0` 表示不限。超时按 `4` 退出并在 stderr 说明 |
| 网络 | 只有 `lock --check-latest`、`links`、`browser --target demo|reading` 触网。其余一律离线，CI 可在无网环境跑 |
| 工作目录 | 全部路径参数显式，默认值相对仓库根；`SEPCTL_ROOT` 可覆盖（fixture 兼容原脚本的 `$1=ROOT` 用法） |

### 2.2 子命令

| 子命令 | 主要参数 | 替代 | 触网 | 超时 | 退出码 | stdout | 失败时输出 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `check-site` | `[FILE=sep-site.toml]` | `check-site.py` | 否 | 5 s | 0/1/2/4 | `校验通过：N 个顶层导航项` / json `{nav_count,n} `` | 每条 `error: <路径>: <原因>`，末行 `校验失败：N 项` |
| `snapshot` | `[--update] [--public DIR]` | `snapshot.py` | 否 | 10 s | 0/1/4 | `结构快照通过：4 个用例` / json `{cases:[{name,status}]}` | 每用例 unified diff 到 stderr；缺片段单列 |
| `i18n` | `[--root DIR]` | `check-i18n.sh` | 否 | 10 s | 0/1/4 | `i18n 校验通过：64 个键，模板引用 56 个` | 键缺失/引用缺失/值含非法字符逐条列出；warn 走白名单（§6.4） |
| `fixtures` | `[--case NAME] [--keep] [--zola PATH] [--root DIR]` | `fixture-build.sh` | 否 | 120 s | 0/1/2/4 | 逐 case `ok <name> (N 断言, X ms)` + 末行汇总 | 失败断言逐条列出，附临时站点路径（`--keep` 时保留） |
| `jsonld` | `[--zola PATH]` | `jsonld-fixture.sh` | 否 | 60 s | 0/1/4 | `JSON-LD 转义 fixture 通过` | 缺失片段/出现未转义 `<script>` 时给出实际片段 |
| `lock` | `[--print] [--check-latest] [--lock FILE]` | `verify-third-party-lock.py` | `--check-latest` 触网 | 10 s / 60 s | 0/1/4 | 逐组 `ok <name> (N 个文件)`；`--print` 输出整份锁文件内容 | `哈希不符（期望/实际）`；未登记组；`--check-latest` 输出 `当前 vs 最新` 表 |
| `audit` | `[DIR=public] [--base-url URL] [--expect-integrity]` | `tools/audit` | 否 | 20 s | 0/1/2/4 | `产物审计通过：31 个 HTML，N 项告警` | 每条 `error:`/`warn:` 带相对路径 |
| `theme-contract` | `[--theme theme.toml] [--templates DIR] [--readme README.md] [--allowlist FILE]` | 新增（P0-05） | 否 | 10 s | 0/1/4 | `主题契约通过：N 个键` | 按 `E01…E08` 分类列出差异（§6.2） |
| `install-check` | `[--theme-src .] [--keep] [--no-node-path]` | 新增（P0-06） | 否（用本地路径 submodule） | 120 s | 0/1/4 | `安装侧验收通过：2 次构建，0 warning` | 哪条断言失败、产物实际内容摘要、临时目录路径 |
| `metrics` | `[--format] [--manifest FILE] [--exclude-pagefind]` | 新增（P1-02/P1-12） | 否 | 30 s | 0/1/4 | 预算表（human）/ json | 同 human 表 + `error: <指标> 超限（实测/阈值）` |
| `budgets` | `[--budgets FILE] [--metrics FILE]` | 新增（P1-12） | 否 | 10 s | 0/1/4 | 与 `metrics` 共用的表格 + 判定列 | 超限项列表 |
| `links` | `[--allowlist FILE] [--concurrency 8] [--timeout 10]` | 新增（P1-10，**本轮挂点**） | 是 | 60 s | 0/1/3/4 | 外链表（状态码/耗时/重定向数） | 失败 URL + 状态 + 是否白名单命中。需 `--features net` |
| `prune` | `--target DIR [--mathjax] [--cjk-fonts] [--dry-run] [--yes]` | 新增（D4/P1-07） | 否 | 10 s | 0/1/2/4 | `将删除 X 个文件，N MB`（dry-run 默认） | 目标不存在、不在站点内、拒绝执行的原因 |
| `reuse` | `[--reuse REUSE.toml] [--spdx-allow FILE]` | 新增（P1-04，**本轮挂点**） | 否 | 20 s | 0/1/4 | `REUSE 覆盖 100%：N 个文件` | 未标注文件清单 + 未知 SPDX 标识 |
| `browser` | `--target local|demo|reading` `[--build] [--profile full|smoke] [--preflight] [--no-js] [--fail-on serious|critical|any] [--port 8899] [--chrome-path P] [--concurrency 6] [--axe-sample N] [--perf-sample N]` | 新增（P0-02/P0-03） | `demo`/`reading` 触网 | 300 s | 0/1/3/4 | `通过：372 次加载，0 error 0 warning` + 报告路径 | 失败清单（页/视口/主题/事件原文/复现命令）+ 报告路径 |
| `gates` | `[--leg linux|windows|canary] [--format json]` | 新增（P0-04 支撑） | 否 | 5 s | 0/2/4 | 该腿的门禁数组（json）/ 表格（human） | —— |
| `docs` | `[--check-commands] [--check-links]` | 新增（P1-06） | 否 | 20 s | 0/1/4 | `文档命令与门禁清单一致：N 条` | 只在文档出现/只在清单出现的命令 |
| `version-check` | `[--changelog CHANGELOG.md] [--citation CITATION.cff]` | 新增（P1-05） | 否 | 5 s | 0/1/4 | `版本一致：2.0.0` | 三处不一致的具体值 |

**本轮实现范围**：除 `links` / `reuse` 只交付"骨架 + schema + 退出码 + 单元测试"（不进 CI 门禁）外，其余全部实现并入门禁。依据是主理人对 P1-04 的"留好挂点"要求与 D8 对 `links` 的"不进 PR 门禁"。

### 2.3 feature 划分（决定哪些子命令在默认构建里）

| feature | 启用依赖 | 启用的子命令 | 谁用 |
| --- | --- | --- | --- |
| 默认 | 无额外 | 除 `browser`/`links`/`lock --check-latest` 外全部 | linux 文本门禁腿、windows 腿 |
| `browser` | `sepctl-browser`、`tokio` | `browser` | 只在实际跑浏览器的那条腿/本地 |
| `net` | `reqwest`(rustls-tls)、`tokio` | `links`、`lock --check-latest` | 周任务（`compat.yml`） |

`browser` 依赖 `net`（复用同一个 `reqwest`，避免两套 TLS 栈）。默认构建下这三个子命令必须打印：
`error: 此构建未启用 <feature> 特性；请用 cargo run --locked -p sepctl --features <feature> -- <子命令>`
并以 `2` 退出——**不能**用 `3`（跳过），因为"没编进来"是配置错误，不是环境缺失。

---

## 3. `fixtures` 行为清单（工程师照此实现）

`scripts/fixture-build.sh` 554 行的语义必须逐条保全。下表是**实现契约**：一行一个 case，断言列是字面量，不做"大概如此"的概括。

### 3.1 用例表

| # | 临时站点名 | 主题目录名 | 站点关键文件 | 断言（全部必须成立） |
| --- | --- | --- | --- | --- |
| F1 | `renamed` | `renamed-sep`（**改名**） | `zola.toml` 无 `theme` 之外的 extra；`content/_index.md`；**无** `sep-site.toml` | ① `public/index.html` 存在 ② 含 `Fixture`（回退 `config.title`）③ 含 `首页` ④ **不含** `has-sidebar`（首页无侧栏）⑤ **不含** `googletagmanager` |
| F2 | `rtl` | `zola-sep` | `zola.toml` 带 `[languages.ar]`；`i18n/zh.toml` 只写 `toc = "检索"`；`content/_index.md` + `_index.ar.md` + `page.md` | ① `public/index.html` 与 `public/ar/index.html` 存在 ② ar 页含 `dir="rtl"` ③ `public/page/index.html` 含 `检索`（站点差量覆盖生效）④ 首页不含 `googletagmanager` |
| F3 | `analytics` | `zola-sep` | `sep-site.toml`：`[analytics] service="google" id="G-TEST123456"` | ① 含 `name="sep-analytics" content="G-TEST123456"` ② 含 `js/analytics.js` ③ **不含** `<script>`（无内联脚本） |
| F4a | `analytics-edge` | `zola-sep` | `zola.toml` 的 `[extra.analytics]` 给 `G-EXTRA123456`，**无** sep-site | ① 含 `name="sep-analytics" content="G-EXTRA123456"`（config.extra 回退） |
| F4b | 同上（改写 sep-site） | `zola-sep` | `sep-site.toml` 给 `UA-LEGACY123`（非法） | ① **不含** `sep-analytics`（非法 ID 不回退到 config.extra） |
| F4c | 同上（再改写） | `zola-sep` | `sep-site.toml` 给 `service="Google"`（大小写）、`id="G-EDGE123456"`、`respect_dnt=true`、`send_page_view=false` | ① 含 `data-respect-dnt="true"` ② 含 `data-send-page-view="false"` ③ 含 `js/analytics.js` ④ **不含** `rel="preconnect"` |
| F4d | `analytics-csp` | `zola-sep` | `[extra.sep] csp=true` + `G-CSP123456` | ① CSP 串含 `script-src 'self' 'wasm-unsafe-eval' https://www.googletagmanager.com` ② 含 `connect-src 'self' https://www.googletagmanager.com` ③ 含 `name="sep-analytics" content="G-CSP123456"` ④ **不含** `<script>` |
| F5 | `components` | `zola-sep` | 自带 `static/pixel.png`（1×1 PNG，字节串内嵌于 Rust）；`content/components.md` 用 `{{<image ... onerror="alert(1)" fetchpriority="high">}}` 与 `{{<figure ... onclick="alert(1)">}}` | ① `public/components/index.html` 存在 ② 含 `fetchpriority="high"` ③ **不含** `onerror` ④ **不含** `onclick` |
| F6 | `bad-image` | `zola-sep` | `content/_index.md` 用 `{{<image src="javascript:alert(1)" alt="坏图">}}` | ① **要么** `zola build` 失败，**要么** `public/` 下任何文件都不含 `javascript:`（二选一成立即可，与原脚本的 `if build_ok` 分支语义一致） |
| F7 | `bad-url` | `zola-sep` | `sep-site.toml`：`github="javascript:alert(document.domain)"` + `[[nav]] url="javascript:alert(1)"` | ① `sepctl check-site <该文件>` 退出非零（**不构建**） |
| F8 | `switches` | `zola-sep` | `[extra.sep] math/copy_code/lightbox/pagefind = false`；`content/demo/page.md` 的 `[extra] math = true` | ① 首页**不含** `js/math.js` ② 不含 `js/copy-code.js` ③ 不含 `js/medium-zoom.min.js` ④ 不含 `js/search.js` ⑤ 不含 `sep-search` ⑥ 不含 `sep-search-btn` ⑦ `public/demo/page/index.html` **含** `js/math.js`（页面级重开） |
| F9 | `i18n-extra` | `zola-sep` | `[extra.sep.i18n.zh] skip="跳到主要内容"` | ① 首页含 `跳到主要内容` |
| F10 | `nav-scheme` | `zola-sep` | `sep-site.toml` 两个 `[[nav]]`：`url="javascript:alert(1)"` 与 `url="https://example.com/"` | ① 首页**不含** `javascript:alert` ② 含 `>正常<` |
| F11 | `section-setting` | `zola-sep` | `content/part/_index.md` 的 `[extra] copy_code = false`；`content/part/page.md` | ① `public/part/page/index.html` **不含** `js/copy-code.js`（父分区覆盖生效）② 首页**含** `js/copy-code.js` |
| F12 | `sidebar-data` | `zola-sep` | `sidebar.json`（含 `java\tscript:alert(1)` 走私 href）+ `sidebar.en.json`；`[languages.en]`；`content/demo/{_index.md,page.md,page.en.md}` | ① `public/demo/page/index.html` 含 `数据目录` ② 含 `sep-nav-page is-active` ③ 含 `>外部链接<` ④ **不含** `script:alert` ⑤ **不含** `data-sidebar-source` ⑥ `public/en/demo/page/index.html` 含 `Example page` |
| F13 | `control-scheme` | `zola-sep` | `sep-site.toml` 两个 `[[nav]]`：`url="java\tscript:alert(1)"` 与正常外链 | ① `sepctl check-site` 退出非零 ② 构建后首页**不含** `script:alert` ③ 含 `>正常<` |
| F14 | `jsonld` | `zola-sep` | `[extra.sep] preset="sep-cn"`；`content/demo/bad.md` 的 `title = "</script><script>alert(1)</script>"` | ① `public/demo/bad/index.html` 存在 ② 含 `application/ld+json` ③ **不含** `<script>alert(1)</script>` ④ 含 `\u003c/script` |

合计 **16 次 `zola build`**（F4 一个站点三次构建、F7 不构建）。F1–F13 属 `fixtures`，F14 属 `jsonld`（原 `jsonld-fixture.sh` 独立存在，子命令分开但共用一个 `FixtureEnv` 基建）。

### 3.2 Bash → Rust 映射

| Bash 构造 | Rust 对应 | 注意 |
| --- | --- | --- |
| `make_theme "$SITE" "$NAME"` = `cp -R templates static theme.toml` | `FixtureEnv::materialize_theme(name)`：先把 `templates/` + `static/`（**排除 `static/mathjax/`**）+ `theme.toml` 复制到 `<tmp>/_theme`，再对每个站点用**硬链接树**复制到 `<site>/themes/<name>/` | 性能：现状每站点复制 23 MB（含 17 MB MathJax）、14 站点 ≈ 322 MB。硬链接后总数据量 ≈ 6 MB，fixture 总耗时可从数十秒降到 ≤ 30 s。硬链接失败（跨卷/权限）时回退为复制并打印 warn |
| `cat > f <<'TOML'` | `site.rs` 里的 `const` 字符串 + `fs::write` | 一律 `\n` 行尾（`.gitattributes` 已 `eol=lf`；Windows 上仍显式写 `\n` 以免 Zola 解析差异） |
| `printf 'iVBOR…' \| base64 -d > static/pixel.png` | `base64` crate 解码内嵌常量，或直接内嵌 `&[u8]` PNG 字节 | 用字节常量更省事，避免再多一个依赖 |
| `(cd "$SITE" && "$ZOLA" build >/dev/null)` | `proc::run_in(dir, ["build"])`，捕获 stdout/stderr 到缓冲 | 失败时把 stderr 尾部 20 行并入错误输出（现状 `>/dev/null` 丢掉了诊断信息，属可改进口径） |
| `grep -q 'X' f` / `! grep -q 'X' f` | `assert_contains(file, "X")` / `assert_not_contains(file, "X")` | 断言函数统一编号（`F8-④`），失败信息带 case 名与断言编号 |
| `test -f` | `assert_file_exists` | |
| `if cmd; then ...; fi`（F6） | `Either` 语义：`build_failed \|\| output_clean` | 保持"二选一"而不是改成强制失败 |
| `"$PYTHON" "$ROOT/scripts/check-site.py"`（F7/F13） | 直接调 `core::site::validate(text)`（**进程内**，不再起子进程） | 这一步同时消灭了 `fixture-build.sh:10` 的 `PYTHON` 依赖 |
| `trap 'rm -rf "$TMP"' EXIT` | `TempDir`（`tempfile`）Drop；`--keep` 时 `into_path()` 并打印路径 | 崩溃时也要清：用 `TempDir` + `panic` hook 打印路径 |

### 3.3 语义保真的验证方法

1. 迁移前，把 6 个脚本复制到 `/tmp/legacy-gate/`（不进仓库）。
2. 新增 `sepctl fixtures --list-cases`，输出与 §3.1 表逐行对应的 `id,name,assertion_count`；与 §3.1 表逐行核对 case 数与断言数：`fixtures` **16 个 case / 49 条断言**（5+4+3+1+1+4+4+4+1+1+7+1+2+2+6+3），`jsonld` **1 个 case / 4 条断言**；合计 53 条。
3. 逐 case 对照：`bash legacy/fixture-build.sh`（`ZOLA` 指向同一二进制）与 `sepctl fixtures --keep` 同时跑，断言两边的**失败集为空**；再故意破坏主题（如把 `math` 默认改成 `true`）确认两边**同时红**、且红的 case 一致。
4. 这套对照必须在 T06 的验收命令里留痕（见 `TASKS.md`），不能只写在设计里。

---

## 4. 浏览器子系统

### 4.1 进程与生命周期

| 项 | 决定 | 理由 |
| --- | --- | --- |
| 实例数 | **1 个 Browser 进程**，N 个 `Target`（`browser.new_page()`）并发 | 单实例省内存与启动时间；QPS 足够（本地 HTTP，无网络往返） |
| 并发度 | `--concurrency`，默认 **6**；CI 上限 8 | 372 次加载 ÷ 6 ≈ 62 轮；每轮 ~1.5–2.5 s ⇒ 150–200 s，落在 5 min 预算内。到 8 之后收益递减且 `TBT`/`LCP` 抖动变大（同机 CPU 争抢）——**性能采集串行**（见 §4.6） |
| 启动参数 | `--headless=new`、`--disable-gpu`、`--no-first-run`、`--no-default-browser-check`、`--disable-extensions`、`--disable-sync`、`--disable-background-networking`、`--disable-component-update`、`--metrics-recording-only`、`--mute-audio`、`--disable-crash-reporter`、`--disable-features=Translate,BackForwardCache,OptimizationHints`、`--user-data-dir=<tmp>/cft-profile` | `--disable-background-networking` 是**必需项**：否则 Chrome 自身的 component/update 请求会进 `Network.*` 事件，污染"网络失败"报告 |
| CI 额外参数 | `--no-sandbox`、`--disable-dev-shm-usage` | GitHub 托管 runner 以非 root 用户跑但 `/dev/shm` 只有 64 MB，`--disable-dev-shm-usage` 必需；`--no-sandbox` 在容器/受限 namespace 下必需。两者只在 `CI=true` 时加，本地不加（保留 sandbox 才有意义） |
| user-data-dir | 每次运行新建临时目录，`Drop` 删除 | 冷缓存语义（§5.1）要求无持久 profile |
| 崩溃回收 | 三重兜底：① `Browser::close()` 正常关闭 ② `Drop` impl 里对 `Child` 调 `kill()` ③ CI 步骤 `always()` 结尾 `pkill -f chrome-linux64 \|\| true`（Windows 腿不跑） | chromiumoxide 用异步子进程，panic 时不一定回收 |
| 超时 | 单页加载总上限 30 s（`--page-timeout`），整个 `browser` 子命令 300 s | 现状 `MathJax 17MB` 首渲染偶发慢；30 s 给足余量，超时算失败并落盘诊断 |
| Chrome 解析顺序 | ① `--chrome-path` ② `SEPCTL_CHROME` 环境 ③ chromiumoxide 内置探测（`which` + Windows 注册表） ④ 常见路径清单（`/usr/bin/google-chrome*`、`/opt/google/chrome/chrome`、`C:\Program Files\Google\Chrome\Application\chrome.exe`） | 解析失败 ⇒ **退出 3** 并落盘 `reports/browser-skip-<os>.json`（§5.5） |

### 4.2 静态服务器

**选 `tiny_http 0.12`，不用 `axum`。**

| 维度 | `tiny_http` | `axum 0.8` |
| --- | --- | --- |
| 依赖树 | ~3 个 crate | `hyper`+`tower`+`http-body` 等 ~50+ crate |
| 运行时 | 同步、阻塞；放一个 `std::thread` 即可 | 需要 tokio runtime（我们已有），但会与 chromiumoxide 的事件循环争同一个 runtime 的 worker |
| 冷编译 | ~2 s | ~25–35 s |
| Range 支持 | 手动实现 206 | 需 `tower-http` |
| 结论 | **采纳** | 否 |

实现要点：

1. 只服务一个根（`--serve <dir>`，默认 `public/`），**禁止路径穿越**（`Path::components` 里出现 `..` 直接 400）。URL 解码只处理 `%20` 等必要项，不解码 `%2F`。
2. `Content-Type` 用 `sepctl-core::mime` 的**手写表**（不引入 `mime_guess` 的整张表），覆盖：`html/css/js/mjs/json/svg/png/jpg/webp/woff2/woff/ttf/vtt/wasm/xml/txt/map`。
3. **未知扩展名 → `application/octet-stream`，同时把该路径记入 `report.server.mime_fallbacks`**。这条记录是"字体/wasm MIME 正确性"的可观测指标：任何 fallback 出现在真实产物里都意味着一处 MIME 缺陷，测试里断言该数组只允许空或免检扩展名（`.LICENSE.txt` 之类）。
4. `Range: bytes=a-b` 必须支持 206；否则字体/大文件在部分场景会被中断，制造假 `loadingFailed`。
5. 响应头：`Content-Type`、`Content-Length`、`Cache-Control: no-store`、`Accept-Ranges: bytes`。**不加** CORS 头（同源）；若发现需要（Pagefind 的 wasm 走 fetch），按需加 `Cross-Origin-Opener-Policy`/`Cross-Origin-Embedder-Policy` 会**破坏** Pagefind，故明确不加。
6. `404` 返回真实 404 状态（不返回 200 的页面），因为我们要抓"搜索索引缺失导致的 404"。
7. 端口：`--port`，默认 **8899**；若被占用，直接报错退出（**不要**自动换端口，见 §4.7 的 base_url 绑定）。

### 4.3 事件采集

CDP 域必须先 `enable`，再导航。所有事件在**创建 Target 之后、`Page.navigate` 之前**订阅完毕。

| 域 / 事件 | 采集内容 | 失败判定 | 备注 |
| --- | --- | --- | --- |
| `Runtime.consoleAPICalled` | `type` ∈ {`error`,`warning`,`assert`,`log`,`info`,`debug`,`trace`,`dir`}、`args`（`RemoteObject` 逐个 `value`/`description` 序列化）、`stackTrace` | `error`/`warning`/`assert` > 0 即失败；`log`/`info`/`debug` 出现即失败（仓内 JS 无 `console.*`，`grep` 已证） | 需 `Runtime.enable` |
| `Runtime.exceptionThrown` | `exceptionDetails.text`、`exception.description`、`url`、`lineNumber`、`columnNumber` | 任一即失败（含 Promise rejection，Chrome 会以 `unhandledrejection` 形式走此事件） | 需 `Runtime.enable` |
| `Log.entryAdded` | `entry.source`（`javascript`/`network`/`security`/`deprecation`/`violation`…）、`entry.level`、`entry.text`、`entry.url` | `level == "error"` 即失败；**`source == "security"` 且 `text` 含 `Content Security Policy` 单独成类 `csp_violation`**，优先级最高（先报 CSP 违规，其它失败可能只是它的后果） | **CSP 违规只出现在 `Log` 域**，`Runtime.consoleAPICalled` 里看不到。这是本设计中最容易漏的一条。需 `Log.enable` |
| `Network.loadingFailed` | `requestId`、`errorText`、`blockedReason`、`type` | **默认排除 `ERR_ABORTED`**（见下），其余一律失败 | 需 `Network.enable` |
| `Network.responseReceived` | `response.status`、`response.mimeType`、`response.url` | 同源 `status >= 400` 失败；`mimeType` 为空且 URL 以 `.woff2`/`.wasm`/`.js` 结尾 ⇒ 记录为 `mime_suspect` 失败 | 也要 `Network.enable` |
| `Network.requestWillBeSent` | 仅用于计数与 reqId→url 映射（`loadingFailed` 只有 `requestId`） | —— | 报告里的"请求数"由此汇总，另与 `metrics` 的静态测算交叉校验 |
| `Page.javascriptDialogOpening` | `type`（`alert`/`confirm`/`beforeunload`） | 出现即失败（页面不应弹窗），并立即 `Page.handleJavaScriptDialog(accept=false)` 防止卡死 | 需 `Page.enable` |
| `Page.loadEventFired` / `Page.domContentEventFired` | 时间戳 | 用于就绪判定与性能窗口 | 需 `Page.enable` |

**为什么排除 `ERR_ABORTED`**：它覆盖三类正常现象——① 资源被前一个 `preload` 触发后再次请求、浏览器取消重复连接；② 页面跳转/关闭时在途请求被取消（`?theme=` 的双路测试会主动重载）；③ `medium-zoom`、`footnotes` 等交互脚本对图片/片段的按需取消。这三类都不是缺陷。

但**不能无脑排除**：实现规则为两遍后处理——先收集本次加载所有**成功**响应的 URL 集合 `ok_urls`，再剔除 `errorText == "net::ERR_ABORTED"` 且 `url ∈ ok_urls` 的条目。剩余 `ERR_ABORTED`（同一 URL 从未成功）按失败处理，并在报告里标 `rule = "aborted_never_succeeded"`。

过滤规则（不然报告会被 Chrome 内部流量灌满）：

- 丢弃 scheme 非 `http`/`https` 的 URL（`data:`、`blob:`、`chrome-extension:`、`devtools:`）。
- 丢弃 host 不是 `${127.0.0.1|localhost}:${port}` 且不在 `--allow-host` 列表里的请求（`demo`/`reading` 目标改为允许 sitemap 内同源 + GA host）。
- `blockedReason` 非空时（如 `inspector`）直接丢弃。

### 4.4 就绪判定（不许 `sleep`）

三层叠加，任一守住即继续：

| 层 | 判据 | 参数 | 说明 |
| --- | --- | --- | --- |
| L1 文档 | `Page.loadEventFired` | 上限 20 s | 单靠它不够：`defer` 脚本与 `fetch` 仍在跑 |
| L2 网络 | 连续 `500 ms` 无在途请求（`requestWillBeSent` 计数 − `responseReceived` − `loadingFailed` − `loadingFinished` = 0） | 空闲窗口 500 ms；上限 10 s；至少等 1 个空闲窗口 | 别用固定 2 s：字体分包多，网络空闲时间点因页而异 |
| L3 语义 | 每类页面的 `waitFor` 选择器/求值 | 单条上限 8 s | 见下表 |

L3 的 `waitFor` 表（**必做**，否则异步增强组件会被误判为"缺失"）：

| 页面特征 | 等待条件 | 为什么 |
| --- | --- | --- |
| 全部页面 | `document.fonts.status === "loaded"` **或** 500 ms 超时后放过 | 字体未就绪会让 `LCP` 偏小、`scrollWidth` 偏小（回退字形度量不同）⇒ 假阴性/假阳性。用"或"避免 `font-display: optional` 下永久 pending |
| 含 `data-search-trigger` 的页面 | 点击触发器后等 `[data-search-panel][data-open]` 且 `#search .sep-search-input` 可见 | 搜索弹窗是 P0-03/§5.2 的交互断言对象 |
| `pagefind = true` 的页面 | `window.pagefind` 已定义 **且** `await window.pagefind.options()` 不抛 | Pagefind 的 wasm 是懒加载，早读会 404（A6.6） |
| `math = true` 且页面含 `.sep-math` | `window.MathJax?.startup?.promise` 已 resolve **或** `.sep-math svg` 出现 | MathJax 17 MB，是超时误判的主要来源 |
| 含 `data-catalog-switch` 的页面 | `[data-catalog-panel]` 的 `hidden` 属性已按视口设置 | 切换器是 JS 初始化，早读 `hidden` 会误报布局 |
| TOC 页 | `[data-toc] .is-active` 存在 **或** 该页 TOC 列表为空 | 高亮由 `IntersectionObserver` 驱动，需要一帧 |
| 全部页面（末帧） | 连续两次 `requestAnimationFrame` + `document.readyState === "complete"` | 确保布局稳定后再测 `scrollWidth` |

### 4.5 axe 注入

| 项 | 决定 |
| --- | --- |
| 文件 | `tests/vendor/axe-core/axe.min.js`（653,780 B，sha256 `2934899…a9ed95c`）。**用 npm tarball 复算一次哈希**后再落盘，并在 `THIRD-PARTY.lock` 新增组 `[axe-core]`（version `4.14.1`、license `MPL-2.0`、source npm tgz、`sha256` 用现有的"每文件 sha256 + 相对路径排序拼接再 sha256"公式） |
| 注入时机 | 用 `Page.addScriptToEvaluateOnNewDocument`（走 CDP 参数结构体 `chromiumoxide::cdp::browser_protocol::page::AddScriptToEvaluateOnNewDocumentParams`，**不要**依赖 chromiumoxide 的高层封装方法名，0.9.1 的封装面未必有） | 必须在文档解析前注册：`Runtime.evaluate` 在导航后执行，会漏掉 axe 需要的初始 DOM 状态，且导航会清掉注入的全局 |
| 触发 | `await page.evaluate("axe.run(document, {runOnly:{type:'tag',values:[...]}, resultTypes:['violations'], reporter:'v2'})")`，等 Promise resolve |
| `runOnly` 标签集 | `["wcag2a","wcag2aa","wcag21a","wcag21aa","wcag22aa","best-practice"]` | 与 PRD P0-02 一致；`best-practice` 单列在报告里（可降级为 warn），WCAG 标签是硬门禁 |
| 结果归一化 | 每条 violation → `{rule, impact, tags, help, helpUrl, nodes:[{target, html, failureSummary}]}`，按 `(rule, 第一条 target)` 去重 | 同一规则在 6 个视口重复出现只算 1 条（报告里保留 `occurrences`），否则 allowlist 要被撑爆 |
| 阈值 | `critical` = 0、`serious` = 0、`moderate` ≤ 5 且**每条必须在 allowlist 登记**（带 `expires`）、`minor` 只报告 | 与 §5.2/N-05 一致 |
| allowlist 格式 | `tests/browser/allowlist.toml`，见 §6.5。`expires` 过期 ⇒ 该条失效，违规重新计入失败 | 到期自动收紧，避免"永久豁免" |
| 视口 | axe 只在 `--axe-sample` 抽样的 8 页 × 3 视口（375/768/1536）× 2 主题 = 48 次跑 | 372 次全跑 axe 会让总时长翻倍且收益低（axe 结论与视口弱相关） |
| `--no-js` 模式 | axe 关闭（axe 需要 JS 才能跑），改做 DOM 文本断言 | —— |

### 4.6 性能采集

| 指标 | 取法 | 参数 |
| --- | --- | --- |
| LCP | `PerformanceObserver("largest-contentful-paint", {buffered:true})`，取最后一条 `startTime` | 注入脚本把结果写到 `window.__sepctl_perf`，结束时 `Runtime.evaluate` 读回 |
| CLS | `PerformanceObserver("layout-shift")`，累加 `!hadRecentInput` 的 `value` | 需要**稳定窗口**：`load` 之后再等"连续 1000 ms 无新增 layout-shift 且无 longtask"，上限 5000 ms。**不要**只等 5 s 死窗口——MathJax 页会白等 5 s |
| TBT | `PerformanceObserver("longtask")`，`Σ max(0, duration − 50)`，窗口 = `navigationStart → 测量结束` | `Performance.getMetrics` **拿不到 TBT**：它只有 `TaskDuration`/`ScriptDuration` 等累计值，无法还原长任务分布。`getMetrics` 只用作交叉校验（`ScriptDuration` 应 ≥ 观测到的长任务总时长） |
| 冷缓存 | 每个 Target 新建（新 BrowserContext）+ `Network.setCacheDisabled(true)` | 避免缓存掩盖失败 |
| 移动条件 | `Emulation.setCPUThrottlingRate(rate=4)` + `Network.emulateNetworkConditions(offline=false, latency=150, downloadThroughput=1.6*1024*1024/8, uploadThroughput=750*1024/8)` | 即 Slow 4G（1.6 Mbps / 750 kbps / 150 ms）。CI 上真实吞吐不受控，但 CDP 节流是确定性的 |
| 桌面条件 | 不节流 | 阈值见 `budgets.toml` |
| 串行 | **性能采样必须串行**（并发会让 TBT 严重虚高） | 与 §4.1 的并发 6 分开：`--perf-sample` 阶段逐个跑 |
| 抽样 | 5 页 × 2 视口（375、1280）= 10 次 | 与 §5.1 一致 |

### 4.7 多视口与主题

| 项 | 值 |
| --- | --- |
| 视口 | 375×667、390×844、768×1024、1280×800、1536×864、1920×1080 |
| DPR | 375/390 → 3；768 → 2；桌面 → 1 |
| 移动标志 | `Emulation.setDeviceMetricsOverride(width, height, deviceScaleFactor, mobile, screenOrientation)`，375/390/768 用 `mobile: true`（否则 `:hover` 与触摸事件行为不同） |
| **主题两路怎么测** | 站点支持 `?theme=light|dark`（写 `localStorage`）与 `prefers-color-scheme`。**主路径用 `?theme=`**（确定性最高，且能覆盖用户显式选择）；`Emulation.setEmulatedMedia(media="screen", features=[{name:"prefers-color-scheme", value:"dark"}])` 只用于**一条额外断言**：不带 `?theme=` 时 `document.documentElement.dataset.theme` 等于模拟值。 |
| 为什么不全矩阵双路 | 双路 × 6 视口 × 31 页 = 744 次，翻倍时长却没增加信息量（同一份 CSS/JS）。主题系统的正确性用 8 页 × 2 视口的"无参跟随"断言即可证明 |
| 冲突处理 | 每换一种组合都**新建 Target**（不复用），并在 `about:blank` 上先设好 `Emulation` 再 `navigate`；`?theme=dark` 的页面必须断言 `dataset.theme === "dark"`，否则说明 `theme-init.js` 被 CSP 拦了（这正是要抓的缺陷） |
| 横向溢出 | 每个组合断言 `document.documentElement.scrollWidth <= window.innerWidth + 1`，并额外取 `document.body.scrollWidth`（`<html>` 有 `overflow-x:hidden` 时会掩盖真实溢出） |

### 4.8 报告

三份产物，落 `reports/`（`.gitignore` 加一条）：

```jsonc
// reports/browser-<target>.json
{
  "schema_version": 1,
  "target": "local",                       // local | demo | reading
  "generated_at": "2026-12-12T10:00:00Z",
  "environment": {
    "os": "linux", "chrome_version": "159.0.8154.59",
    "chrome_path": "/opt/chrome-for-testing/chrome-linux64/chrome",
    "zola_version": "0.23.6", "sepctl_version": "2.0.0",
    "axe_version": "4.14.1", "concurrency": 6, "profile": "full"
  },
  "server": { "port": 8899, "mime_fallbacks": [] },   // 非空即缺陷
  "pages": [
    {
      "url": "/demo/entry/",
      "viewport": {"width": 375, "height": 667, "dpr": 3, "mobile": true},
      "theme": "dark",
      "console": [ {"type":"error","text":"…","url":"…","line":12} ],
      "exceptions": [ {"text":"Uncaught TypeError…","url":"…","line":3} ],
      "log_entries": [ {"source":"security","level":"error","text":"Refused to load … Content Security Policy"} ],
      "network": {
        "requests": 26,
        "failures": [ {"url":"…","status":404,"error_text":null,"rule":"status"} ],
        "aborted_ignored": [ {"url":"…","error_text":"net::ERR_ABORTED","rule":"aborted_retried"} ]
      },
      "dialogs": [],
      "layout": { "html_scroll_width": 375, "body_scroll_width": 375, "inner_width": 375 },
      "dom": { "h1": 1, "main": 1, "nav_labels": ["主导航","本页目录"] },
      "axe": { "violations": [ {"rule":"color-contrast","impact":"serious","nodes":3,"help":"…","helpUrl":"…"} ], "passes": 41 },
      "perf": { "lcp_ms": 1812.4, "cls": 0.004, "tbt_ms": 121, "fcp_ms": 690, "load_ms": 1420 }
    }
  ],
  "summary": {
    "loads": 372, "failed_loads": 0,
    "console_error": 0, "console_warning": 0, "console_assert": 0, "console_log": 0,
    "exceptions": 0, "csp_violations": 0, "network_failures": 0,
    "axe_critical": 0, "axe_serious": 0, "axe_moderate": 0,
    "allowlist_hits": 0, "skipped": false
  },
  "verdict": "pass"          // pass | fail | skipped
}
```

配套：

- `reports/browser-<target>.summary.md`：人读。结构固定为「结论 → 失败清单（按 rule 分组，每组最多 5 例）→ allowlist 命中 → 性能分位（p50/p90/max）→ 环境」。
- `reports/browser-<target>.junit.xml`：每个 **被测页面** 一个 `<testcase classname="<target>.<viewport>.<theme>" name="<path>">`，失败时 `<failure message="…">` 内放最小复现块。
- 最小可诊断信息（**硬要求**）：每条失败必须带 ① 页面路径 ② 视口+主题（含 DPR） ③ 事件原文（不做二次加工） ④ 一条可直接粘贴的复现命令，例如
  `cargo run -p sepctl --features browser -- browser --target local --build --only /demo/entry/ --viewport 375x667 --theme dark --format json`。
  为此 `browser` 必须有 `--only <glob>` 与 `--viewport`、`--theme` 过滤参数（否则复现不了，这条常被漏掉）。
- 默认 `reports/` 进 `.gitignore`；CI 以 artifact 上传 90 天。

### 4.9 失败注入自测（证明"有违规时真的会红"）

新增 `tests/browser/fixtures/` 下 4 个静态页，由 `browser --target fixture --fixture-dir tests/browser/fixtures` 服务（不需要 Zola 构建）：

| fixture | 故意注入 | 期望断言（负向测试，全部以"命令必须失败"为通过） |
| --- | --- | --- |
| `img-no-alt.html` | `<img src="x.png">` | axe 报 `image-alt`；`--fail-on serious` 退出 1，且报告里 `axe.serious >= 1` |
| `console-error.html` | `<script>console.error("boom")</script>` | `console_error == 1`，退出 1；失败项 `rule = "console.error"` 且 `text == "boom"` |
| `csp-violation.html` | 带 `Content-Security-Policy` meta 的页面里加载站外脚本 | `csp_violations >= 1`，来源 `log_entries.source == "security"`；**且断言 `console` 数组里没有对应项**（证明"只在 Log 域"这条设计成立） |
| `overflow.html` | `div{width:2000px}` | `layout.html_scroll_width > inner_width + 1`，退出 1 |
| `missing-resource.html` | `<img src="nope.png">` | `network.failures` 含 `status 404`，退出 1 |

这 5 个 fixture 同时充当 §4.3/§4.5 的回归测试：`browser` 子命令的单元/集成测试直接对着它们跑（`#[tokio::test]`，需要 Chrome；无 Chrome 时 `#[ignore]` 并由 CI 的 browser 腿用 `--ignored` 跑）。**注意**：这些是"必须失败"的测试，测试代码里要把"命令返回 1"断言为成功。

### 4.10 失败判定优先级

报告与退出信息里按此顺序报，避免"一次 CSP 违规引出 30 条连带错误"：

1. `csp_violation`（根因）
2. `exception`
3. `network_failure`（status ≥ 400 / 真 `loadingFailed` / `mime_suspect`）
4. `console`（error > warning > assert > log）
5. `axe`（critical > serious > moderate）
6. `layout` / `dom` / `interaction`

---

## 5. CI / 部署重架构

### 5.1 门禁清单单一真源：`tools/gates.toml`

PRD P0-04 要求"三条腿跑同一份清单"。做法不是复制 YAML 片段，而是**把清单写成数据文件**，由 `sepctl gates --leg <leg>` 输出 GitHub Actions 的动态 matrix：

```toml
# tools/gates.toml —— 门禁清单单一真源。
# 每条 gate 的 run 是可执行命令数组；CI 用 `sepctl gates --leg <leg> --format json` 生成 matrix。
# legs 取值为 linux / windows / canary；gates 的顺序即执行顺序。

[[gate]]
id = "build"
run = ["zola", "build"]
legs = ["linux", "windows", "canary"]
timeout_min = 2
desc = "构建演示站"

[[gate]]
id = "check-links"
run = ["zola", "check", "--skip-external-links"]
legs = ["linux", "windows", "canary"]
timeout_min = 1

[[gate]]
id = "check-site"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "check-site", "sep-site.toml"]
legs = ["linux", "windows"]
timeout_min = 1
needs_artifact = "none"          # none | public | pagefind

[[gate]]
id = "snapshot"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "snapshot"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "i18n"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "i18n"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "fixtures"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "fixtures"]
legs = ["linux", "windows"]
timeout_min = 5

[[gate]]
id = "jsonld"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "jsonld"]
legs = ["linux", "windows"]
timeout_min = 2

[[gate]]
id = "lock"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "lock"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "audit"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "audit", "public", "--expect-integrity"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "theme-contract"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "theme-contract"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "budgets"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "budgets", "--budgets", "budgets.toml"]
legs = ["linux"]                 # 体积随打包差异波动，只在主腿做硬门禁
timeout_min = 2

[[gate]]
id = "install-check"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "install-check"]
legs = ["linux"]
timeout_min = 5

[[gate]]
id = "docs"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--", "docs", "--check-commands"]
legs = ["linux", "windows"]
timeout_min = 1

[[gate]]
id = "browser"
run = ["cargo", "run", "--locked", "--manifest-path", "tools/Cargo.toml", "-p", "sepctl", "--features", "browser", "--", "browser", "--target", "local", "--build", "--fail-on", "serious"]
legs = ["linux"]
timeout_min = 8
post_build = ["pagefind --site public"]   # 该 gate 运行前必须执行的一步（见 §8-4）
```

配套两个约束（都进 `sepctl docs` 与门禁自检）：

1. `sepctl gates --leg linux` 与 `--leg windows` 的**非浏览器部分**必须一致（windows 只允许"少 browser"这一项差异，用 `sepctl gates --diff-legs` 输出差异，CI 断言差异集合 == `{"browser"}`）。
2. 每条 `run` 的首个可执行文件必须在允许集 `{cargo, zola, pagefind, git, rustup}` 内（防有人偷偷加 `python3`/`bash`）。

### 5.2 三个 workflow

**`gates.yml`（`workflow_call`，唯一门禁实现）**

```yaml
name: gates
on:
  workflow_call:
    inputs:
      leg:        { type: string, required: true }      # linux | windows | canary
      runner:     { type: string, required: true }
      zola-tool:  { type: string, default: "zola@0.23.6" }
      pre-step:   { type: string, default: "" }         # "" | "pagefind"
    outputs:
      gate-summary: { value: "${{ jobs.gates.outputs.summary }}" }
permissions:
  contents: read
jobs:
  gates:
    runs-on: ${{ inputs.runner }}
    timeout-minutes: 20
    env:
      # SOURCE_DATE_EPOCH 不在此处设定：由 plan 步骤 `git log -1 --format=%ct` 写入 $GITHUB_ENV（§5.6）
      CARGO_TERM_COLOR: always
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
        with: { persist-credentials: false, fetch-depth: 0 }
      - name: Windows 预置 unzip
        if: runner.os == 'Windows'
        run: choco install unzip -y --no-progress
      - uses: taiki-e/install-action@9f78f439ff4ba5688fff80825994fe9316579347 # v2.90.17
        with: { tool: "${{ inputs.zola-tool }}" }
      - uses: dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca # stable
        with: { toolchain: stable }
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        with:
          workspaces: "tools -> target"
          shared-key: ${{ inputs.leg }}${{ contains(fromJSON('["linux"]'), inputs.leg) && '-browser' || '' }}
      - name: 计划（生成 matrix）
        id: plan
        shell: bash
        run: |
          set -euo pipefail
          # 冷启动前先编一次 sepctl，避免每个 gate 各付一次编译；
          # rust-cache 的 workspaces 是 "tools -> target"，故产物在 tools/target/
          cargo build --locked --manifest-path tools/Cargo.toml -p sepctl ${{ inputs.leg == 'linux' && '--features browser' || '' }}
          json="$(./tools/target/debug/sepctl gates --leg ${{ inputs.leg }} --format json)"
          echo "matrix={\"include\":$json}" >> "$GITHUB_OUTPUT"
      - name: Pagefind（需要索引的腿）
        if: inputs.pre-step == 'pagefind'
        run: <安装并执行 pagefind，见 §5.3 缓存键>
      - name: 门禁
        strategy:
          fail-fast: false
          matrix: ${{ fromJSON(steps.plan.outputs.matrix) }}
        shell: bash
        timeout-minutes: ${{ matrix.timeout_min }}
        run: ${{ join(matrix.run, ' ') }}
      - name: 汇总
        if: always()
        run: ./tools/target/debug/sepctl gates --leg ${{ inputs.leg }} --summary >> "$GITHUB_STEP_SUMMARY"
```

要点：
- `matrix` 来自 `gates.toml`，三条腿自动一致。
- `fail-fast: false`：一条红不影响其余继续跑完，PR 上能一次看到全部问题。
- 先 `cargo build` 一次再跑 gate：避免 14 个 gate 各自 `cargo run` 触发并发编译锁等待（`cargo run` 串行化会额外吃 30–60 s）。
- `env.SOURCE_DATE_EPOCH` 那行只是占位：真实值由 plan 步骤写入 `$GITHUB_ENV`（见 §5.6），不要用 `${{ github.event.repository.pushed_at }}` 之外的可变来源，也不要写死常量。
- 动态 matrix 的安全边界：`gates.toml` 与 workflow 同属 PR 可控文件，不构成新的攻击面（PR 本来就能改 workflow）。这一点要写在 `gates.toml` 注释里，免得好事后加"校验签名"。

**`ci.yml`（重写）**

```yaml
name: build
on:
  push: { branches: [main] }
  pull_request:
permissions: { contents: read }
concurrency: { group: "ci-${{ github.ref }}", cancel-in-progress: true }
jobs:
  linux:
    uses: ./.github/workflows/gates.yml
    with: { leg: linux, runner: ubuntu-latest, pre-step: pagefind }
  windows:
    uses: ./.github/workflows/gates.yml
    with: { leg: windows, runner: windows-latest }
  manifest-compare:
    needs: [linux, windows]     # P1-02 跨平台产物清单比对
    runs-on: ubuntu-latest
    steps:
      - uses: actions/download-artifact@<SHA> # 待工程师取（v?）
        with: { pattern: manifest-*, path: m }
      - run: cargo run --locked -p sepctl -- manifest-compare --dir m
```

**`pages.yml`（重写）**

只保留：checkout → zola 安装 → rust 安装 → rust-cache → `zola build --base-url` → `sepctl audit/check-site/i18n/lock/budgets` → pagefind → `browser --target local`（用已构建产物，**不重建**：`--base-url` 一致时路径自洽，见 §8-5）→ upload-pages-artifact → deploy-pages。
`pages.yml` 不再跑 `fixtures`/`install-check`（那是 PR 门禁的事，部署腿不该重跑 16 次 zola 构建）。

**`compat.yml`（新增，canary + 外链）**

```yaml
name: compat
on:
  schedule: [{ cron: "17 3 * * *" }]          # 每日 03:17 UTC（Zola canary）
  schedule 第二组或独立 workflow：外链每周一 04:07 UTC
  workflow_dispatch:
permissions: { contents: read, issues: write }  # 仅此 workflow 拿 issues: write
jobs:
  canary:
    uses: ./.github/workflows/gates.yml
    with: { leg: canary, runner: ubuntu-latest, zola-tool: zola }
  open-issue-on-failure:
    needs: canary
    if: failure()
    steps: [ gh issue create ... + $GITHUB_STEP_SUMMARY ]
```

### 5.3 canary 腿的结论

**canary 从 `ci.yml` 移出，改为 `compat.yml` 的每日 cron，并按 P1-01 自动开工单。`ci.yml` 里不再有任何 `continue-on-error`。**

理由：
1. PR 门禁必须**确定性**：`zola`（latest）每天都在变，把它放进 PR 会造成"同一 commit 昨天绿今天红"，人就会养成忽略红的习惯——这正是当前 `continue-on-error: true` 的心理成因。
2. 破坏性升级的发现时效要求是"天"，不是"分钟"；cron 足够，且 PR 腿时长下降。
3. `continue-on-error` 在本仓已被证明无效（§2.3.8：失败无人知道）。改为 cron + 自动工单 + `STEP_SUMMARY`，失败进 issue 队列，有追踪。
4. `compat.yml` 是唯一持有 `issues: write` 的 workflow，与"最小权限"不冲突（`ci.yml`/`pages.yml` 仍为 `contents: read`）。

### 5.4 缓存键设计

| 缓存对象 | 手段 | 键 / 说明 |
| --- | --- | --- |
| Rust 编译产物 | `Swatinem/rust-cache@v2.9.3`（SHA 钉版） | `workspaces: "tools -> target"`；`shared-key` 分腿分特性：`linux-browser` / `linux` / `windows`。**必须分键**：带 `--features browser` 与不带的产物若共用键会互相失效 |
| Chrome for Testing | `actions/cache`（SHA 钉版） | `key: cft-159.0.8154.59-linux64`；路径 `/opt/chrome-for-testing`（自定前缀，不污染 runner 预装 Chrome）。版本号进键 ⇒ 升版自动换缓存 |
| Pagefind 二进制 | `actions/cache` | `key: pagefind-1.6.0-linux-musl`；缓存解压后的 `pagefind`（7.4 MB tar 不必每次下载）。**sha256 校验每次仍要跑**（缓存可能被污染，校验成本 0.1 s） |
| Zola | `taiki-e/install-action` 自带缓存 | 不用额外做；`zola@0.23.6` 版本已钉 |
| Cargo 注册表/索引 | 由 rust-cache 覆盖 | —— |

### 5.5 Windows 腿

| 项 | 决定 |
| --- | --- |
| 跑哪些门禁 | `zola build` / `zola check` / `check-site` / `snapshot` / `i18n` / `fixtures` / `jsonld` / `lock` / `audit` / `theme-contract` / `docs`（= `gates.toml` 里 `legs` 含 `windows` 的全部） |
| 浏览器 | **不跑全矩阵**，只跑 `--preflight` |
| 为什么 | 产物跨平台一致性由 `manifest-compare` 证明；渲染结果与 OS 无关。Windows runner 上跑 372 次加载只会引入抖动（runner 更慢、Chrome 版本随镜像漂移），不增加证据 |
| preflight 实现 | `sepctl browser --preflight --format json`：解析 Chrome → 输出 `{status:"available"|"unavailable", chrome_version, chrome_path, probed_paths[], reason}`；写 `reports/browser-preflight-windows.json` 与 `$GITHUB_STEP_SUMMARY` |
| 退出码语义 | `available` → `0`；`unavailable` → **`3`**（显式跳过） |
| CI 侧 | preflight 步骤用 `continue-on-error: false`，但**在其后**加一步 `if: failure()` 打印"浏览器预检不可用，已记录原因（不是静默跳过）"，并把它做成 `warning` annotation（`::warning::`），同时**断言 `reports/browser-preflight-windows.json` 存在**——文件不存在就是真失败（防止"探测代码挂了"被当成跳过） |
| Windows Chrome 来源 | chromiumoxide 内置 `which` + `windows-registry` 探测能命中 `windows-latest` 预装的 Chrome；若失败，`probed_paths` 里会列出 `Program Files\Google\Chrome\Application\chrome.exe` 等候选，便于诊断 |

### 5.6 `SOURCE_DATE_EPOCH` 与跨平台清单

| 项 | 决定 |
| --- | --- |
| 设置位置 | **workflow 顶层 `env`**（不是某一步的 env），值取 `${{ github.event.repository.pushed_at }}` 会随仓库变动——改用显式求值：`SOURCE_DATE_EPOCH: ${{ env.SOURCE_DATE_EPOCH }}` 不行（自引用）。实际做法：在 `gates.yml` 的 plan 步骤里 `echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> $GITHUB_ENV`，**在 `zola build` 之前**（这个 gate 依赖 plan 先跑；`gates.toml` 把 `build` 放第一条即可）。理由：放进 `env:` 需要 workflow 表达式里跑 git，做不到；写死常量则与 commit 脱钩。 |
| Zola 是否消费该变量 | **待核实**。验证方法：同一 commit 连续两次 `zola build` + `sepctl metrics --manifest`，比对清单；若 `sitemap.xml` 有 `<lastmod>` 抖动，再单独比对排除 `<lastmod>` 行后的内容，并在 `--manifest` 里加 `--normalize-sitemap` 开关。结论必须写进 `TECH-NOTES` 或 README 开发段，**不要假设它生效** |
| 清单生成 | `sepctl metrics --manifest reports/manifest-<os>.json`：遍历 `public/`，输出 `[{path, bytes, sha256}]`，按 `path` 排序（**按 posix 相对路径字符串排序**，与现有 `verify-third-party-lock.py` 的处理一致，避免 Windows 大小写不敏感排序导致顺序不同），排除 `pagefind/**`（PRD 明确）与 `sitemap.xml`（时间相关，单列 `excluded` 字段而不是静默丢弃） |
| 比对 | 第三个 job `manifest-compare`：下载两份 artifact，`sepctl manifest-compare` 输出差异集合；差异为空 → 0，否则打印每个差异（path + 两侧 sha）并退出 1 |
| 行尾 | `.gitattributes` 已 `* text=auto eol=lf`，HTML/CSS/JS 产物在两端都是 LF；SVG/woff2 是二进制，无影响。仍要在第一个 PR 里实测一次，不靠推理 |

### 5.7 时长预算

| 腿 | 步骤 | 预估（热缓存 / 冷缓存） |
| --- | --- | --- |
| linux（文本门禁，feature 关闭） | checkout 8s · zola 安装 5s · rust-cache 8s · 预编译 12s/65s · 12 条 gate 合计 45s（其中 fixtures 25s、install-check 12s、snapshot 2s、i18n 1s）· 上传 3s | **~1.6 min / ~2.6 min** |
| linux（浏览器腿，feature 开启） | 预编译 20s/150s · CfT 恢复 5s/25s · pagefind 2s · zola build 1s · 全矩阵 200s · axe 30s · 性能 25s · 报告上传 3s | **~4.5 min / ~7.5 min** |
| windows | 预置 unzip 20s · 安装 15s · 预编译 30s/150s · gate 合计 45s · preflight 3s | **~2.5 min / ~4.5 min** |
| canary（cron） | 同 linux 文本腿，但 Zola 装 latest | ~1.6 min |
| 全 workflow 关键路径 | `max(linux-browser, windows)`，`manifest-compare` 追加 30s | **~5 min / ~8 min** |

结论：满足 N-01（单 leg ≤ 8 min、全 workflow ≤ 15 min）。**冷缓存是唯一的风险点**（首编译 ~2.5 min），靠 rust-cache 在稳定后回归热路径；`Cargo.lock` 变更会触发冷编译，属可接受的一次性成本。

---

## 6. 数据与接口

### 6.1 `sep-site.toml`（不变，仅被 `sepctl check-site` 消费）

已有契约（`check-site.py` 的 `TOP_KEYS`/`NAV_KEYS`/`ANALYTICS_KEYS`）原样保留：

| 键 | 类型 | 规则 |
| --- | --- | --- |
| `github`/`logo`/`logo_dark`/`og_image`/`edit_base` | string | 非空；`value == value.trim()`；**无控制字符**（`<0x20` 或 `0x7F`）；scheme ∈ {http,https,mailto,tel} 或相对路径 |
| `license` | string | 非空 |
| `brand`/`tagline`/`description` | table<string,string> | 非空表，值非空 |
| `[[nav]]` | array<table> | 键 ⊆ {key,text,labels,path,url,items,langs,target,active_match}；`path` 与 `url` 互斥；无 path/url 时必须有 `items`；`path` 以 `@/` 开头；`labels`/`key`/`text` 至少一项；`target` ∈ {_blank,_self,_parent,_top}；`active_match` 必须是**合法 Rust 正则**（比 Python `re` 更严格也更正确，见 §6.6） |
| `[analytics]` | table | 键 ⊆ {service,id,respect_dnt,send_page_view}；`service` 只接受 `google`，**大小写不敏感**；`id` 匹配 `^G-[A-Z0-9]+$`；两个布尔键必须 bool。见 §9-10：此处口径与原 Python 的**大小写敏感**实现不同，是有意修正 |

### 6.2 `theme.toml` 的 `[extra.sep]`（P0-05 修正后）

```toml
[extra.sep]
# 全部行为选项。站点在 [extra.sep] 覆盖同名键；未覆盖时取这里的值。
# 注意：模板侧另有一份等价默认值（templates/partials/sep-defaults.html），
# `sepctl theme-contract` 会比对两边，任何不一致都会让门禁失败。
preset = ""            # "" | "sep-cn"
nav_mode = "auto"      # auto | data | section
toc_per_doc = true
outline = [2, 3]       # false | int(2..=6) | [int,int] | "deep"
# outline_level 为 1.x 别名，2.0 起只保留 outline；模板仍接受别名并给出 deprecation warn
sidebar = true
aside = true           # true | "left" | false
site_title = true
breadcrumbs = true     # ← 本轮实现（P0-05），此前是死键
edit_link = true
last_updated = true
og_image = ""
sidebar_source = ""
math = false           # ← 由 true 语义修正：与模板默认一致
lightbox = true
copy_code = true
integrity = true
pagefind = false       # ← 与模板默认一致
catalog_switch = true  # ← 新增声明（模板早已读取）
footer_meta = true     # ← 新增声明（模板早已读取）
csp = false
# toc_file 删除（死键；toc_per_doc + 自动探测已覆盖）
```

字段表：

| 键 | 类型 | 模板读取位置 | 缺失时行为 |
| --- | --- | --- | --- |
| `preset` | string | `page.html:8` | `""` |
| `nav_mode` | string | `partials/sidebar.html:40` | `"auto"` |
| `toc_per_doc` | bool | `partials/sidebar.html:44` | `true` |
| `outline` | bool/int/array/`"deep"` | `base.html:70` | `[2,3]` |
| `outline_level` | 同上（别名） | `base.html:71` | 不设默认，仅覆盖 `outline` |
| `sidebar` | bool | `base.html:48` | `true` |
| `aside` | bool/`"left"` | `base.html:55` | `true` |
| `site_title` | bool | `base.html:164` | `true` |
| `breadcrumbs` | bool | 新增于 `partials/header.html` | `true` |
| `edit_link` | bool | `base.html:91` | `true` |
| `last_updated` | bool | `base.html:92` | `true` |
| `og_image` | string | `partials/head.html:20` | `""` |
| `sidebar_source` | string | `partials/sidebar.html:93` | `""` |
| `math`/`lightbox`/`copy_code` | bool | `base.html:99/101/103` 经 `sep.setting` | 见 §6.2.1 |
| `integrity` | bool | `head-assets.html:4`、`base.html:106`、`base-bare.html:4` | `true` |
| `pagefind` | bool | `base.html:105` | `false` |
| `catalog_switch` | bool | `base.html:169` | `true` |
| `footer_meta` | bool | `base.html:94` | `true` |
| `csp` | bool | `partials/csp.html:9` | `false` |
| `i18n` | table | `base.html:129` | `{}`（表，不是标量，校验时单列） |

#### 6.2.1 双份默认值怎么消（对 PRD P0-05 ③ 的修正）

PRD 要求"模板不再写死 `fallback`/`default(value=...)`，改为读 `sep_cfg`，缺省由 `theme.toml` 提供"。**这条在"复制模板而不装主题"的用法下不成立**：那种用法里 `config.extra.sep` 是空的（`theme.toml` 不参与合并），模板必须自己带默认值，否则 `math`、`pagefind`、`catalog_switch` 全部退化成 `false`/未定义——而 P0-05 的验收 ③ 恰恰要求"复制模板时行为 = `theme.toml` 值"。

采纳的替代方案（两份副本 + 机械一致性门禁）：

1. 新建 `templates/partials/sep-defaults.html`，只做一件事：`{% set sep_defaults = { "math": false, "pagefind": false, ... } %}`。
2. `base.html` / `base-bare.html` / `partials/*.html` 里 14 处散落的 `default(value=true)` 全部改为 `default(value=sep_defaults.<key>)`；`sep.setting` 的 `fallback="true"` 改为 `fallback={ sep_defaults.<key> | as_str }`。
3. `sepctl theme-contract` 断言 `sep_defaults` 与 `theme.toml [extra.sep]` **键集相等、每个键的类型与字面量相等**。

这样"散落 14 处 → 单点 1 处 + 1 份 TOML"，且漂移被门禁挡住。这是本设计对 PRD 的唯一实质性修改，理由已写入 §9-2。

### 6.3 `THIRD-PARTY.lock`

格式不变（`[group]` + `version`/`license`/`source`/`count`/`sha256`），新增两组：

```toml
[axe-core]
version = 4.14.1
license = MPL-2.0
source = https://registry.npmjs.org/axe-core/-/axe-core-4.14.1.tgz
count = 1
sha256 = <每文件 sha256 + "  " + 相对路径，排序拼接后再 sha256>

[fonts-license]      # 已存在，示例：不改格式
```

配套要求：

- 组定义仍写在 Rust 代码里（`core::lock::GROUPS`），**不**做"从 lock 文件反向读组"——否则"删掉一组"就能静默通过。这一点与原 Python 一致，必须保留。
- `count` 也参与比对（原脚本只比 `sha256`，`count` 是文档；建议本轮把 `count` 一并纳入校验，属于加强，不改变通过/失败语义）。
- `axe-core` 的许可证是 **MPL-2.0**：`REUSE.toml` 需为该文件加 annotation（`SPDX-License-Identifier: MPL-2.0`），并在 `NOTICE` 追加一行。这是 PRD 未提、但 REUSE 门禁（P1-04）会立刻抓到的一处。
- Chrome for Testing **不进**产物，故不进 `THIRD-PARTY.lock`；版本与每平台 sha256 放 `tests/vendor/chrome/cft.lock.toml`：

```toml
version = "159.0.8154.59"
checked_at = "2026-12-12"
source = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json"

[sha256]
linux64 = "<待工程师从 CfT JSON 附带的 digest 或本地下载后复算填入>"
win64   = "<同上>"
```

### 6.4 `budgets.toml`（新增）

```toml
[meta]
updated = "2026-12-12"
basis = "PRD-2026-12-12-01 §5.3；阈值按实测留 10–15% 余量"

[budgets]
critical_css_gzip_kb = 25        # 首屏关键 CSS（fonts-latin + tokens/base/layout/components/a11y/littlefoot）
total_css_gzip_kb = 70
js_gzip_kb = 45
requests_per_page = 32           # 不含按需字体分片
first_visit_font_kb = 300
install_artifact_kb = 8192       # math=false 的安装侧站点产物
demo_artifact_kb = 26624         # 演示站产物（现状 24 MB）
build_ms_local = 2000
build_ms_ci = 10000

[perf.mobile]                    # 4× CPU + Slow 4G
lcp_ms = 2500
cls = 0.02
tbt_ms = 200

[perf.desktop]
lcp_ms = 1200
cls = 0.02
```

求值规则：`sepctl budgets` 读 `sepctl metrics --format json` 的结果逐项比对，超限即 `1`；输出表格含"实测 / 阈值 / 余量%"三列。阈值允许 `null` 表示"只报告不判定"（用于尚未稳定的指标，避免一开始就红）。

### 6.5 `tests/browser/allowlist.toml` 与 `tests/links/allowlist.toml`

```toml
# tests/browser/allowlist.toml
# 每条必须同时有 reason、issue、expires；缺任一项 → 解析失败（退出 4），不允许"匿名豁免"。
[[allow]]
target   = "reading"                 # local | demo | reading
page     = "/en/demo/entry/"         # 精确路径或 "*"
viewport = "*"                       # "*" 或 "375x667"
theme    = "*"                       # light | dark | *
kind     = "console"                 # console | exception | network | log | axe
match    = "Refused to execute inline script"   # 子串匹配，不是正则（避免转义地狱与 ReDoS）
rule     = ""                        # kind=axe 时填规则 id（如 "color-contrast"）
reason   = "GitHub Pages 注入的 404 处理脚本，源码不可改"
issue    = "https://github.com/taophilosophy/zola-sep/issues/123"
expires  = 2027-03-01                # TOML 日期；过期即失效
```

```toml
# tests/links/allowlist.toml
[[allow]]
host    = "doi.org"                  # 按 host 豁免比按 URL 更稳（URL 会变）
status  = [403, 429]                 # 只豁免这些状态码；其它仍算失败
reason  = "Crossref 对 HEAD 请求返回 403"
expires = 2027-06-01
```

### 6.6 `theme-contract` 的比对算法

**明确不用正则蛮力。** 分三层，每层都是"先切结构、再在结构内匹配"：

```
输入：theme.toml 文本、templates/**/*.html、README.md
输出：Vec<Finding{code, key, file, line, expected, actual}>

第 1 层 —— 剥除不可见内容（顺序重要）
  1) 删除 Tera 注释块      {# ... #}（跨行）
  2) 删除 Tera 输出表达式  {{ ... }}        ← 里面的 sep_cfg 引用不算"读取"
  3) 保留 Tera 语句块      {% ... %}        ← 唯一需要解析的部分
  每步记录被删除区间的行号偏移，保证最终报告的行号是原文行号。

第 2 层 —— 语句级抽取（不做 Tera 语法树）
  for 每个 .html 文件:
    for 每个 {% ... %} 语句 S（含行号）:
      keys_in_S = 匹配 (?x)
          (?:sep_cfg|sep_defaults)\.([a-z][a-z0-9_]*)
        | config\.extra\.sep\.([a-z][a-z0-9_]*)
      for 每个 (prefix, key) in keys_in_S:
        读取 = 位置(prefix.key)
        // 只在该位置"之后、下一个 sep_cfg./sep_defaults./语句结束"之间找默认值
        window = S[pos(读取) .. 下一个同前缀引用 或 S 结束]
        default = 第一个 default\s*\(\s*value\s*=\s*(<literal>)  in window
        literal = toml::from_str("v = " + <literal>) -> Value    // 复用 TOML 解析器，天然支持 true/false/"str"/[2,3]
        若 prefix == sep_defaults → 记为 (定义, key, literal)
        否则                      → 记为 (使用, file, line, key, default?)

第 3 层 —— sep.setting 组件调用
  在语句 S 里匹配：
     sep\.setting\s+[^%]*?key\s*=\s*"([a-z_]+)"[^%]*?fallback\s*=\s*(?:"true"|"false"|sep_defaults\.([a-z_]+)(?:\s*\|\s*as_str)?)
  取 (key, fallback 字面量 或 引用的 sep_defaults 键)。

校验规则
  E01 模板读取了 [extra.sep] 里没有声明的键（不含 i18n 这个表）
  E02 [extra.sep] 声明了但没有任何模板读取（死键）—— 需 allowlist（初始为空）
  E03 sep_defaults.<k> 与 [extra.sep].<k> 类型或字面量不一致
  E04 [extra.sep] 里存在 sep_defaults 没有的键，或反之（键集必须相等，i18n 除外）
  E05 sep.setting 的 fallback 字面量与 sep_defaults.<k> 不相等（防有人回填硬编码）
  E06 [extra.sep] 出现 schema 白名单外的键（防拼错，如 pagefnd）
  E07 README 配置表（`| \`<key>\` |` 形式的表格首列）的键集 == [extra.sep] 键集；
      README 允许额外出现 outline_level 作为别名说明，以 allowlist 表达
  E08 出现动态键 sep_cfg[expr] 或 config.extra.sep[expr] → 报"无法静态校验"并要求登记
```

误报处理（这是本算法唯一的软肋，必须写清）：

| 误报源 | 处理 |
| --- | --- |
| `{# ... #}` 注释里的示例（本仓大量存在） | 第 1 层剥除；这是最容易被忽略的误报源 |
| `{{ sep_cfg.x }}` 直接输出 | 剥除后不算"读取"。规则：**只把 `{% %}` 语句里的引用算读取**，`{{ }}` 里的引用由 E09 单独报"直接输出未声明键"（不阻断，warn） |
| `fm.aside \| default(value=sep_cfg.aside \| default(value=true))` 嵌套 | "取 key 之后窗口内第一个 `default(value=`"的规则天然取到 `true`，而非外层 `fm.aside` 的默认值。窗口截止到"下一个同前缀引用"，所以嵌套的第二层也能各自取到 |
| `sep_cfg.outline is defined` 后跟 `{% set outline = sep_cfg.outline %}` | 无 `default` ⇒ `default = None`，E01/E02 之外不判定；`outline`/`outline_level` 的别名关系由 E07 的 allowlist 明确登记 |
| `config.extra.sep.integrity`（`head-assets.html:4` 的旁路写法） | 第 2 层同时匹配 `config.extra.sep.` 前缀，归一到同一个 key，不误报 E01 |
| 模板被 caller override（`scripts.html` 的 `integrity_on is defined` 模式） | 这类是"局部变量注入"，不是配置键；`{% if integrity_on is defined %}` 的 `integrity_on` 不匹配 `(sep_cfg\|sep_defaults)\\.` 前缀，天然不入表 |
| Tera 字符串里出现 `sep_cfg.` 字面量（文档示例） | 第 2 层匹配会命中。处理：匹配前把语句内的 `"..."`/`'...'` 字符串内容替换为同长度占位（保留行号），再抽取 |

### 6.7 `snapshot` 的等价性

原规则逐条移植，改动为零：

| 项 | 原实现 | Rust 实现 | 等价性风险 |
| --- | --- | --- | --- |
| 匹配方式 | `re.search(PATTERN, text, re.S)` → **文档序第一个匹配**，`.*?` 惰性 | `regex::Regex::new(&format!("(?s){pat}"))` + `.find(text)` | `\s` 在 Python（unicode）与 Rust regex（unicode 默认）语义一致；`[^"'\s>]+` 一致。**无差异** |
| 片段键 | `csp`/`theme_init`/`topnav`/`sidebar`/`toc`/`entry_meta`/`doc_footer`/`footer` 共 8 个，4 个用例各取子集 | 全部照抄，硬编码在 `core::snapshot::CASES` | —— |
| 归一化 | 4 条顺序 `re.sub`：URL→`URL`、`?h=[0-9a-f]+`→`?h=HASH`、`datetime`、`integrity` | 同顺序 `Regex::replace_all` | 顺序不可调换（`integrity` 里有 `sha384-`，URL 规则不会误伤） |
| 序列化 | `fragment.strip() + "\n"` | `format!("{}\n", f.trim())` | Python `str.strip()` 与 Rust `str::trim()` 都以 Unicode 空白为界；本仓快照无 NBSP，**实测确认而非推理** |
| 拼装 | `f"<!-- {key} -->\n{frag}"`，块间 `"\n".join` | 同格式 | 任一字符不同都会让 4 个快照全红，因此**等价性判定就是"4 个快照零 diff"** |
| `--update` 写盘 | `write_text(..., newline="\n")` | `fs::write` 写 LF 字节 | `.gitattributes` 是 `eol=lf`，但工作树在 Windows 上仍是 CRLF？——**否**，`eol=lf` 意味着检出即 LF。仍要显式写 `\n` |
| 失败输出 | `difflib.unified_diff` | `similar::TextDiff::unified_diff()` | 仅人读，不参与判定 |
| 环境变量 `SEPSNAP_PUBLIC` | 可指向替代产物目录 | `--public DIR`（并保留 `SEPSNAP_PUBLIC` 作为兼容） | 兼容保留，因为 README 有提 |

**等价性验证步骤（进 T04 验收）**：

```bash
# 1) 用旧脚本重写一份快照到临时目录
cp -r tests/snapshots /tmp/snap-before
python3 /tmp/legacy-gate/snapshot.py --update          # 指向同一 public/
diff -r /tmp/snap-before tests/snapshots && echo "旧脚本幂等"
# 2) 用新命令重写，比对两次结果
cargo run --locked -p sepctl -- snapshot --update
git diff --exit-code tests/snapshots && echo "新旧等价"
```

`git diff --exit-code` 为 0 即等价性成立；不为 0 时 diff 本身就是缺陷报告。

### 6.8 其余迁移的等价性口径

| 脚本 | 等价标准 | 命令 |
| --- | --- | --- |
| `check-site.py` | 对 6 个输入的通过/失败**判定与退出码**一致：`sep-site.toml`（通过）、F7/F13 的坏文件（失败）、类型错文件（失败）、缺文件（失败）、非 `.toml` 后缀（失败）、含 `..` 路径（失败） | 见 `TASKS.md` T03 |
| `check-i18n.sh` | 键数 64、引用 56、warn 2 条（`nav_library`、`nav_zola`）三个数字一致；故意删一个键后两版都失败且条数一致 | T03 |
| `verify-third-party-lock.py` | 12 组全 `ok`；把 `static/js/littlefoot.js` 改一个字节后两版都失败，且报同一组名 | T04 |
| `tools/audit` | 31 HTML / 0 错误 / 0 告警；注入缺失 alt 与重复 id 后两版报同类 | T05 |
| `fixture-build.sh` + `jsonld-fixture.sh` | §3.3 的四步法 | T06 |

---

## 7. 任务分解

详见 `TASKS.md`（20 个任务，5 个工作包）。依赖图：

```mermaid
graph TD
  T01[T01 工作区与 CLI 骨架] --> T02[T02 gates.toml + 可复用 workflow]
  T01 --> T03[T03 check-site + i18n]
  T01 --> T04[T04 snapshot + lock]
  T01 --> T05[T05 audit 并入 core]
  T01 --> T06[T06 fixtures + jsonld]
  T01 --> T07[T07 install-check + prune]
  T03 --> T08[T08 theme-contract + theme.toml 修正 P0-05]
  T01 --> T09[T09 metrics + budgets P1-12]
  T01 --> T10[T10 浏览器: 服务器+启动+preflight]
  T10 --> T11[T11 浏览器: 事件采集+就绪判定]
  T11 --> T12[T12 浏览器: axe + allowlist + 报告]
  T12 --> T13[T13 浏览器: 性能+视口主题矩阵+失败注入]
  T01 --> T14[T14 语法高亮 P1-11 D5]
  T01 --> T15[T15 fonts.css 拆分 P1-08 + a11y 补全 P1-09]
  T02 --> T16[T16 CI 收尾: 三腿对齐+Windows preflight+compat]
  T03 --> T16
  T06 --> T16
  T09 --> T16
  T13 --> T16
  T14 --> T16
  T15 --> T16
  T16 --> T17[T17 文档同步 README/CONTRIBUTING/SECURITY/MIGRATION-3.0]
  T01 --> T18[T18 主站去 Bun 方案文档 只写文档]
  T17 --> T19[T19 清理 scripts/ + 零 python/bash 门禁 + 2.0.0]
  T07 --> T19
  T08 --> T19
  T01 --> T20[T20 挂点骨架 links + reuse]
```

`T20` 无后继依赖，可与任意任务并行；`T17→T19` 是有意保留的唯一强尾部依赖（先改文档再删脚本，避免中间态文档指向不存在的文件）。

---

## 8. 风险与缓解

| # | 风险 | 触发器 | 缓解 | 兜底 |
| --- | --- | --- | --- | --- |
| 1 | **Windows 上 chromiumoxide 不可用** | preflight `status=unavailable`；或 `windows-registry` 探测失败 | Windows 腿只跑 preflight，不进主门禁；preflight 落盘 `probed_paths` 供诊断 | 结论是"Windows 无浏览器证据"，由 linux 腿兜底；此结论写进 `COMPATIBILITY.md` |
| 2 | Chrome for Testing 下载体积/超时（~150 MB zip） | 首次冷缓存、镜像抖动 | `actions/cache` 按版本号缓存解压后目录；sha256 校验保留；失败重试 1 次 | 回退到 runner 预装 Chrome（`--chrome-path` 自动探测），并在报告 `environment.chrome_path` 里如实记录，报告顶部标注 "chrome source: runner" |
| 3 | 本地静态服务器 MIME 错 | 字体/wasm 报 console error，但其实是服务器问题 → 假红 | 手写 MIME 表 + `mime_fallbacks` 数组 + 负向测试；任何 fallback 非空即失败 | 若某个合法扩展名被漏，加入表 + 单元测试，不允许在 allowlist 里豁免 MIME 失败 |
| 4 | **Pagefind 索引未生成导致搜索 404 污染报告** | `public/pagefind/pagefind.js` 不存在时 `browser --target local` 会报 404 | `browser --build` 自动按序执行 `zola build` → `pagefind --site <dir>`；`pagefind` 缺失时**直接失败并提示命令**（不静默跳过） | `--no-pagefind` 显式关闭搜索断言，报告里 `pagefind_enabled=false`，CI 不允许用这个开关 |
| 5 | MathJax 首次渲染慢 → 就绪超时误判 | `/demo/math/` 页在 CI 节流下 >8 s | `waitFor` 用 "MathJax 完成 **或** `.sep-math svg` 出现"，上限 8 s；性能采样时 MathJax 页单独一轮、不与其他人共用并发 | 超时记为 `readiness_timeout` 而不是 `network/console` 失败，报告里单列，便于区分"页面慢"与"页面错" |
| 6 | `fixtures` 迁移语义漂移 | 断言条数变少、`!grep` 语义被写成 `contains` | §3.1 表即契约；§3.3 四步对照法；每个 case 的断言编号固定（`F8-④`），失败信息必须带编号 | 对照期间旧脚本留在 `/tmp` 不删，直到 T19 清理任务确认新命令全绿 |
| 7 | `cargo` 首次编译吃掉 CI 时长 | `Cargo.lock` 变更后的第一个 PR | rust-cache 按腿分键；`cargo build` 先跑一次再进 matrix；browser feature 只在一条腿启用 | 允许单次冷跑 ~8 min（仍在 N-01 内）；若超，把 fixtures 拆到独立 job 并行 |
| 8 | `theme-contract` 误报 | 注释块、`{{ }}`、局部变量注入、字符串字面量 | §6.6 的六条误报处理；每条规则都有对应单测；E09（`{{ }}` 直出）降级为 warn | 允许 `--allowlist` 登记，但 allowlist 文件本身受门禁审查（每条要写 reason） |
| 9 | `snapshot` 因语法高亮/a11y 改动全红 | T14/T15 改了 head 与结构 | 这些改动**预期**导致快照变更：T14/T15 的验收里包含 `snapshot --update` 并 `git diff` 人工复核，不允许不更新就提交 | 复核 diff 只应出现 `giallo-*.css` 的 link 与 a11y 结构变化；出现别的就是回归 |
| 10 | 动态 matrix 让某条 gate 被静默漏跑 | 有人把 `legs` 写错 | `sepctl gates --diff-legs` + CI 断言差异 == `{browser}`；`gates.toml` 每条 gate 必须有 `timeout_min` | 加一条"meta gate"：`sepctl gates --verify` 断言 gate 数与预期常量相等 |
| 11 | CSP 违规只在 `Log` 域 → 漏采 | 只订阅了 `Runtime` | §4.3 明确要求 `Log.enable` + `csp-violation.html` 负向测试断言 `console` 数组为空 | 负向测试进 T12 验收，跑不过说明采集不完整 |
| 12 | `ERR_ABORTED` 规则写反（放过了真失败） | 两遍后处理实现错 | `aborted_never_succeeded` 规则 + 单测（伪造两组事件序列） | 报告里 `aborted_ignored` 与 `failures` 都落盘，人可复核 |

---

## 9. 与 PRD / 决策的冲突与建议修改

以下 10 条需要主理人确认；未确认前，`TASKS.md` 按本文口径执行（因为照 PRD 字面执行会产生坏结果）。

**9-1（D11 细化）Chrome for Testing 的来源改为"CI 显式下载 + 钉 sha256 + `--chrome-path`"，不用 `chromiumoxide_fetcher`。**
`fetcher` 特性会拉进 `chromiumoxide_fetcher` + `zip` + TLS 后端；其是否校验下载物哈希在文档里没有说明，我们不能把供应链校验建立在未核实的行为上。改用与 Pagefind 一致的做法：版本 + 每平台 sha256 钉在 `tests/vendor/chrome/cft.lock.toml`，CI 校验后解压进缓存目录。D11 的**意图**（本地与 CI 用同一版本、缓存该下载）完全保留。

**9-2（P0-05 ③ 修正）模板侧默认值不能删，改为"单点副本 + 机械一致性门禁"。**
理由见 §6.2.1：删掉模板默认值会让"复制模板"用法退化，而 P0-05 的验收 ③ 要求该用法与装主题行为一致。替代方案保持"不再散落 14 处"的收益。

**9-3（P1-11 与 P0-01 冲突）`audit --expect-integrity` 必须给 Zola 生成的高亮 CSS 开例外。**
`giallo-light.css`/`giallo-dark.css` 由 Zola 写下到输出根，模板无法 `get_hash`，因此拿不到 `integrity`。P1-11 与"本地样式表必须带 integrity"直接冲突。建议在 `audit` 内置 3 个文件名的白名单并在 README 说明理由；不放进外部配置，防止白名单被扩大。

**9-4（P1-08 与 D6 冲突）D6「不做 CSS/JS 拼接」优先，PRD P1-08 的 ②③ 作废。**
PRD P1-08 要求"8 个 CSS 拼成 1 个、12 个脚本合并为 ≤5"，与 D6「不做拼接，保持源文件即产物」直接矛盾。按 D6 执行，只保留：`fonts.css` 拆分（关键路径 ≤ 25 KB gzip）+ 请求数/字节预算门禁。工程上把"关键路径"从 8 个减到 7 个（`fonts.css` → `fonts-latin.css`，CJK 异步），其余靠预算约束，不引入拼接产物。

**9-5（§5.1 组合数修正）明暗双主题用 `?theme=` 单路驱动，`prefers-color-scheme` 只做 16 次附加断言。**
PRD 写"`?theme=` 与 `Emulation.setEmulatedMedia` 双路验证"，若两者都进全矩阵会变成 31×6×2×2；实际信息量不变。建议：主矩阵用 `?theme=`（31×6×2 = 372 不变），另加 8 页 × 2 视口 = 16 次"无参跟随系统"断言（含 dark 与 light 各半）。总数 388，仍落在 5 min 内。

**9-6（本地产物 base_url 陷阱，PRD 未覆盖）`browser --target local` 必须用 `http://127.0.0.1:<port>/` 重新构建产物。**
仓库 `zola.toml` 的 `base_url` 是 `https://taophilosophy.github.io/zola-sep/`，`get_url` 会输出**绝对 URL**。实测证据（本机 `public/index.html`）：
`href="https://taophilosophy.github.io/zola-sep/css/tokens.css?h=…"`、`src="https://taophilosophy.github.io/zola-sep/js/theme-init.js?h=…"`。
若直接服务现有 `public/`，浏览器会去**真的线上站点**取 CSS/JS/字体——本地 HTML + 线上资源的混合测试，既测不到本地改动，还会因跨源/缓存产生假红假绿。因此 `--build` 语义定为：`zola build --base-url http://127.0.0.1:8899/ --output-dir <tmp>/public` → `pagefind --site <tmp>/public` → 在 8899 端口服务。端口固定、不自动漂移（端口变了 base_url 就失效）。

**9-7（P0-03 措辞）"`log/info/debug` 计数必须为 0"应只对**本仓脚本**成立，且要区分 `Log.entryAdded` 的 `deprecation`/`violation` 类。**
Chrome 自身会产生 `deprecation` 级 `Log` 条目（如 `light-dark()` 相关的旧语法提示），这不在我们控制范围内。建议判定表改为：`Runtime.consoleAPICalled` 的 `log/info/debug` = 0（硬）；`Log.entryAdded` 只对 `level == "error"` 与 `source ∈ {security, javascript}` 硬判定，`source == "deprecation"` 只报告。

**9-8（删 `scripts/` 的连带影响，PRD 未覆盖）主阅读站 `package.json` 的 `check` 直接调用 `themes/zola-sep/scripts/check-site.py`；删脚本会让主站本地 `bun run check` 立即失效。**
D3 说主站源码本轮不动，因此这条无法在本轮修复。建议：① `TASKS.md` 的 T18（主站去 Bun 方案文档）把"把 `check` 改指 `cargo run --manifest-path themes/zola-sep/tools/sepctl/Cargo.toml -- check-site sep-site.toml`"列为该改造的第一动作；② 本仓 `MIGRATION-3.0.md` 明写"下游若调用 `scripts/*`，请改调 `sepctl` 对应子命令，映射表见附录"；③ `CHANGELOG.md` 2.0.0 段落把"删除 `scripts/`"列为**破坏性变更**（不只是内部重构）。

**9-9（P0-02 验收措辞收窄）`git grep -nE -e node -e npm -e bun tools/` 会误命中 `node_modules`、`text node`、注释里的 "Node"。**
建议改为：`rg -n --glob '!**/target/**' -e '\b(npm|npx|bun|playwright)\b' -e 'node_modules' tools/ .github/ | wc -l == 0`，另加一条正例：`rg -n 'node' tools/ | rg -v '内部节点|DOM 节点|node_modules'` 需人工确认为空。断言要能表达"零 Node 运行时"，不能靠"零 'node' 子串"。

**9-10（PRD 未发现的门禁与文档不一致）`check-site` 对 `analytics.service` 大小写敏感，而主题文档与模板都是大小写不敏感。**
事实：`scripts/check-site.py:130` 是 `value["service"] not in ("google",)`（严格小写）；`templates/partials/analytics.html:5` 的注释明确写「省略时按 google 处理，**大小写不敏感**」，`:22` 用 `| lower` 实现；`fixture-build.sh` 的 F4c 用例用的正是 `service = "Google"` 且期望渲染成功。即：**文档承诺的行为会被自家门禁拒绝**，这是 PRD §2.2 那一类"契约不自洽"的第 4 处，只是不在 P0-05 的列举里。
建议 `sepctl check-site` 采用大小写不敏感（与文档、模板、夹具三方一致），并在 `CHANGELOG` 2.0.0 记为一处**放宽**（原来会失败，现在通过），而不是悄悄改。不要把 F4c 改成小写——那等于为了迁就缺陷去改测试。

---

## 10. 待核实清单（交给工程师，实现时用命令确认，不要照抄本文件）

| # | 待核实项 | 核实命令 / 方法 |
| --- | --- | --- |
| 1 | chromiumoxide 0.9.1 是否提供 `Page::add_script_to_evaluate_on_new_document` 一类封装 | `docs.rs/chromiumoxide/0.9.1/chromiumoxide/page/struct.Page.html` 全文搜索 `add_script`；若无，直接用 `page.execute(AddScriptToEvaluateOnNewDocumentParams::default().with_source(js))` |
| 2 | `Page::event_listener::<T>()` 的确切签名与返回类型（`impl Stream`） | 同上，搜 `event_listener` |
| 3 | Zola 0.23.6 是否消费 `SOURCE_DATE_EPOCH` | 同一 commit 连续两次 build + `metrics --manifest` 比对（§5.6） |
| 4 | CfT 159.0.8154.59 的 linux64/win64 zip sha256 | CfT JSON 的 `downloads` 不含 digest 时，下载后本地复算（一次即可，之后钉进 `cft.lock.toml`） |
| 5 | `axe.min.js` 653,780 B 的哈希与 npm tarball 内文件一致 | `npm pack axe-core@4.14.1 && tar -xzf … && sha256sum package/axe.min.js`（npm 命令只在**核实**时用，不进 CI；仓库内不产生 `node_modules`） |
| 6 | `taiki-e/install-action` 是否收录 `zizmor`/`actionlint`（P1-03 后续，本轮不做） | `taiki-e/install-action` 的 README 工具表 |
| 7 | Zola `--output-dir` 参数在 0.23.6 的实际拼写 | `zola build --help` |
| 8 | `git submodule add` 对本地路径需 `protocol.file.allow` | `git version`（≥2.38 默认禁止 file 协议）→ 用 `git -c protocol.file.allow=always submodule add …` |
