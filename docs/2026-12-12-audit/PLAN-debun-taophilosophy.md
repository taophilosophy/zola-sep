# 主阅读站去 Bun 改造方案（只做方案，本轮不实施）

| 项 | 值 |
| --- | --- |
| 对象 | `C:/Users/ykla/Documents/taophilosophy.github.io`（`taophilosophy/taophilosophy.github.io`） |
| 本轮范围 | 只写方案；主题仓 2.0.0 已删 `scripts/`，主站那两行调用**已同步修改**，其余不动 |
| 核实日期 | 2026-12-13 |
| 核实方式 | 直接读取主站 `package.json`、`.github/workflows/deploy.yml` 与 `quality.yml`，不猜测 |

## 1. 现状（逐条可复查）

| 现物 | 位置 | 实际作用 |
| --- | --- | --- |
| `python3 themes/zola-sep/scripts/check-site.py sep-site.toml` | `package.json:13`、`deploy.yml:180` | 站点身份契约。**主题 2.0.0 删除该脚本后必然失败，已随主题改造改成 sepctl 调用**。 |
| `python3 tools/linkcheck.py public` | `package.json:13,15`、`deploy.yml:182` | 产物链接检查 |
| `python3 tools/eager_first_image.py public` | `deploy.yml:174` | 首屏图片 eager 标记 |
| `python3 tools/metrics.py` | `deploy.yml:176` | 体积度量 |
| `bun install --frozen-lockfile` + `bun run test:quality` | `quality.yml:49,61` | **Bun 的唯一实际用途**：Playwright + axe 浏览器测试 |
| `setup-bun` | `quality.yml:44` | 只为上一条服务 |
| `builder/`（Rust） | 主站仓库 | 内容转换器；`gitbook2zola.ts` 在本轮检索的 workflow 中**没有被调用**，不能断言它已废弃 |
| `@axe-core/playwright` 4.14.1 | `package.json` devDependencies | 与主题仓 vendored 的 axe-core 4.14.1 同版本，可做对照 |

结论：主站的**构建与部署本身是 Zola + Rust + Pagefind，不是 Bun**。Bun 只承载浏览器 QA。
因此"去 Bun"的真实工作量等于"把 `tests/quality` 的断言等价迁到 `sepctl browser`"。

## 2. 第一优先动作（已完成）

`package.json:13` 与 `deploy.yml:180` 两处旧调用改成：

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- check-site sep-site.toml
```

注意：这条命令要求 `themes/zola-sep` 子模块已经更新到 2.0.0 或更新版本；
部署流程里 `git submodule update --init` 必须先于这一步。

## 3. 迁移顺序（每步都是可回滚点）

1. **对照跑通**（不删任何东西）：在相同构建产物上分别跑
   `bun run test:quality` 与 `sepctl browser --target local --build`，
   逐条比对 console 条目、axe 违规集合与网络失败集合。
   "等价"的判定：两边对同一批页面给出**相同的失败集合**；允许新套件多报（原套件漏报），
   不允许新套件少报。
2. **保留双跑两周**：`quality.yml` 里两套并行，新套件为必红门禁，旧套件暂不删。
3. **替换浏览器 QA**：`quality.yml` 只留 `cargo run ... sepctl browser ...`，
   删 `setup-bun`、`bun install`、`bun run test:quality` 与三个 JS 依赖。
4. **替换 Python 工具**：按主题仓 `tools/sepctl` 的对应子命令逐条迁：
   - `tools/metrics.py` → `sepctl metrics` / `budgets`
   - `tools/linkcheck.py` → `sepctl links`（需 `--features net`，当前尚未实现）
   - `tools/eager_first_image.py` → `sepctl content-lint --eager-first-image`（未实现，属新增需求）
5. **收尾**：删 `bun.lock`、`node_modules/`、`package.json` 的 devDependencies；
   若 `builder/gitbook2zola.ts` 仍在使用，则它所在的工具链需要单独评估，
   **不能用"应该没用了"来下结论**。

## 4. 风险

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| 主题 `scripts/` 已删而主站子模块未更新 | 部署立即红 | 先更新子模块指针再合并主题 2.0.0 |
| `sepctl links` 与 content-lint 尚未实现 | 第 4 步无法完成 | 分步上线；先完成浏览器 QA 替换，Python 工具留在后续 |
| 远程全量浏览器矩阵未实现 | 线上站只有 HTTP 存活检查 | `sepctl browser --target remote` 落地后补进 `compat.yml` |
| 中文字体渲染跨 OS 差异 | Windows 本机与 Linux runner 的截图不同 | 只比规则判定（console/axe/布局），不比像素 |

预估工作量：第 1–3 步约 1 个迭代；第 4 步取决于两个未实现子命令，另计。
