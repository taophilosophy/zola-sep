# 主题与部署工具链安全审计（2026-12-09）

- 审计对象：
  - 主题 `zola-sep`：`09942f2` + 本轮工作树修复；
  - 部署壳仓 `taophilosophy.github.io`：`d1ae95e` + 本轮工作树修复；
  - 部署期 SEP-CN 执行面：`docs` 子模块 `3545242b`（`sep-core` 残留扫描与 `.cargo/config.toml`）。
- 方式：人工读码为主，定点 PoC 与门禁复跑；未调用 Mimosa / Sonar / semgrep / claude-security。
- 结论：未发现可直接远程利用的高危漏洞。修复 3 项中危（URL scheme 走私、Pagefind 供应链校验、构建器输出路径越界）与 3 项低危／治理项；另有 1 项内容侧部署阻塞（非安全）与若干已接受残余风险。
- 本轮所有改动**未提交、未推送**；线上部署未被触发。

## 1. 范围与排除

已审计：

- 主题：`templates/**` 29 件、自写与第三方 `static/js/**` 15 件、CSS 8 件、`scripts/**` 6 件、`theme.toml`／`sep-site.toml`／`zola.toml`、`THIRD-PARTY.lock`、两部工作流、dependabot、SECURITY 文档。
- 壳仓：`builder/src/{main,toc,toc_build}.rs`、`builder/tests/security.rs`、`tools/{poll-upstream.sh,linkcheck.py,metrics.py}`、`deploy.yml`／`quality.yml`、`package.json`／`bun.lock`、`.gitmodules`、站点配置。
- SEP-CN：仅部署期被执行的 `sep-core` 命令（`check render-artifacts`）、工作区 Cargo 配置与工作流权限面。

排除：

- `static/mathjax/**`、`littlefoot.js`、`medium-zoom.min.js` 的逐行语义；只核版本、来源、哈希、出站行为与 CSP 交互。
- 字体字形本身；只核魔数、许可、锁值。
- SEP-CN 内容正文与翻译质量；内容仓整体不在本轮范围。
- GitHub 平台内部实现与 Pages CDN 行为；只核可观测响应头与官方能力边界。
- 未做模糊测试、外部渗透测试或生产环境利用尝试。

## 2. 方法与标准依据

- OWASP ASVS 5.0.0（配置、认证、访问控制、注入、文件资源、通信安全章目）与 OWASP WSTG 分层检查表。
- GitHub Actions 安全加固（官方文档，2026-12-09 抓取）：第三方 action 钉全长 commit SHA；`GITHUB_TOKEN` 最小权限；避免 `pull_request_target` 检出不可信代码；`${{ }}` 上下文注入防护（用环境变量中转）；`pull_request_target`／`workflow_run` 风险。
- SLSA v1.0：产物来源与摘要校验；OpenSSF Scorecard 的 Pinned-Dependencies、Dangerous-Workflow、Token-Permissions 维度。
- W3C CSP Level 3：meta 形式不支持 `frame-ancestors`／`report-uri`／`sandbox`；MDN `script-src`：`javascript:` 与内联事件处理器属于内联脚本，缺 `'unsafe-inline'` 时被拦截。
- Tera 官方文档：默认 HTML 自动转义、沙箱化执行（无文件系统／命令执行 API）；`load_data` 仅由 Zola 提供。
- GitHub Pages 官方文档：静态托管，无服务端代码；页面未提供自定义响应头能力（实测响应头见 §5）。
- 既往审计：`SECURITY-AUDIT-2026-12-08.md` 的 F-1 至 F-13 逐项复核；Vercel 链已移除，F-1／F-3／F-5／F-9 的对象不再存在，F-3 的“响应头”能力在 GitHub Pages 上不可用，故以残余风险重列。

## 3. 威胁模型

