# zola-sep 全量安全审计报告（2026-12-08）

- 审计对象：`C:\Users\ykla\Documents\zola-sep`（含未跟踪的 `scripts/vercel-install.mjs`、`scripts/vercel-build.mjs`、`vercel.json`）
- 方式：人工读码为主，自定检查表；**未调用** Mimosa / Sonar / semgrep / claude-security 等既有安全工具
- 结论：未发现可直接远程利用的严重漏洞；发现 **2 项中危**（Vercel 安装链无完整性校验、CSP 与 GA 结构性冲突）、**8 项低危**与若干信息项。核心防线（Tera 自动转义、CSP 基线、组件属性白名单、CI SHA 钉版、URL 出站白名单）经实测有效。

## 1. 范围与排除

已审计（按类）：配置 5、CI/依赖 2、部署脚本 3、模板 24、JS 9、CSS 8、i18n 2、内容 13、检查脚本 4、测试快照 4、文档 5、字体 114、MathJax/SRE 产物（tex-svg.js 1.8 MB、speech-worker.js 425 KB、sre/require.*、mathmaps 16 份 JSON）。

排除：字体字形本身（只核魔数、许可、来源）；`static/mathjax/**` 与 `static/js/littlefoot.js` 的逐行语义（只核版本、来源、出站行为、CSP 交互）。`public/` 为 gitignore 构建产物，仅作现状核对。

## 2. 方法与标准依据（含检索凭证）

- 安全测试方法论：OWASP WSTG（抓取成功）——由外而内分层：信息收集 → 配置与部署（含 HSTS/CSP 检测点）→ 认证/授权/会话 → 注入（SSTI/命令注入/SSRF）→ 客户端（XSS/点击劫持）→ 报告。本报告按其章节组织检查表。
- 代码审查基线：OWASP ASVS 5.0.0（v5.0.0-<章>.<节>.<条> 编号）、GitHub Actions 安全加固（pin 全 SHA、`permissions` 最小、`pull_request_target` 与不可信代码、脚本注入 `${{ }}`、secrets 处理、自托管 runner、cache/artifact 投毒）。
- CSP：W3C CSP Level 3 §meta-element（抓取成功）——meta 形式下 `report-uri`/`frame-ancestors`/`sandbox` 被忽略、不支持 report-only、策略不追溯其前内容、建议尽早放置；MDN CSP 指南——CSP 应由响应头承载、report-only 仅响应头、script-src 含 `default-src` 时默认禁 WASM 编译、`'wasm-unsafe-eval'` 是 `'unsafe-eval'` 的安全替代。
- 模板引擎：Tera 官方文档（docs.rs）——默认对 HTML/XML 自动转义、导出“遵循 OWASP 的转义函数”、自述为“安全且沙箱化的执行环境”（无文件系统/命令执行 API）、`glob_fs` 仅在显式启用时用于模板加载。
- 内容管线：Zola 官方文档（抓取成功）——0.23 起 shortcode 移除、改 Tera 组件；模板处理先于 CommonMark 解析，故 `page.content | safe` 是内容渲染的必需（原始 HTML 直通）。
- 供应链：SLSA v1.0 verifying-artifacts——验证 provenance 签名、可信根、builder 身份、source repo、digest 匹配；OpenSSF Scorecard（Pinned-Dependencies、Dangerous-Workflow、Token-Permissions、Security-Policy、Code-Review、Branch-Protection）。
- 部署面：Vercel project configuration 文档——`headers`/`redirects`/`rewrites`/`buildCommand`/`installCommand`/`framework` 等可配项；平台支持静态安全响应头。
- 软件测试方法：本报告采用等价类划分（配置值、i18n 文案、front matter 各划有效/无效类）、边界值分析（CSP 关键字、URL scheme、hostname 边界——命中 `[::1]`、`localhost.`）、决策表（CSP 开关 × GA 开关 × 分支）、状态转换（导航屏、侧栏折叠）。注：通用测试技术词条源（Wikipedia/ISTQB）本次网络不可达（ECONNRESET/404），故方法以 WSTG 的方法论框架 + 既有定义落地，未做外部引用断言。

## 3. 审计方案

