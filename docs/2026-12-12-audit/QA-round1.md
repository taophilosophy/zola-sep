# QA Round 1：Rust 门禁套件独立验证（变异测试报告）

| 项 | 值 |
| --- | --- |
| 验证人 | QA（Edward） |
| 基线 | `a1c3feb`（独立 worktree `C:/Users/ykla/Documents/zola-sep-qa-r1`，主工作区未动） |
| 日期 | 2026-12-13 |
| 方法 | 变异测试（12 个）＋"会说谎的门禁"三类排查＋6 个旧脚本等价性比对＋浏览器 4 组抽验 |
| 结论 | **12/12 变异全部按预期失败**；发现 **0 Blocking、2 Major、若干 Minor**；等价性成立 |

---

## ① 结论与风险分级

### 判定口径
门禁失败不等于缺陷；门禁**该失败时没失败**、**该通过时失败**才是缺陷。以下每条均为"可复现的错误行为"，不是"建议优化"。

### Blocking（0 条）
无。所有 12 个变异均使对应门禁以非零退出码失败，且错误指向真正的病灶。

### Major（2 条）

**MAJ-1 `theme-contract` 的 4 个旗标被接受但全部丢弃（`--theme` / `--templates` / `--readme` / `--allowlist`）**

- 证据（已复现）：
  ```bash
  cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- \
    theme-contract --theme "C:/definitely/not/exist.toml" --readme "C:/nope.md"
  # stdout: 主题契约通过：31 个模板，21 个键，19 个默认值，README 22 个键
  # EXIT=0   ← 传了不存在的文件，仍然全绿
  ```
- 根因：`tools/sepctl/src/main.rs:442-445` 把四个参数解构为 `_` 后只调 `cmd::theme::run(format)`，`tools/sepctl/src/cmd/theme.rs` 不接收任何路径。
- 与契约的冲突：ARCH §2.2 子命令表明确列出这 4 个参数（"误报登记表"、"theme.toml 路径"等）。这是"接受但未生效的旗标"——接口撒谎。CI 主路径（`gates.toml` 不传旗标）不受影响，故 Major 而非 Blocking。
- 影响：任何人想用自定义 theme 文件或 allowlist 验证，会得到对**默认文件**的校验结果并 exit 0（假绿）。

**MAJ-2 `browser --build` 与 Pagefind 完全脱节：pagefind 缺失时 exit 0 全绿（静默跳过）**

- 证据 A（pagefind 从 PATH 剔除后照跑照绿，已复现）：
  ```bash
  env PATH="/c/Windows/System32:<zola 目录>" \
    ./tools/target/debug/sepctl.exe browser --build --only / --viewport 1280x900 \
    --theme light --port 8912 --format json
  # EXIT=0；summary: failed=0 network_failed=0 requests=38
  ```
  （对照组：PATH 正常时同一命令同样 EXIT=0，两者输出无差别——证明 `--build` **从不调用 pagefind、也不检查其存在**。`tools/sepctl/src/cmd/browser.rs` 全文无 pagefind 调用。）
- 证据 B（索引与被测目录脱节，代码级）：`--build` 用 `zola build --base-url http://127.0.0.1:<port>/ --output-dir <临时目录>` 重建产物并服务**临时目录**（`build_for_local`，browser.rs:307-338）；而 `tools/gates.toml` 的 browser gate 声明 `post_build = ["pagefind", "--site", "public"]`——索引打在仓库 `public/`，**根本不会被服务**。演示站 `zola.toml` 已开 `pagefind = true`，但搜索 JS 惰性加载，正常加载不触发 404，于是报告全绿。
- 后果：这正是本仓踩过的"搜索 404 但报告全绿"形态——搜索功能在浏览器套件里覆盖率为 0，且每一步都是绿的。T16 接线时必须二选一：让 `--build` 自己对临时目录跑 pagefind，或删除 post_build 并把"搜索未测"写明。此条不阻塞当前（browser gate 尚未进 CI），故 Major。

### Minor（6 条）