- 可信：主题模板、`zola.toml`、`sep-site.toml`、内容 front matter、`i18n/`（主题 README“信任边界”已声明）。
- 可能更宽的作者群：页面与分区正文；正文允许原始 HTML，等价于允许任意 HTML，需内容流程侧约束。
- 自动信任链：`docs` 与 `themes/zola-sep` 的 `main` 上游提交会被壳仓轮询后自动部署，无需人工复核。
- 资产：站点产物完整性、构建 runner、`GITHUB_TOKEN`、读者浏览器；构建环境不含部署密钥，部署 job 仅持 `pages: write` 与 `id-token: write`。

## 4. 发现清单

| ID | 级别 | 位置 | 问题 | 状态 |
| ---- | ---- | ---- | ---- | ---- |
| SEC-01 | 中 | `scripts/check-site.py`、`templates/components/{util,sidebar-data}.html` | URL 控制字符走私可绕过 scheme 白名单 | 已修复 |
| SEC-02 | 中 | 壳仓 `deploy.yml`、主题 `pages.yml` | Pagefind 二进制与 `.sha256` 同源获取，属 TOFU 供应链校验 | 已修复 |
| SEC-03 | 中 | 壳仓 `builder/src/main.rs`、`toc_build.rs` | 构建器输出路径 containment 缺口与 section 标题／别名 TOML 注入面 | 已修复 |
| SEC-04 | 低 | 主题 `THIRD-PARTY.lock`、`scripts/verify-third-party-lock.py` | `medium-zoom.min.js` 未纳入第三方锁 | 已修复 |
| SEC-05 | 低 | 主题 `ci.yml` | 产物审计器未用 `--locked`，依赖解析可漂移 | 已修复 |
| SEC-06 | 低 | 壳仓 `deploy.yml` 构建 job | checkout 凭据默认持久化到工作区 | 已修复 |
| SEC-07 | 低（残余） | GitHub Pages 响应头、`partials/csp.html` | 无 `frame-ancestors`／X-Frame-Options／Referrer-Policy；meta CSP 不能补 | 已接受，建议代理层 |
| SEC-08 | 低（残余） | 壳仓 `deploy.yml` G29 步骤 | 自动更新的 docs 子模块代码在构建 job 内被 `cargo run` 执行 | 已接受，建议钉二进制 |
| SEC-09 | 部署阻塞（非安全） | 内容仓 `zh/qian-yan/ri-zhi-yu-bian-ji-gui-hua-1.md:113` | 裸 `[^key]` 触发 G29 渲染残留硬门 | 已修复：`f0a8111ce` 改代码体；Rust G29 A/B 复验 0 命中 |
| SEC-10 | 信息 | `theme.toml`、MathJax、`sidebar_source`、搜索、Pages ACAO | CSP 注释与实现不一致、上游 CDN 默认、DOM 采纳信任边界等 | 注释已修，其余已接受 |

严重度：高＝远程可利用或 RCE；中＝需上游／配置条件或削弱全站防线；低＝局部、需写权限或可误导；信息＝加固建议或已缓解项。

### SEC-01 [中] URL 控制字符走私绕过 scheme 白名单（已修复）

位置：`scripts/check-site.py:40`、`templates/components/util.html:36`、`templates/components/sidebar-data.html:43`。

证据（修复前，PoC 实测）：

```toml
github = "java\tscript:alert(document.domain)"
[[nav]]
url = "java\tscript:alert(1)"
```

`python3 scripts/check-site.py` 输出“校验通过”并 exit 0；Zola 模板输出的 `href` 保留制表符。浏览器 URL 解析会剥除 ASCII 制表符／换行，点击后等价于 `javascript:`。

影响：主题分发给未启用 CSP 的第三方站点时，构成存储型 XSS（站点身份配置若来自较宽来源）；SEP 生产站 `csp = true`，`script-src 'self' 'wasm-unsafe-eval'` 缺 `'unsafe-inline'`，可拦截 `javascript:` 导航，故生产站为纵深缓解而非无风险。