检查表（按 WSTG 面）：① 出站网络；② 注入（SSTI/DOM/配置→HTML）；③ 密钥与凭证；④ 依赖与供应链；⑤ 构建与 CI 权限；⑥ CSP 与响应头；⑦ 隐私（同意/DNT/外链 referrer）；⑧ 文件与路径；⑨ 组件/属性白名单；⑩ 错误处理与信息泄露。

严重度：高（远程可利用或 RCE）／中（需特定配置或信任被突破，或削弱全站防线）／低（局部、需写权限或误导性配置）／信息（加固建议或已缓解项）。

## 4. 发现清单

### F-1 [中] Vercel 安装链无完整性校验（供应链 RCE 面）
位置：`scripts/vercel-install.mjs`
证据：下载 `https://github.com/getzola/zola/releases/download/v${VERSION}/zola-v${VERSION}-x86_64-unknown-linux-musl.tar.gz`，仅校验 host/协议/重定向终态/大小上限；`execFileSync("tar", ["-xzf", archive, "-C", process.cwd()])` 解到仓库根，`chmod 755` 后 `execFileSync(binary, ["--version"])`。无 SHA-256/签名/attestation 校验。
影响：上游发布资产被篡改或账户失陷时，Vercel 构建期执行任意代码，构建环境变量（可能含密钥）暴露。
可利用路径：篡改 getzola/zola release 资产 → 恶意 tarball → 构建期 RCE。
对照：SLSA v1.0（需 provenance + 可信根 + digest）；GitHub 加固（pin + 最小权限）。
修复：按版本固定并校验 SHA-256（或引入 attestation/OIDC 验证）；或改用带校验的安装器；至少把 `ZOLA_BIN` 指向只读镜像。
备注：路径穿越被 GNU tar 自身拒绝（实测 `tar` 对 `../` 成员 exit 2），但“依赖 tar 版本行为”不是可审计的控制。

### F-2 [中] CSP 与 GA 集成结构性冲突，文档指引可能诱导放宽 CSP
位置：`templates/partials/csp.html`、`templates/partials/analytics.html`、`README.md`（分析节）
证据：CSP 策略 `script-src 'self' 'wasm-unsafe-eval'`（无 `'unsafe-inline'`、无 `googletagmanager`）；`analytics.html` 输出内联 `<script>`（DNT 分支）与外链 `googletagmanager.com/gtag/js?id=...`。README 建议“追加对应源/哈希，或关闭 CSP”。
影响：开启 CSP 后 GA 双重失效；仅加源不够，内联脚本仍需 nonce/hash，而 hash 随 `ga_id`/DNT 分支变化，维护困难；站点可能被迫给 CSP 加 `'unsafe-inline'` 或放宽 `style-src`，削弱全站防线。
修复：把 GA 的 CSP 声明纳入契约——`[extra.sep]` 增加可选 CSP 追加项，让主题自动给 `googletagmanager.com` 出源、并给内联 gtag 片段算 hash；或把 README 改成“CSP 与 GA 二选一”并给可复制的 hash 方案。

### F-3 [中] Vercel 缺安全响应头
位置：`vercel.json`
证据：仅 framework/installCommand/buildCommand/outputDirectory/trailingSlash；无 `headers`。
影响：无 HSTS（首访可降级）、无 `X-Content-Type-Options: nosniff`、无 `Referrer-Policy`（外链泄露完整 URL 含查询串）、无 `frame-ancestors`（meta 不支持，点击劫持面）。Vercel 本可设响应头。
修复：`vercel.json` 增 `headers`：`frame-ancestors 'none'`、`Strict-Transport-Security`、`X-Content-Type-Options`、`Referrer-Policy: strict-origin-when-cross-origin`、`Permissions-Policy`；CSP 若启用则走响应头而非 meta。

### F-4 [低-中] 契约校验器不限制 URL scheme，`javascript:` 可过检并落成可点击链接
位置：`scripts/check-site.py`；`templates/partials/footer.html`、`nav.html`、`doc-footer.html`
证据（PoC 实测）：`sep-site.toml` 写 `github = "javascript:alert(document.domain)"`、`[[nav]] url = "javascript:alert(1)"`，`check-site.py` 输出“校验通过”exit 0；`zola build` 后产物含 `href="javascript:alert(1)"` 两处。默认（无 CSP）点击即执行。
影响：主题分发给第三方站点，站点身份数据若来自不可信来源即构成存储型 XSS；校验器（契约闸门）与模板（任意非空字符串直出 `href`）之间存在防护缺口。
修复：`check-site.py` 对 `github`/`edit_base`/`logo`/`og_image`/`nav.url` 强制 `http(s)://` 或站点相对路径（`/`、`@/` 已有规则）；模板层以 scheme 白名单为二次防线。