| # | 描述 | 证据 |
| --- | --- | --- |
| MIN-1 | `lock` 对**缺失文件**报"哈希不符（实际 = 空串 SHA-256 e3b0c442…）"而非"缺文件"。旧 Python 脚本行为逐字一致（glob 落空 → 空聚合），属**两版共有的诊断缺陷**，非迁移回归。门禁语义仍正确（该红时红）。 | M02 记录 |
| MIN-2 | `--fail-on` 传非法值静默按 `serious` 处理：`cmd/browser.rs:167-169` 不校验，`axe::Threshold::from_fail_on` 走 `_ => default()`。应为 exit 2（用法错误）。 | 代码级 |
| MIN-3 | `tools/sepctl/src/cmd/browser.rs` Args 文档注释写 `no_js`"本轮忽略"，实际已完整接线（lib.rs:513/717/781、nojs.rs）。注释撒谎，行为正确。已实证：`--no-js` 使 nojs-injected 夹具 exit 0→1。 | 旗标排查 |
| MIN-4 | 并发跑两套 browser 套件时 Chrome 启动失败：`error: 启动 Chrome 失败：Browser process exited with status ExitStatus(ExitStatus(21))`，exit 1，无重试。同一命令数分钟后重试即成功。按 ARCH §2.1 这类子进程异常应属 exit 4 而非 1（门禁失败），且 exit 1 会把"环境抖动"与"页面违规"混为一谈。本机复现 3 次（端口 8901/8902/8920），均与工程师并发运行其浏览器套件同期。 | 旗标排查 / 抽验 |
| MIN-5 | `gates --diff-legs` 每对腿按两个方向各打一行，同一信息重复一遍（6 行打印 3 对）。纯观感。 | 基线记录 |
| MIN-6 | 文档数字过时（不影响代码）：ARCH §6.8/TASKS T03 称旧 i18n "warn 2 条"，实测旧脚本 **8 条 warn**（与新实现白名单 8 项吻合，i18n.rs 注释是对的）；ARCH §6.3 称 lock "12 组 + axe = 13"，实测旧脚本 14 组、新实现 15 组；ARCH §3.1 称 fixtures 16 case/49 断言，实测 17 case/53 断言（F15 为 T08 有意新增，代码内常量 `FIXTURES_CASE_COUNT=17` 与注释一致）。 | 等价性/基线记录 |

### 已验证正确（抽样列举）
- 12/12 变异全部按预期失败（详见 ②）。
- `fixtures` 的负向断言是真断言：F15-①③④ 三条"不应包含"逐条改坏均红（详见 ③-1）。
- 浏览器 4 组抽验：3 绿 1 红，红色条目（复制按钮对比度，axe color-contrast serious ×2）与预期完全一致。
- 6 个旧脚本 vs 6 个新子命令：通过态末行、退出码、篡改态错误原文全部一致（详见 ④）。
- `gates --verify`（15 条）、`--diff-legs`（差异恰为 {browser}）、`EXPECTED_GATE_COUNT=15` 与 `gates.toml` 实际条数及头部注释一致。
- `install-check`：exit 0，"安装侧验收通过：两次构建（zola.toml / config.toml）0 warning"。

---

## ② 12 个变异逐条结果

工具前缀：`cargo run --locked --manifest-path tools/Cargo.toml -p sepctl --`（浏览器命令另加 `--features browser`）。每个变异完成后已还原并复跑为绿（表中"还原"列均注明方式）。

