# MIGRATION-2.0

本文件是 zola-sep 2.0 的迁移计划。1.x 只新增可选键与组件，不改变既有键语义；
2.0 才统一命名与默认行为。计划中的每一项都会先在 1.x 提供兼容写法，2.0 再移除旧名。

## 1. 命名统一：`outline` → `outline_level`

- 1.x：`outline` 与 `outline_level` 同时接受，页面、父分区、站点三级都可用。
  同名同层时 `outline` 优先（保证既有站点行为不变）。
- 2.0：只认 `outline_level`；`outline` 在构建时打印弃用提示并忽略。
- 迁移动作：把 `theme.toml`、`zola.toml` 与页面 `[extra]` 里的 `outline` 全部改为
  `outline_level`。fixture 的旧写法用例保留到 2.0 发布时删除。

## 2. 侧栏数据：`sidebar.json` 成为首选

- 1.x：`sidebar.<lang>.json` → `sidebar.json` → `sidebar_source` 片段 → section 树。
  数据文件可选，缺失时行为与 1.1 相同。
- 2.0：数据文件仍是可选；没有数据文件时继续回退 section 树，不改为强制。
  变化只在渲染策略：`collapsed` 的默认值与当前分组裁剪逻辑在 2.0 固定为
  “当前分组与祖先展开、其余只给分区链接”。
- 迁移动作：由构建器生成 `sidebar.json`（结构见 README），把 SUMMARY 顺序、
  逐语言标题与外部链接写进数据文件；不再依赖 `[extra] sidebar = "closed"` 控制折叠。

## 3. i18n：词典与配置层并存

- 1.x：词典（`static/sep-i18n/*.toml` 与站点 `i18n/*.toml`）六层合并，
  `[extra.sep.i18n.<lang>]` 是最高的第七层。
- 2.0：保持两层机制不变。理由：`anchor-link.html` 的上下文没有 `config`，
  只有 `load_data` 能读到默认词典；配置层无法替代词典。
- 迁移动作：无强制动作。优先用 `[extra.sep.i18n.<lang>]` 覆盖少量文案；
  需要按语言整份替换时继续用站点 `i18n/<lang>.toml`。

## 4. 功能开关的默认值

- 1.x 默认：`math = true`、`lightbox = true`、`copy_code = true`、
  `integrity = true`、`pagefind = true`。
- 2.0：默认值不变。`pagefind` 改为“检测不到 `public/pagefind/` 时自动关闭”
  （构建后索引不存在就不渲染搜索框），站点仍可显式覆盖。
- 迁移动作：无。

## 5. 安全与结构化数据

- JSON-LD 已在 1.2 替换微数据；2.0 不再输出任何 `itemprop` 微数据。
- SRI 默认开启；2.0 保持全站 `integrity` 开关，不引入逐资源开关。
- `javascript:` / `data:` / `vbscript:` / `file:` 的过滤从导航/侧栏扩展到所有
  由配置读取的 URL（`sep-site.toml` 的 `github`、`edit_base`、`logo`、`og_image`）。

## 6. 浏览器级验收的位置

主题仓维持“使用者零 Node/Bun”的契约：构建、结构快照、契约 fixture 与 Rust 产物审计
都在主题仓 CI 内完成；浏览器交互（导航屏焦点、搜索、CSP 不拦资源、axe）继续在
站点壳仓的 `tests/quality/` 运行。2.0 若要求主题仓独立浏览器验收，需先决定是否接受
维护侧重新引入 Bun/Playwright，并同步 README 的“零 Node”表述。

## 7. 2.0 发布检查清单

- [ ] `outline` 弃用提示与 fixture 旧写法用例删除
- [ ] `pagefind` 自动检测上线
- [ ] 全站 URL scheme 过滤覆盖 `sep-site.toml` 全部字段
- [ ] README 配置表与 MIGRATION-2.0 对齐
- [ ] 快照与 fixture 在 2.0 发布前全量复跑
- [ ] 主版本号、CHANGELOG 与主题仓 tag 同步