### F-5 [低] `privateHost()` 对 IPv6 与尾点主机名漏判
位置：`scripts/vercel-build.mjs`
证据（实测）：`new URL('https://[::1]/').hostname === '[::1]'`（含方括号），`host === "::1"` 不成立；`localhost.`（尾点）、`[fc00::1]`（ULA）、`[::ffff:7f00:1]`（IPv4-mapped loopback）同样绕过。
影响：受限——`--base-url` 不参与构建期抓取（非 SSRF），但校验函数作为私有地址护栏存在盲区，生成的 canonical/OG 链接可能指向 loopback/ULA。
修复：先 `toLowerCase().replace(/\.$/,'')`、去方括号、把 IPv4-mapped 归一到 v4 再分类；或用 `net.isIP` + 显式段判断。

### F-6 [低] 第三方产物缺完整性/来源清单，SRE 保留 CDN 默认
位置：`static/mathjax/tex-svg.js`、`static/js/littlefoot.js`、`static/mathjax/sre/*`、`static/fonts/*`
证据：NOTICE 只写版本（MathJax 4.1.3，内部 SRE 4.1.2；littlefoot 4.1.4），无 SHA-256/URL/日期。`tex-svg.js` 内含 SRE 的 `s.url = "https://cdn.jsdelivr.net/npm/speech-rule-engine@..."`（Node 回退路径）；实测浏览器端 `worker.maps` 走本地 `sre/mathmaps`，不产生外连（`connect-src 'self'` 亦会拦截），属潜伏 CDN 默认。
影响：仓库被改动时无法靠清单发现；升级无法比对上游一致性；审计无法回溯“这份 MathJax 是否官方 4.1.3”。
修复：建 `THIRD-PARTY.lock`（名称/版本/来源 URL/SHA-256/获取日期）并纳入 CI 比对工作树 hash；文档说明 SRE 已固定本地 mathmaps。

### F-7 [低] 分析脚本无同意管理，隐私边界未声明
位置：`templates/partials/analytics.html`
证据：opt-in 配置即加载 gtag；`respect_dnt` 默认 false；README 声明“合规由站点自行负责”。
影响：在 ePrivacy/GDPR 法域直接开启即触发个人数据收集，无同意层。
修复：文档补“先同意（CMP）后加载”推荐；或提供 `consent_gate` 钩子（不改变默认行为）。

### F-8 [低] CI 缺 `persist-credentials: false` 与超时上限
位置：`.github/workflows/ci.yml`
证据：`actions/checkout@3d3c...`（# v7）未显式关闭凭据持久化；各 job 无 `timeout-minutes`。
影响：`permissions: contents: read` 已限制 token，但持久化的 checkout 凭据仍留在工作区供后续步骤（含 PR 代码）使用；无超时使卡死作业占 runner。
修复：checkout 加 `persist-credentials: false`；每 job `timeout-minutes: 10`。

### F-9 [低] `.gitignore` 未忽略下载的 `zola` 二进制与 `.vercel/`
位置：`.gitignore`
证据：`vercel-install.mjs` 把 `zola` 解到仓库根；`.gitignore` 只含 public/、themes/、日志等。
影响：本地跑安装脚本会把 20 MB+ 二进制留在仓库根，易被 `git add -A` 误提交；`.vercel/` 也可能被跟踪。
修复：追加 `zola`、`.vercel/`。

### F-10 [低] `| safe` 与配置直出 URL 的信任边界未集中声明
位置：`page.html`/`section.html`/`index.html`（`| safe`）、`entry-meta.html`（pubinfo `| safe`）、`doc-footer.html`（`edit_base` + `source` 拼接）、`components/content.html`（figure body `| safe`，已注释说明）
证据：`href="{{ site_edit_base }}{{ page.extra.source }}"` 与 `href="{{ item.url }}"` 均不做 scheme 校验；`load_data(path="i18n/" ~ html_lang ~ ".toml")` 依赖 Zola 语言码不含 `../`。
影响：内容/站点身份作者若不可信，等于允许任意 HTML（内容层本已如此）；`load_data` 路径拼接理论上可被非常规语言码影响，但 Zola 校验语言码，无远程入口。
修复：文档集中列“信任边界”表；`load_data` 前缀拼接可加 `html_lang` 白名单断言。