修复：

- `check-site.py` 在任何 scheme 判断前拒绝首尾空白与 ASCII 控制字符（`< 0x20` 与 `0x7F`）。
- `nav_href` 与 `sidebar_href` 改为 scheme 允许清单（`http(s)`／`mailto`／`tel`／相对路径／`//`），并拒绝 `[[:cntrl:]]`；不再依赖易被绕过的危险前缀清单。
- `fixture-build.sh` 新增 13 号用例（nav 控制字符走私），并在 12 号用例增加 `sidebar.json` 的 `java\tscript:` 条目；断言 check-site 拒绝且产物不含 `script:alert`。

修复后验证：`bash scripts/fixture-build.sh` 通过；同一 PoC 的 `check-site.py` 输出“github 不得含控制字符（会绕过 scheme 检查）”并 exit 1。

### SEC-02 [中] Pagefind 校验和与二进制同源（已修复）

位置：壳仓 `.github/workflows/deploy.yml:152`、主题 `.github/workflows/pages.yml:54`。

证据：修复前两条工作流都从同一 GitHub Release 下载 tarball 与 `.sha256`，再 `sha256sum -c`。若上游发布资产或账号被篡改，攻击者可同时替换两者，校验通过；随后二进制在构建 job 内执行。

影响：构建期任意代码执行（构建 job 仅 `contents: read`，不持部署密钥），可篡改 Pages 产物、读取工作区与公共仓库内容；属供应链完整性缺陷。

修复与独立复算：

- 在两条工作流内钉死 `pagefind_extended-v1.6.0-x86_64-unknown-linux-musl.tar.gz` 的 SHA-256：
  `20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07`。
- 来源核验三重一致：GitHub API release asset `digest`、2026-12-09 实际下载的 7,463,612 字节资产本地 SHA-256、官方 `.sha256` 文件内容。
- `curl` 增加 `--proto '=https' --proto-redir '=https'`，禁止重定向降级到明文。
- 升级版本时必须同步换钉值；钉值不符即 fail-closed。

残余：Zola 仍由 `taiki-e/install-action` 按版本安装，信任已钉 SHA 的 action 与上游 release；Rust toolchain 走滚动 stable（Q5 C 裁定）。

### SEC-03 [中] 构建器输出路径越界与 front matter 注入面（已修复）

位置：壳仓 `builder/src/main.rs:204`、`:659`、`:892`、`:995`、`builder/src/toc_build.rs:110`。

证据（代码路径 + 单测）：

- `guarded_output` 只校验 `--out`／`--static` 根目录；逐文件写出的 `dir_rel` 来自 `rel.parent().to_string_lossy().replace('\\', "/")`。
- Linux 允许目录名包含反斜杠；目录名 `..\..\escaped` 会被转成 `../../escaped`，`write_sections` 的 `out.join(dir)` 即写出 `content/` 之外（可写到壳仓根、`docs/` 子模块等），文件名固定为 `_index.md`。
- section 标题用 `title.replace('"', "\\\"")` 手工转义，未处理反斜杠／换行；`aliases = ["/zh/{dir}/"]` 直接拼接目录名，均可破坏或注入 TOML front matter。
- TOC 文件名 `toc.doc.{volume}.{lang}.json` 中的 `volume` 同样来自目录名。

影响：需要内容仓提交权限（或上游 docs 账户失陷）。可造成构建期任意目录的 `_index.md` 写入、内容仓工作树被回写、生成页面 front matter 被注入；不构成直接 RCE，但属构建完整性与供应链问题。

修复：