| # | 门禁 | 变异内容 | 预期 | 实际退出码 | 错误原文（摘要） | 还原 |
| --- | --- | --- | --- | --- | --- | --- |
| M01 | lock | 向 `static/js/littlefoot.js` 追加 1 字节 `X` | exit 1，报哈希不符 | **1** | `error: littlefoot-js 哈希不符（期望 e7fd9257…，实际 74f8718d…）` | `git checkout --` 后复跑 exit 0 ✅ |
| M02 | lock | 删除 `static/js/littlefoot.js` | exit 1，且区分"缺文件" | **1**（语义正确，**消息未区分**：报"哈希不符"，"实际"为空串哈希 e3b0c442…；旧脚本行为逐字相同，见 MIN-1） | `error: littlefoot-js 哈希不符（期望 e7fd9257…，实际 e3b0c442…）` | 移回文件后复跑 exit 0 ✅ |
| M03 | i18n | 删除 `static/sep-i18n/zh.toml` 第 15 行 `toc` 键 | exit 1，指向键缺失与引用处 | **1** | `error: en.toml 有键 toc，zh.toml 缺失`；`error: templates/partials/local-nav.html: 引用 i18n.toc, zh.toml 缺失`；`error: templates/partials/toc.html: …`；`i18n 校验失败：3 项` | `git checkout --` 后复跑 exit 0 ✅ |
| M04 | i18n | 给 zh.toml 加 UTF-8 BOM | 新实现仍解析首键（exit 0）；旧脚本应丢首键（exit 1） | **新 0**（仍"65 个键"，BOM 剥除生效）；**旧 1**（`error: en.toml 有键 skip，zh.toml 缺失` 等 2 项） | 有意行为改进，ARCH i18n.rs 注释与实测一致 | 还原后新/旧均复跑 exit 0 ✅ |
| M05 | check-site | `[analytics] service="GOOGLE"`（+合法 id） | **通过**（大小写不敏感） | **0** | 无 | — |
| M05b | check-site | 同上改 `service="bing"` | exit 1 | **1** | `error: analytics.service 目前只支持 google` | `git checkout --` 后复跑 exit 0 ✅ |
| M06 | check-site | 删掉 nav_home 的 `path`（path/url 同空、无 items） | exit 1 | **1** | `error: nav[0] 必须写 path、url 或 items 之一` | `git checkout --` 后复跑 exit 0 ✅ |
| M07 | snapshot | 改 `tests/snapshots/home.html` 第 2 行一个片段（`meta`→`META`，已用 `git diff --numstat` 确认变更落盘） | exit 1 + unified diff | **1** | `结构快照失败：1 个用例`，diff 精确到被篡改的 CSP 行 | `git checkout -- tests/snapshots/` 后复跑 exit 0 ✅（注：第一次尝试用 `s/sep/SEPX/` 未命中任何行，属操作空转而非门禁问题，已用可验证的变异重做） |
| M08 | audit | 向 `public/demo/entry/index.html` 注入重复 `id="sep-sidebar"`、无 alt 的 `<img>`、第二个 `<h1>` | exit 1，三类错误各一条 | **1** | `error: demo/entry/index.html: id 重复：sep-sidebar`；`error: …: img 缺少 alt 属性`；`error: …: h1 数量为 2，应为 1`；`产物审计失败：3 项错误，0 项告警` | `zola build` 重建 public 后复跑 exit 0 ✅（public 不入库，checkout 不适用） |
| M09 | theme-contract | 在 theme.toml `[extra.sep]` 加拼错且无模板引用的键 `pagefnd = false` | exit 1（E06 等） | **1** | `error: E02 … 死键`；`error: E04 … sep-defaults.html 没有`；`error: E06 … schema 白名单外的键 pagefnd（拼错？）`；`error: E07 … README 配置表没有`；`主题契约失败：4 项` | `git checkout --` 后复跑 exit 0 ✅ |
| M10 | fixtures | theme.toml `math = false`→`true` | 新套件红（F15）；旧 `bash scripts/fixture-build.sh` 同场景对照 | **新 1**：`error: F15-①：public/index.html 不应包含 "js/math.js"`；**旧 0**（照绿，24.3s）——证实旧脚本 21 处 `! grep` 空转且无 theme-defaults 用例 | 新：还原后复跑 exit 0 ✅；旧：还原后复跑 exit 0 ✅ |
| M11 | browser | `--target fixture --fixture-dir tests/browser/fixtures --fail-on serious`（违规 5 页） | exit 1 | **1**；summary：`failed=4 / loads=6`，四页失败原因各就各位：a11y 页 dom（h1=2、id 重复、缺 alt）、console-error 页 console、csp-violation 页 log_entries source=security、network-404 页 HTTP 404；干净对照页 index.html 通过 | 静态夹具未改动 ✅ |
| M11b | browser | 干净单页（临时目录自建，非仓库文件） | exit 0 | **0**；summary 全 0 | 非仓库文件 ✅ |
| M12 | vendor-pins | gates.yml `PAGEFIND_SHA256` 首字节 `20a→21a` | exit 1，指向不一致的两份 workflow | **1** | `error: PAGEFIND_SHA256 取值不一致：20a992fd… 出现在 .github/workflows/pages.yml`；`error: … 21a992fd… 出现在 .github/workflows/gates.yml`；`钉值守卫失败：2 项` | `git checkout --` 后复跑 exit 0 ✅ |

**小结：12 个变异 0 个"没能按预期失败"。** 唯二的保留意见：M02 的失败消息不区分缺文件（两版一致，MIN-1）；M11 过程中观察到并发场景下 Chrome 启动抖动（MIN-4，与变异语义无关）。