### F-11 [信息] MathJax 未显式固定 safe 选项
位置：`static/js/math.js`
证据：`window.MathJax = { tex:{...}, svg:{...} }` 未设 `options.safe`；TeX 来自内容。默认 `\href` 为 safe 档（拦 javascript:），但依赖上游默认。
影响：内容作者写 `\href{javascript:...}` 时默认安全，CSP `script-src 'self'` 亦拦 javascript: 导航（纵深）。
修复：显式 `options: { safe: { href: 'safe', class: 'safe', style: 'safe' } }` 钉住行为。

### F-12 [信息] 缺 SECURITY.md / CODEOWNERS / 漏洞披露通道
位置：仓库根
证据：无 SECURITY.md、CODEOWNERS；`.github` 仅 dependabot + ci。
影响：开源主题缺外部报告渠道与工作流审查门禁。
修复：加 SECURITY.md、CODEOWNERS（`.github/workflows`）、可选 `security.txt`。

## 5. 已核验为安全（负证）

- 凭证：全量 grep（api key/secret/token/私钥/AKIA/ghp_/sk- 等）0 命中。
- 出站网络：仅 googletagmanager（opt-in）与 schema.org/w3.org/示例域名；无 CDN、无追踪脚本、无字体外链。
- Tera 自动转义生效：`badge text="<img onerror=...>"` 输出 `&lt;img...&gt;`（实测）；i18n `</style>` 注入输出 `&lt;/style&gt;`（实测），无 CSS 断点。
- 组件属性白名单：`image`/`figure` 白名单 `fetchpriority`/`sizes`/`role`/`aria-*` 等，`onerror`/`onclick` 被丢弃（fixture 覆盖）。
- CSP 基线完整：`default-src 'self'`、`object-src 'none'`、`base-uri 'self'`、`form-action 'self'`、`worker-src 'self' blob:`、`style-src 'unsafe-inline'`（MathJax 需要）、无 `'unsafe-eval'`；meta 位于 `<head>` 最前；`'wasm-unsafe-eval'` 为规范认可的安全替代。
- GA：id 有 `^G-[A-Z0-9]+$` 正则；DNT/GPC 命中时不发 preconnect 且不加载。
- 侧栏 `fetch` 同源、失败静默降级；`search.js` 结果重建走白名单（仅 TEXT/MARK），excerpt 不直接 `innerHTML`；`footnotes.js` 用 `getElementById`/`setAttribute`，无 DOM XSS。
- CSS 无 `expression()`/`-moz-binding`/`javascript:` 历史向量；字体全为 `wOF2` 魔数；mathmaps 16 份 JSON 可解析。
- CI：actions 全部 SHA 钉版、`permissions: contents: read`、无 `pull_request_target`、无 secrets 暴露；dependabot 分组周更。
- 安装脚本：host/协议/重定向终态/大小上限校验；tar 路径穿越被 GNU tar 拒绝（实测 exit 2）。

## 6. 覆盖矩阵（文件类 → 结论）