- 新增 `safe_output_dir`：只接受普通相对组件，拒绝绝对路径、`.`／`..`、反斜杠与控制字符；`write_sections` 在写盘前强制校验。
- `walk_dir` 与 `copy_dir` 对文件名／目录名拒绝反斜杠与控制字符，从源头关闭 `replace('\\', "/")` 的歧义。
- section 标题改用 `toml_string`，`aliases` 同样经 `toml_string`；TOC 卷名增加 `safe_volume` 校验。
- 新增回归：
  - `builder/src/main.rs` 单测 `rejects_section_dir_escape`、`section_title_is_toml_escaped`；
  - `builder/src/toc_build.rs` 单测 `rejects_unsafe_volume_names`；
  - `builder/tests/security.rs` 的 `rejects_backslash_directory_name`（`cfg(unix)`，Windows 本机跳过，Linux CI 执行）。

验证：`cargo fmt --check`、`cargo clippy --all-targets -D warnings` 通过；`cargo test` 39 个单测 + 6 个集成测试通过（Unix 专属用例待 CI）。全量构建 4,858 页成功。

### SEC-04 [低] `medium-zoom` 未纳入第三方锁（已修复）

位置：`static/js/medium-zoom.min.js`、`static/js/medium-zoom.LICENSE.txt`、`THIRD-PARTY.lock`。

证据：文件头声明 `medium-zoom 1.1.2 | MIT`，但 `THIRD-PARTY.lock` 的组只有 MathJax／SRE／littlefoot／字体；构建器新增的缩放脚本可被替换而不被 CI 发现。

修复与来源核验：

- 下载 npm 包 `https://registry.npmjs.org/medium-zoom/-/medium-zoom-1.1.2.tgz`，`dist/medium-zoom.min.js` 与 `LICENSE` 的 SHA-256 与仓库文件逐一相同（`a2cfa9f6…a1a2`、`166ba718…03fb`）。
- 新增 `medium-zoom` 锁组（2 文件，聚合 `734cd3e2…6e82`），`NOTICE` 与 README 信任边界表同步补列。
- `python3 scripts/verify-third-party-lock.py` 11 组全部通过。

### SEC-05 [低] 主题 CI 产物审计未用 `--locked`（已修复）

位置：主题 `.github/workflows/ci.yml:50`。

修复前 `cargo run --manifest-path tools/audit/Cargo.toml` 允许按 semver 重新解析依赖；虽然 `Cargo.lock` 存在，CI 不保证使用。已改为 `cargo run --locked …`，与 `pages.yml` 一致。

### SEC-06 [低] 壳仓构建 job checkout 凭据持久化（已修复）

位置：壳仓 `.github/workflows/deploy.yml:134`。

构建 job 不需要写权限，但 checkout 默认把 token 写入工作区 `.git/config`，后续步骤（构建器、docs 子模块代码、Pagefind）可读取。已加 `persist-credentials: false`。`sync` job 需要 `git push`，保留默认凭据属必要，未改。

### SEC-07 [低，残余] GitHub Pages 响应头与点击劫持

位置：`templates/partials/csp.html`、GitHub Pages 部署面。

实测响应头（2026-12-09，`https://taophilosophy.github.io/` 与 `/zola-sep/`）包含：

- `strict-transport-security: max-age=31556952`；
- 不含 `x-frame-options`、`referrer-policy`、`permissions-policy`、`content-security-policy`；
- `access-control-allow-origin: *`（静态公开内容，不携带凭据）。

meta CSP 不支持 `frame-ancestors`，GitHub Pages 不提供自定义响应头配置（官方文档只描述静态托管，未提供 header 配置能力）。因此点击劫持面只能通过前置代理（Cloudflare 等）或换托管层解决；本站为公开阅读内容，影响低。HSTS 由 Pages 提供，2026-12-08 审计 F-3 的 HSTS 项在现架构下仍成立。

建议：若需要 `frame-ancestors 'none'`／`X-Content-Type-Options`／`Referrer-Policy`，在代理层加响应头；或在主题文档中明确“GitHub Pages 直连不提供这些头”。不要在模板里用 frame-busting JS 冒充安全控制。

