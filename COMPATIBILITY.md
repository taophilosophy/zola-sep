# COMPATIBILITY：上游 Zola 兼容矩阵

| Zola 版本 | 支持状态 | 说明 |
| --- | --- | --- |
| 0.23.6 | 支持（基准） | 本主题的全部模板、组件与门禁以该版本为准；CI 固定该版本跑全套门禁。 |
| < 0.23.6 | 不支持 | 主题使用 Tera 2 的组件语法（`{% component %}`）、`get_hash`、`load_data` 与 `[markdown.highlighting]` 的 class 模式，旧版无法求值。 |
| > 0.23.6 | 追踪中 | 每周 compat 作业用**最新版** Zola 构建并做站内链接检查；失败自动开 issue，不阻断 PR。 |

## 主题版本 ↔ Zola 版本

| 主题版本 | 需要的最低 Zola | 支持窗口 | 相对上一版的 Zola 依赖变化 |
| --- | --- | --- | --- |
| 3.3.x（当前，2027-01-02 发布） | 0.23.6 | 现行维护版 | 新增：`resize_image`（T-22 响应式图片）、`ignored_static`（T-21）、`sass/css/*.scss` 样式源（grass 编译；Zola 无条件编译主题 `sass/`，站点无需开 `compile_sass`）、`templates/rss.xml` 摘要版 RSS、官方 `[translations]` 覆盖层、`page.word_count` 字数行、sitemap 阈值预警；3.2 的行为变更见 `MIGRATION-3.2.md` |
| 3.2.x | 0.23.6 | 仍可用，只接安全修复 | `resize_image`（T-22）、`ignored_static`（T-21）、`hidden`、`page.backlinks`／`reading_time` 消费 |
| 3.0.x | 0.23.6 | 已停止功能更新 | Tera 2 组件语法（`{% component %}`）、`load_data` |
| 2.x | 0.19.x–0.22.x | 已停止维护 | 无 Tera 2 组件；`zola.toml` 用 `site.toml`／`sep-site.toml` 声明站点身份 |
| 1.x | 0.19.x 及更早 | 归档 | 早期 GitBook 布局适配 |

- 上表的「最低 Zola」与 `theme.toml` 的 `min_version` 必须一致；`sepctl vendor-pins --check`
  会断言 `min_version` 与 CI 里钉的 `zola@X` 相符，二者任一改动都会红。
- 3.2 是当前维护版；3.1 及更早只接安全修复。跨大版本升级请先读对应的 `MIGRATION-*.md`
  （3.0、3.2），再跑 `sepctl fixtures` 与 `sepctl gates`。
- 主题**不**承诺在低于 `min_version` 的 Zola 上可构建：模板用了该版本才有的过滤器与
  组件作用域语义，低版本会直接求值失败，不是"降级可用"。

| 项 | 值 |
| --- | --- |
| `theme.toml` 的 `min_version` | 0.23.6 |
| 维护工具链 | Rust stable 滚动（当前 1.101.0；edition 2024／resolver 3）；Windows 为 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw（不用 MSVC、不引入 GNU 工具） |
| 搜索钉值 | Pagefind 1.6.0 extended（SHA-256 校验；`sepctl vendor-pins --check` 守一致） |
| 最近人工核验日期 | 2027-01-01 |
| 核验方式 | `zola build`、`zola check --skip-external-links`、32 个契约 fixture（200 断言 / 43 次构建）、浏览器矩阵（38 个 HTML 页 × 6 视口/主题组合 = 456 次加载；同页变体串行、跨页并发） |
| 上游发布分支 | <https://github.com/getzola/zola/releases> |

## 版本升级时要检查什么

1. **组件语法**：`templates/partials/sep-defaults.html` 是 component（`{% component %}`），
   模板侧默认值收敛在此；上游若改组件作用域语义，先跑 `sepctl fixtures` 与 `sepctl theme-contract`。
2. **高亮产物名**：Zola 把配色表生成到输出根（`giallo-light.css` / `giallo-dark.css`），
   文件名或路径改变会同时影响 `head-assets.html` 与 `audit` 的白名单。
3. **`get_url` 与 base_url**：浏览器套件的 `--build` 用本地 base_url 重建到临时目录；
   若上游改变 `get_url` 对绝对路径的处理，报告会出现"本地 HTML + 线上资源"的混合加载。
4. **Pagefind**：主题不绑定 Pagefind 版本，但 CI 钉 1.6.0 与 sha256（`vendor-pins --check`）。
   升级时按顺序改 workflows 的 env、`THIRD-PARTY.lock` 与 composite action 注释，三处必须一致。

两处版本号（本表与 `theme.toml` 的 `min_version`）需人工保持同步；
升级 Zola 基准版本时请一并更新核验日期，避免矩阵看起来仍然有效。