---

## ③ 三类"会说谎的门禁"排查

### 3.1 永不失败的断言

旧 `fixture-build.sh` 的 21 处 `! grep` 空转（POSIX 对 `!` 前缀管道豁免 `set -e`）已由 M10 直接证实：`math=true` 时旧脚本 24.3s 跑完 exit 0。**新实现逐条验证了 3 条具体的负向断言，全部会红**：

| 断言 | 改坏方式 | 结果 |
| --- | --- | --- |
| F15-① `public/index.html 不应包含 "js/math.js"` | theme.toml `math=true` | `error: F15-①：public/index.html 不应包含 "js/math.js"`，exit 1 ✅ |
| F15-③ `public/index.html 不应包含 "js/search.js"` | theme.toml `pagefind=true` | `error: F15-③：public/index.html 不应包含 "js/search.js"`，exit 1 ✅ |
| F15-④ `public/index.html 不应包含 "sep-search-btn"` | 同上 | `error: F15-④：public/index.html 不应包含 "sep-search-btn"`，exit 1 ✅ |

其余负向断言（F8①-⑥、F1④⑤、F4b①、F5③④、F10①、F11①、F12④⑤）与上述断言共用同一个 `Assert::NotContains` 求值器（`tools/sepctl-core/src/fixtures/mod.rs`，phase! 宏统一执行）；求值器已被三条实证证伪能力，故其余条目判为"机制已验证、输入未逐条改坏"。这些 case 的输入（F8 的 zola.toml、F4b 的非法 ID 等）由套件自写，无法在不改产品代码的前提下从仓库侧改坏。

### 3.2 接受但未生效的旗标

逐一核对了 `--help` 全部参数。**发现 1 条实锤（MAJ-1）**：`theme-contract --theme / --templates / --readme / --allowlist` 四个旗标在 main.rs 解构时全部丢弃，传不存在路径照样 exit 0（复现命令见 ① MAJ-1）。

其余核过为**生效**（方式：E=实证，C=代码路径确认）：

| 旗标 | 判定 | 依据 |
| --- | --- | --- |
| `browser --no-js` | 生效（E） | nojs-injected 夹具：无旗标 exit 0，有旗标 exit 1（`nojs/main_paragraphs：main 里没有含实质文字的 <p>`） |
| `browser --perf-sample 0` | 生效（E） | summary `perf_samples` 2→0 |
| `browser --theme-follow` | 生效（C+E） | lib.rs:690 URL 后缀分支；带旗标跑通且报告正常 |
| `browser --concurrency` | 生效（C） | lib.rs worker 池按该值 spawn（`options.concurrency.max(1).min(total)`）；无低成本实证手段，未实测 |
| `browser --fail-on serious/critical/any` | 生效（C+单测） | `Threshold::from_fail_on` + `axe::exceeds` 有单测；**但非法值静默落到 serious**（MIN-2）。现有 5 个 fixture 无法隔离 serious-only 违规，三档差异未实证 |
| `browser --profile` | **未生效，有注释声明** | cmd/browser.rs:24"仍只保留 CLI 形状：T16 的分档"。属登记过的挂点，非撒谎；但 `--help` 文案未注明"忽略"，用户不可见 |
| `browser --only` / `--viewport` / `--theme` / `--port` / `--chrome-path` / `--out` | 生效（E） | 各抽验组合均按参数收敛矩阵；`--chrome-path` 见 3.3 |
| `lock --lock FILE` | 生效（E） | 传被篡改的锁文件副本 exit 1 |
| `lock --print` | 生效（C） | 渲染锁内容（T04 验收项） |
| `lock --check-latest` / `links`（默认构建） | 明确拒绝（E） | exit 2 + "此构建未启用 net 特性"提示，符合 ARCH §2.3 |
| `i18n --root` | 生效（E） | 传不存在根 exit 1 |
| `fixtures --case / --keep / --zola / --list-cases` | 生效（E） | `--case F15` 只跑 1 case；`--keep` 打印保留目录；`--zola` 指不存在路径 exit 3（环境缺失显式跳过，符合契约） |
| `audit --base-url` | 生效（E） | 传 `https://example.invalid/` 时站内 logo 全部变"图片来自站外"warn |
| `docs --check-links` | 明确拒绝（E） | exit 4 "未实现：docs --check-links"（登记过的挂点） |
| `prune --yes`（仓库根） | 生效（E） | 在仓库根执行被拒，exit 1 |
| `vendor-pins --check` | 装饰性但**已声明** | 代码与 gates.toml 注释均写明"只有这一种模式，旗标用于让门禁清单自解释" |
| `snapshot --update / --public` | 生效（E） | --update 幂等（见 ④）；--public 为 SEPSNAP_PUBLIC 兼容 |