### SEC-08 [低，残余] 部署期执行自动更新的 docs 子模块代码

位置：壳仓 `deploy.yml` 的 G29 步骤：

```text
working-directory: docs
cargo run --locked -q -p sep-core -- check render-artifacts --dir ...
```

`docs` 指针由 `sync` job 自动推进到上游 `main`；该步骤会编译并运行 docs 仓库中的 Rust 代码（含可能的 build script／依赖）。构建 job 仅 `contents: read`，checkout 现已不持久化凭据，部署 job 不执行仓库代码，故无部署密钥暴露；但上游 docs 账户失陷时，攻击者可在构建期执行代码并篡改 Pages 产物。

建议（非阻塞）：把 `render-artifacts` 收敛为壳仓自有的预编译二进制或固定版本工具；若不改，接受“上游 main 即部署信任根”的模型，并对 docs／theme 仓启用分支保护与强制评审。

### SEC-09 [部署阻塞，非安全] G29 内容残留（已修复）

位置：内容仓 `zh/qian-yan/ri-zhi-yu-bian-ji-gui-hua-1.md:113`。

证据（修复前）：该行正文含裸 `[^key]`（“行内 [^key]→真脚注”），未被反引号包裹。壳仓现版 `deploy.yml` 的 G29 对 `public/*/`（排除 `en`／`zh`）硬拦字面 `[^`；本地全量构建后扫描命中：

```json
{"raw[^": {"pages": 1, "total": 1, "top": [{"file": "ri-zhi-yu-bian-ji-gui-hua-1/index.html", "count": 1}]}}
```

处置（内容仓）：`f0a8111ce`（2026-12-09 13:46）把该片段改为 `` `[^key]` ``（代码体），仅改此一行；该提交已在 `origin/main`。

复验（2026-12-10）：以 zola 0.23.6 渲染该页源文本，修复版与对照裸版分别送入 G29 实际实现（Rust `sep-core check render-artifacts`，与 `deploy.yml` 同一入口）——修复版渲染为 `<code>[^key]</code>`，命中 0、exit 0；对照裸版命中 1、exit 1。该页不再阻塞下次部署。

### SEC-10 [信息] 其他观察

- `theme.toml` 原注释声称“2.x 起按需收紧，非数学页不加 `style-src 'unsafe-inline'`，非搜索页不加 `'wasm-unsafe-eval'`”，与 `csp.html` 实际固定输出不符。已改注释为“当前策略固定包含”，避免误导。若未来要按页收紧，需把提示块文案移出内联 `<style>`，并按页条件输出 `wasm-unsafe-eval`。
- MathJax `tex-svg.js`／SRE worker 内含 `cdn.jsdelivr.net` 默认回退；浏览器端 mathmaps 走本地，`connect-src 'self'` 与 `worker-src 'self' blob:` 会拦截外连。属潜伏默认，已由锁值与 CSP 双层约束；未改第三方文件（改则破坏锁与上游一致性）。
- `sidebar_source` 会把同源首页片段 `fetch` 后 `adoptNode` 进侧栏；`DOMParser` 不执行脚本，但事件处理器属性会保留。站点配置属可信输入；不要把 `sidebar_source` 指向可能由更宽作者群控制的内容页。
- `search.js` 用 Pagefind 结果的 `href` 做 `location.assign`，并直接赋给链接 `href`；索引与站点同源，索引被篡改等价于站点被篡改。当前接受。
- GitHub Pages 的 `access-control-allow-origin: *` 只影响公开静态资源读取，不构成凭据泄露；不要在该域放置需凭据的接口。

## 5. 验证与回归证据

### 主题

在 `09942f2` + 本轮工作树下执行，全部通过：