| 文件类 | 数量 | 结论 |
| ---- | ---- | ---- |
| 配置（zola/sep-site/theme） | 3 | 已读全；F-4/F-10 |
| CI/依赖（ci.yml/dependabot） | 2 | 已读全；F-8 |
| 部署（vercel.json + 2 mjs） | 3 | 已读全；F-1/F-3/F-5/F-9 |
| 模板 templates/** | 24 | 已读全；F-2/F-4/F-10/F-11 |
| JS static/js/** | 9 | 已读全；F-11、负证 |
| CSS static/css/** | 8 | 已扫描；负证 |
| i18n sep-i18n/** | 2 | 已读全；负证 |
| 内容 content/** | 13 | 已读全；无脚本/外链 |
| 检查脚本 scripts/** | 4 | 已读全；F-4/F-10 |
| 测试快照 tests/snapshots/** | 4 | 已读；CSP/结构快照 |
| 文档 README/CHANGELOG/NOTICE/MIGRATION/LICENSE | 5 | 已读；F-7 |
| 字体 static/fonts/** | 114+OFL | 魔数/许可核验 |
| MathJax/SRE static/mathjax/** | tex-svg 1.8MB/sre 425KB/mathmaps 16 | 版本/来源/外连核验；F-6 |
| public/（构建产物） | — | 仅现状核对（0 内联脚本/0 GA） |

## 7. 建议优先级

1. F-1（安装链完整性校验）——供应链 RCE 面，改 `vercel-install.mjs` 或引入 attestation。
2. F-2、F-3（CSP/GA 契约、Vercel 响应头）——影响全站防线与隐私。
3. F-4（check-site.py scheme 白名单）——已实测可过检成 XSS 链。
4. F-5–F-9、F-12（护栏与治理补强）。
5. F-10、F-11（信任边界文档化与 MathJax safe 显式化）。

> 说明：本报告未修改任何源码或配置；PoC 构建在临时目录 `C:\Users\ykla\AppData\Local\Temp\sepaudit`（已用 junction 指向主题，未复制源码），可按需删除。未提交、未推送。

## 8. 修复状态（2026-12-08，全部已批准并落地）

| 发现 | 修复提交 | 落地内容 |
| ---- | ---- | ---- |
| F-1 | `799eb71` | `vercel-install.mjs` 按版本校验 SHA-256（0.23.6 musl x64 = `7d77a422…906f`），未知版本需 `ZOLA_SHA256`；下载后校验并核对 `zola --version` |
| F-2 | `2bab7ef` | GA 改自托管 `static/js/analytics.js` + `meta[name="sep-analytics"]`；`csp.html` 自动追加 GA 源；消除内联脚本；fixture 增 CSP+GA 用例 |
| F-3 | `799eb71` | `vercel.json` 增 HSTS / nosniff / X-Frame-Options / `frame-ancestors 'none'` / Referrer-Policy / Permissions-Policy |
| F-4 | `0390624` | `check-site.py` URL scheme 白名单；fixture 增 `javascript:` 拦截用例（PoC 复测 4 项全拒） |
| F-5 | `5e0ed9f` | `privateHost` 归一化方括号 IPv6、尾点、IPv4-mapped、ULA/link-local；13 用例实测全对 |
| F-6 | `bd765ff` | 新增 `THIRD-PARTY.lock` 与 `verify-third-party-lock.py`，CI 增完整性步骤 |
| F-7 | `a5edb63` | README 分析节补同意管理（CMP）建议 |
| F-8 | `d8dc904` | CI checkout `persist-credentials: false`；三 job `timeout-minutes` |
| F-9 | `5e0ed9f` | `.gitignore` 补 `zola`、`.vercel/` |
| F-10 | `a5edb63` | README 新增「信任边界」表（`| safe`、URL 字段、i18n、语言码、第三方） |
| F-11 | `b7a550c` | `math.js` 显式 `options.safe`（href/class/style） |
| F-12 | `a5edb63` | 新增 `SECURITY.md`、`.github/CODEOWNERS` |
| F-13 | `9fd115f` | 修复并行提交 5bd3818 新增 JSON-LD 的 `</script>` 提前闭合（`json_encode` 的 `<` 转 `\u003c`）；新增 `jsonld-fixture.sh` 回归；CI smoke 断言改为 JSON-LD |

补充说明：

- F-1 的钉值取自 GitHub API 的 release-asset `digest` 字段（`sha256:7d77a422…`）；本地网络到 `github.com` / `objects.githubusercontent.com` 被重置，未能完整下载 16 MB 资产做独立复算。脚本在校验失败时抛错即停（fail-closed），若上游重发资产需同步更新 `PINS`。
- 修复轮遵循 1.x 兼容：新增键/文件、收紧校验、无破坏性契约变更。`check-site.py` 的 scheme 白名单会拒绝既有配置中的 `javascript:`/`data:` URL（属预期收紧）。
- 并行工作：修复期间另一会话在同仓提交 `5bd3818`（功能开关、SRI、JSON-LD、复制缩放与数据侧栏）；本报告只记录审计修复相关提交，未裹挟他人在途改动。