### 3.3 静默跳过

| 场景 | 预期 | 实测 | 判定 |
| --- | --- | --- | --- |
| pagefind 缺失 + `browser --build` | 明确失败 | **exit 0 全绿**（PATH 剔除 pagefind 后与正常 PATH 输出无差别） | **缺陷 MAJ-2** |
| Chrome 缺失 + `browser --preflight` | exit 3 | **本机无法复现**：`--chrome-path /definitely/not/chrome` 会被静默回退到系统 Chrome（preflight JSON 透明：`source:"常见路径"`、`tried` 列表含坏路径；launch.rs:69-107 为三级回退链，单测 `missing_explicit_path_falls_back_and_explains` 证实是有意设计）。Chrome 缺失→exit 3 的代码路径存在（cmd/browser.rs `EXIT_SKIPPED` + hint），**待 CI**（Linux 无 Chrome runner）实测 | 设计如此，可辩护；但 CI 钉版 Chrome 的场景下静默回退值得复查 |
| Chrome 缺失 + 完整 run | exit 3（带原因） | 同上，本机不可达，**待 CI** | 代码路径存在 |
| 端口被占用 | —— | `error: 无法在 127.0.0.1:8899 启动静态服务器（端口被占用？）… os error 10048`，exit 1。exit 1 vs ARCH 的 4（IO 异常）存疑；且默认端口固定，多套件并发即撞（本机实录：工程师的 `browser --build` 占 8899 导致我的运行 10048） | 观察，Minor 级 |
| Chrome 启动抖动（并发双套件） | —— | `启动 Chrome 失败：…ExitStatus(21)`，exit 1，无重试；数分钟后重试成功，复现 3 次 | MIN-4 |

---

## ④ 等价性对照表（6 个旧脚本 vs 6 个新子命令）

| 旧脚本 | 新命令 | 通过态末行 | 退出码 | 篡改态对照 |
| --- | --- | --- | --- | --- |
| `check-site.py sep-site.toml` | `check-site sep-site.toml` | 两版逐字同：`sep-site.toml 校验通过：3 个顶层导航项` | 两版均 0 | 坏文件（bing service）/缺文件/非 .toml 后缀/含 `..` 路径：**两版均 exit 1**（4 组输入各测一对）✅ |
| `check-i18n.sh` | `i18n` | 末行逐字同：`i18n 校验通过：65 个键，模板引用 57 个` | 两版均 0 | warn 数：旧 8 条 vs 新 0 条（**有意变更**：8 键进显式白名单 `UNREFERENCED_ALLOW`，数量吻合）；BOM：旧 exit 1 / 新 exit 0（有意改进，见 M04）✅ |
| `verify-third-party-lock.py` | `lock` | 两版末行逐字同：`第三方完整性校验通过`；逐组行格式同：`ok <name> (N 个文件)`。组数：旧 14 / 新 15（+axe-core，T12 有意新增） | 两版均 0 | 改坏 littlefoot.js 1 字节：两版**错误原文逐字相同**（组名/期望/实际哈希一致），均 exit 1 ✅；缺文件：两版同样报"哈希不符"+空串哈希（MIN-1，行为一致） |
| `snapshot.py` / `snapshot.py --update` | `snapshot` / `snapshot --update` | 两版末行逐字同：`结构快照通过：4 个用例` | 两版均 0 | ARCH §6.7 四步：旧 `--update` 后 `git diff --exit-code tests/snapshots` = 0（幂等）；新 `--update` 后再 diff = 0（新旧等价）✅ |
| `fixture-build.sh` | `fixtures` | 两版末行逐字同：`fixture 构建通过`；耗时旧 24.3s / 新 10.5s | 两版均 0 | `math=true`：**新 exit 1（F15-①），旧 exit 0（空转）**——等价性在"负向断言"上只能由新实现提供，旧脚本同绿不构成证据（见 ③-1）⚠ |
| `jsonld-fixture.sh` | `jsonld` | 两版末行逐字同：`JSON-LD 转义 fixture 通过` | 两版均 0 | 未做篡改对照（T06 验收的四步法中负向由 fixtures F14 覆盖；本轮未单独改坏） |