| 检查 | 结果 |
| ---- | ---- |
| `zola build` | 20 页 / 9 sections，通过 |
| `zola check --skip-external-links` | 通过 |
| `python3 scripts/check-site.py sep-site.toml` | 3 个顶层导航项，通过 |
| `python3 scripts/snapshot.py` | 4 个结构快照，通过 |
| `bash scripts/check-i18n.sh` | 63 键，模板引用 55，通过 |
| `bash scripts/fixture-build.sh` | 13 组 fixture（含控制字符走私），通过 |
| `bash scripts/jsonld-fixture.sh` | `</script>` 转义回归，通过 |
| `python3 scripts/verify-third-party-lock.py` | 11 组，通过 |
| `cargo run --locked --manifest-path tools/audit/Cargo.toml -- public --expect-integrity` | 31 HTML，0 告警，通过 |

### 壳仓构建器与全量部署链

| 检查 | 结果 |
| ---- | ---- |
| `cargo fmt --check`（builder） | 通过 |
| `cargo clippy --all-targets -- -D warnings`（builder） | 通过 |
| `cargo test --locked`（builder） | 39 单测 + 6 集成通过；2 个 `cfg(unix)` 用例在本机跳过 |
| builder 全量暂存 | `pages=4858 sections=58`，`toc.lang=zh volumes=29` / `en volumes=27` |
| `zola build --minify` | 4,858 页 / 58 sections，56.1 s |
| `pagefind --site public` | 2,458 页、829,696 词，132.7 s |
| `python3 tools/metrics.py` | `budget=ok`（`max_html_kb=1979.6`、`js_gzip_kb=24.3` 等） |
| `python3 tools/linkcheck.py public` | 7,387 页、866,631 链接、0 断链 |
| `zola check --skip-external-links` | 通过 |
| G29 渲染残留 | 审计构建时命中 SEC-09 的 1 页内容残留；该页已于 `f0a8111ce` 改为代码体，A/B 复验 0（见 §SEC-09） |

说明：全量构建使用当前壳仓工作树（`docs` 为 `3545242b-dirty`，含并行会话改动；`themes/zola-sep` 为 `09942f2`，不含本轮主题工作树修复）。主题修复已由主题仓独立门禁覆盖，壳仓构建用于验证 builder 与部署链本身。

### 供应链与工作流

- Action 钉版与上游 tag 逐一核对（GitHub API）：`actions/checkout` v7、`upload-pages-artifact` v5、`deploy-pages` v5、`configure-pages` v6.0.0、`taiki-e/install-action` v2.90.17、`oven-sh/setup-bun` v2 的钉值均等于对应 tag commit；`dtolnay/rust-toolchain` 钉值等于 `stable` 分支当前 commit（滚动 stable 为 Q5 C 裁定）。
- 四个工作流 YAML 解析通过；无 `pull_request_target`／`workflow_run`／`secrets.*` 引用。
- 权限：壳仓 deploy 顶层 `contents: read`，`sync` 仅 `contents: write`，`build` 仅 `contents: read`，`deploy` 仅 `pages: write` + `id-token: write`；quality 与主题 CI 均 `contents: read`。
- 全仓 tracked 文件密钥模式扫描（`ghp_`、`github_pat_`、`AKIA`、私钥头、`api_key=`）0 命中（排除压缩第三方脚本与锁文件）。
- 第三方锁：MathJax／SRE／littlefoot／medium-zoom／字体共 11 组哈希通过；Pagefind 由工作流钉值，不再依赖同源 `.sha256`。

## 6. 残余风险与建议

