# 主题仓安全审计与修复（2026-12-24）

- 审计对象：`taophilosophy/zola-sep`，基线钉定提交 **`95ac726daf39f8702b56e32201377e748954d330`**（424 个跟踪文件）
- 独立同口径审计产物（inventory／findings／报告）：SEP-CN `specs/084-theme-security-audit/results/`
- 修复链：`14a7f67`（clippy 门禁）→ **`01fee60`**（7 项确认缺陷修复＋回归测试）
- 方式：独立读码与临时解包验证（审计阶段）＋并行子代理按互不重叠文件面修复与回归＋主代理统一审查、全量回归（2026-12-24）

## 1 发现与处置

| ID | 级别 | 位置（基线 95ac726） | 问题 | 处置 |
| ---- | ---- | ---- | ---- | ---- |
| SEC-084-01 | medium | `tools/sepctl-site/src/gitbook.rs:629` | GitBook 暂存 Markdown 路径未校验 `\`／控制字符／`..` 与输出根包含，Unix 可越出 `content/` 写文件 | **已修复（`01fee60`）**：`walk_files` 入口拒绝反斜杠/控制字符/非法组件；`.gitbook.yaml` root/summary/readme 严格校验并 canonicalize 包含；全部输出经 `write_under` 安全相对路径＋父目录 canonicalize 根包含校验；新增跨平台单测＋`#[cfg(unix)]` 反斜杠目录/文件越界回归 (`tests/sec084_a.rs`) |
| SEC-084-02 | medium | `.github/workflows/gates.yml:148` | `run: ${{ join(matrix.run, ' ') }}` 将 PR 可控 `tools/gates.toml` 命令数组插值进 shell | **已修复（`01fee60`）**：matrix 只输出 `id`/`timeout_min`；执行固定调用 `sepctl gates --run --leg "$LEG" --only "$GATE_ID"`（leg/id 经 step `env`，Rust `Command` 参数数组直跑，不经 shell）；plan 先跑 `gates --verify`；`verify` 拒绝非法 id 与 `run` 中的 shell 元字符；补静态与单测回归 |
| SEC-084-03 | low | `.github/workflows/gates.yml:108` | Windows `choco install unzip` 未钉版／校验和 | **已修复（`01fee60`）**：移除 `choco install unzip`；Windows 步骤改为只校验 runner 已带 `unzip` 或 `7z`（`taiki-e/install-action` 缺失 unzip 时回退 7z），无工具则明确失败，不再临时下载未钉版包 |
| SEC-084-04 | low | `tools/sepctl-core/src/sitecheck.rs:522`、`audit.rs:403` | Windows percent-decode 反斜杠／盘符绕过包含检查 | **已修复（`01fee60`）**：新增共享 `safe_relative_path`（拒绝控制字符、反斜杠、冒号/盘符、越界 `..`，仅普通组件）与 `contained_existing_file`（canonicalize 后根包含）；`sitecheck`、`audit::local_exists` 接入并补跨平台形态输入＋Windows 端到端回归 |
| SEC-084-05 | low | `tools/sepctl-site/src/main.rs:996` | zh README alias 直接拼入 TOML 字符串，未转义 | **已修复（`01fee60`）**：新增 `zh_dir_alias_line` 校验目录并统一 `toml_string` 输出（含普通页面 alias）；补 `"`／非法路径回归测试 |
| SEC-084-06 | low | `tools/sepctl-browser/src/server.rs:198` | 本地静态服务器未拒绝 Windows `Component::Prefix`（驱动器相对路径） | **已修复（`01fee60`）**：`resolve` 改用 `safe_relative_path(..., false)` 只允许普通组件；读取前 `contained_existing_file` canonicalize 包含检查；补 `C:foo`、`%5c..`、目录 index 等回归 |
| SEC-084-07 | info | `tools/sepctl-core/src/report_merge.rs:113` | 合并 JUnit XML 的 `id`／`message` 未转义 | **已修复（`01fee60`）**：新增 `xml_escape` 转义 `& < > " '` 并应用于 `testcase name` 与 `failure message`；补转义与 XML 解析还原测试 |
| SEC-084-08 | low | `tools/sepctl-browser/src/launch.rs:198` | CI 下 Chrome `--no-sandbox` | 已接受风险（不实施行为变更） |
| SEC-084-09 | info | `.github/workflows/compat.yml:35` | 周兼容作业刻意运行未钉版最新 Zola，仅只读权限 | 已接受风险（不实施行为变更） |

## 2 回归验证（主代理实跑，2026-12-24，Windows win32 x64）

| 检查 | 结果 |
| ---- | ---- |
| `cargo fmt --all --check`（`tools/`） | 通过 |
| `cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets -- -D warnings -D unsafe_code` | 通过（exit 0） |
| `cargo test --workspace --locked`（`tools/`） | **303 passed / 0 failed / 0 ignored**（13+10+8+72+132+61+0+0+7） |
| `sepctl gates --verify` | 通过：17 条、3 条腿 |
| `sepctl gates --diff-legs` | 通过：差异仅 `{browser}` |
| `sepctl gates --leg linux --format json` | 17 条，仅含 `id`/`timeout_min`；含 `clippy` |
| `sepctl gates --run --leg linux --except browser` | **16 条全绿，0 失败**（含 build／check-links／check-site／snapshot／i18n／fixtures／jsonld／lock／audit／theme-contract／budgets／install-check／docs／clippy／vendor-pins／no-legacy-scripts） |
| `sepctl docs --check-commands`／`vendor-pins --check` | 通过（17 条门禁内部一致；9 个文件钉值一致） |
| 额外产物检查（子代理/主代理） | `sepctl linkcheck public`：pages=38 links=293 broken=0 ignored=0；`sepctl audit public --expect-integrity`：38 HTML／0 告警 |

- 平台限制：`tests/sec084_a.rs` 的 GitBook 反斜杠文件系统回归与 `sitecheck` 的 Windows 端到端 case 按 `cfg(unix)`／`cfg(windows)` 区分；本机为 Windows，`sec084_a` 仅编译不执行，Unix 端由 CI 跑；Windows 专属 case 已在本机实跑通过。跨平台 `safe_relative_path` 输入形态测试在 Windows 实跑覆盖。
- 历史归档文档 `docs/2026-12-12-audit/` 保留旧设计片段，不改写历史；现行 `tools/gates.toml`、`gates.yml`、`tools/README`/`docs` 已与现行实现一致（`docs --check-commands` 通过）。

## 3 残余风险与说明

- 两项已接受风险（SEC-084-08／09）保持原设计；如未来引入自托管 runner 或扩大兼容作业权限，需重新评估。
- 审计阶段未运行线上浏览器全量扫描与部署；本轮以本地 Rust 测试、clippy／fmt、门禁清单校验与本地文本门禁执行为准，不宣称未核证的标准符合性。
- 历史审计文档 `SECURITY-AUDIT-2026-12-08/09/23.md` 保留原状作为历史证据；本档记录 2026-12-24 审计发现与整改。
- 主仓（SEP-CN）对应的独立审计与记录见 `specs/078-independent-security-audit/` 与 `specs/084-theme-security-audit/`。