已知且不计为差异的项：i18n warn 8→0（有意）、analytics 大小写（修 bug）、BOM（有意）、lock 组数（+axe 有意）、fixtures case 数 16→17（F15 有意，代码注释与常量一致）。

## ④b gates.toml 清单核对

- `gates --verify`：`门禁清单自检通过：15 条，3 条腿`，exit 0 ✅
- `EXPECTED_GATE_COUNT = 15`（gates.rs:100）== gates.toml 实际 `[[gate]]` 条数（15）== gates.toml 头部注释（"现在 15；T19 加 no-legacy-scripts 后变 16"）✅
- `gates --diff-legs`：差异集合恰为 `{browser}`，exit 0 ✅（输出有重复行，MIN-5）
- **指向未实现子命令的 gate：仅 1 条 —— `budgets`**（`metrics` 不是 gate；`metrics`/`version-check`/`reuse` 子命令本体 exit 4，`links` 默认构建 exit 2 并提示 feature）。实测：`budgets --budgets budgets.toml` → `未实现：budgets`，exit **4**。
- **T16 接线时会红的条目**：`budgets`（exit 4）必红，直到 T09 落地。其余 14 条在本基线全部实测 exit 0（含 `install-check`：`安装侧验收通过：两次构建（zola.toml / config.toml）0 warning`；browser 门为 linux 独有，本机抽验见 ⑤）。

## ⑤ 浏览器套件抽验（4 组，均 `--build`，json 报告已核对）

| 组合 | 退出码 | summary 摘要 |
| --- | --- | --- |
| `/demo/entry/` × 375x667 × dark | 0 | failed=0，全 0 |
| `/demo/math/` × 1280x900 × light | 0 | failed=0，全 0 |
| `/demo/code/` × 1280x900 × light | **1（预期红）** | axe serious=2：`color-contrast` ×2（"Elements must meet minimum color contrast ratio thresholds"），failed=1 |
| `/404.html` × 768x1024 × dark | 0 | failed=0，全 0 |

与预期完全一致：唯一红的是复制按钮对比度（工程师正在主线修复中）。全量 372 次加载未跑（按指示）。

## ⑥ 无法验证 / 待 CI 项

| 项 | 原因 |
| --- | --- |
| Chrome 全缺失 → `browser --preflight` exit 3、完整 run exit 3 | 本机必有系统 Chrome（三级回退链必然命中），无法在不动机器配置的前提下清空。代码路径存在（EXIT_SKIPPED + hint），**待 CI** Linux 无 Chrome runner 实测 |
| `gates.yml` 三腿 workflow 实跑、`manifest-compare`、时长预算 | 需要 CI 环境，**待 CI** |
| `lock --check-latest` / `links --features net` 联网行为 | 需 net 构建与外网，本轮按契约只验证了默认构建的 exit 2 拒绝 |
| `browser --fail-on` 三档（critical/serious/any）的行为差异 | 现有 5 个 fixture 无法隔离 serious-only 违规（所有违规页同时含 critical/其他类失败）；已验证代码路径与单测，**未实证**，如实标注 |
| `--concurrency` 的实际并发效果 | 无低成本观测手段；代码路径确认 worker 池按值生成。**未实证** |
| `metrics` / `budgets` / `version-check` 的真实行为 | 未实现（exit 4），无行为可验 |
| 全量 372 次加载浏览器套件 | 按指示未跑；4 组抽验覆盖 4 路由 × 4 视口 × 2 主题 |

## 附：环境与还原声明

- 基线 `a1c3feb`，worktree `C:/Users/ykla/Documents/zola-sep-qa-r1`；全部变异在 worktree 内进行，主工作区零改动（本报告文件除外）。
- 所有变异已还原并复跑为绿（还原方式见 ② 表末列）。结束时 worktree `git status` 干净后删除。
- 测试期间与工程师主线工作并发：其浏览器套件曾占用默认端口 8899（os error 10048）并疑似诱发 MIN-4 的 Chrome 启动失败；我的全部浏览器命令最终均以成功运行的结果为准，抖动数据如实记录。