1. **先修 SEC-09 再推进部署**：内容仓一行反引号修复后重跑 G29；否则下一次 docs 指针推进会使部署失败。此项不受本轮代码修复影响。
2. **SEC-08 的取舍**：若不能接受“docs main 即构建执行信任根”，把 G29 检查迁到壳仓自有预编译二进制；若接受，给 docs／theme 仓配置分支保护与强制评审，降低上游失陷概率。
3. **SEC-07**：公开内容站点可接受；若需点击劫持防护，前置代理加 `frame-ancestors 'none'`、`X-Content-Type-Options: nosniff`、`Referrer-Policy: strict-origin-when-cross-origin`、`Permissions-Policy`。
4. **主题分发**：`sidebar_source` 与站内 URL 字段仍按“站点维护者可信”模型；第三方站点应运行 `check-site.py` 并开启 CSP。CSP 不能替代内容侧作者约束。
5. **构建器**：本轮已关闭路径越界与 front matter 注入面；后续若要支持非 ASCII／含空格文件名，需在 `slug_component` 与输出路径校验之间补显式映射测试，避免再次以字符串替换跨越路径语义。
6. **本轮未提交、未推送**：主题与壳仓改动在工作树中；是否提交／推送（会触发主题 Pages 与壳仓部署）需用户明确授权。

## 7. 覆盖矩阵

| 文件类 | 数量 | 结论 |
| ---- | ---- | ---- |
| 主题模板 | 29 | 已读全；SEC-01、SEC-10；`| safe` 边界按 README 信任模型 |
| 主题自写 JS | 12 | 已读全；搜索结果白名单重建、无 DOM XSS 新面；SEC-10 |
| 主题第三方 JS/CSS | 3 组 | 版本／哈希／出站行为核验；SEC-04 |
| 主题 CSS | 8 | 无 `expression()`／`-moz-binding`／`javascript:` 向量 |
| 主题脚本 | 6 | check-site、快照、i18n、fixture、JSON-LD、第三方锁；SEC-01／SEC-04 |
| 主题配置/文档 | 7 | 已读；SEC-07／SEC-10；注释已校正 |
| 主题工作流 | 2 | SHA 钉版、最小权限、`--locked`；SEC-05 |
| 壳仓构建器 | 3 源文件 + 测试 | 已读全；SEC-03；路径、符号链接、front matter、TOC 卷名 |
| 壳仓部署工作流 | 2 | 权限、钉版、凭据、Pagefind；SEC-02／SEC-06／SEC-08 |
| 壳仓工具 | 3 | 轮询、链接、预算；无命令注入／越界写 |
| 部署期 SEP-CN | `sep-core` 残留扫描、Cargo 配置 | 只读扫描；SEC-08；无写操作 |
| 第三方产物 | MathJax/SRE、littlefoot、medium-zoom、字体 | 锁值与来源核验；SEC-04 |

## 8. 局限

- 以人工读码与定点 PoC 为主；未做模糊测试、依赖 CVE 全库比对或外部渗透。
- 未重跑壳仓 Playwright 浏览器质量套件；主题修复由 fixture、产物审计与静态检查覆盖，浏览器级断言留待 CI。
- 第三方压缩脚本只核版本、哈希、出站与 CSP 交互，不逐行审计其内部实现。
- 本机为 Windows，`cfg(unix)` 的反斜杠目录用例未在本机执行；其逻辑与跨平台 `safe_output_dir` 单测互补，需 Linux CI 最终确认。
- 全量构建使用带并行改动的工作树与旧主题子模块，数字用于回归对照，不等同于 main 分支发布产物。

## 9. 证据索引

- 2026-12-08 审计与修复：`SECURITY-AUDIT-2026-12-08.md`、`SECURITY.md`。
- 主题 fixture：`scripts/fixture-build.sh` 第 12／13 组。
- 壳仓构建器回归：`builder/tests/security.rs`、`builder/src/main.rs` 单测、`builder/src/toc_build.rs` 单测。
- Pagefind 钉值：壳仓 `deploy.yml` 与主题 `pages.yml` 的 `expected=` 行；GitHub API release asset digest 与官方 `.sha256` 一致。
- medium-zoom 来源：npm tarball `medium-zoom-1.1.2.tgz` 与仓库文件哈希逐一相同。
- 工作流与 action 钉值：两仓 `.github/workflows/*.yml`；GitHub API tag 解析记录见本轮会话。
