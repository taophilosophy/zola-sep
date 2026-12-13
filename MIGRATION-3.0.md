# MIGRATION 2.0：从 1.x 升级

| 项 | 值 |
| --- | --- |
| 目标版本 | 2.0.0 |
| 日期 | 2026-12-13 |
| 适用 | 使用 1.0–1.2.x 的站点与 CI |

2.0.0 是一次**契约清理 + 工具链替换**，不是视觉重做。破坏性变化集中在模板默认值、
CLI 与目录结构三处；正文、布局令牌与 `sep-site.toml` 的身份契约不变。

## 1. 破坏性变更

### 1.1 删除 `scripts/`（全部 6 个文件）

`check-site.py`、`check-i18n.sh`、`snapshot.py`、`fixture-build.sh`、`jsonld-fixture.sh`、
`verify-third-party-lock.py` 已全部由 Rust 子命令取代，目录整体删除。
自定义 CI 若还在调它们，会立刻失败——按下列映射改：

| 旧命令 | 新命令 |
| --- | --- |
| `python3 scripts/check-site.py sep-site.toml` | `sepctl check-site sep-site.toml` |
| `bash scripts/check-i18n.sh` | `sepctl i18n` |
| `python3 scripts/snapshot.py [--update]` | `sepctl snapshot [--update]` |
| `bash scripts/fixture-build.sh` | `sepctl fixtures` |
| `bash scripts/jsonld-fixture.sh` | `sepctl jsonld` |
| `python3 scripts/verify-third-party-lock.py` | `sepctl lock` |
| `cargo run --manifest-path tools/audit/...` | `sepctl audit public --expect-integrity` |

`sepctl` 的完整调用前缀（从站点根执行）：

```sh
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- <子命令>
```

主阅读站 `taophilosophy.github.io` 的 `package.json` 与 `.github/workflows/deploy.yml`
已各改一行调用上述命令；其它下游站点需自行同步。

### 1.2 `math` / `pagefind` 模板侧默认值由 `true` 改为 `false`

此前 `theme.toml` 写 `math = false` / `pagefind = false`，而 `base.html` 的模板回退却是
`true`，两者相反，`theme.toml` 自己却承诺"这些值同时是模板的内置回退"。

现在 `theme.toml` 是唯一真源，模板默认值与它一致。

- **装主题**的站点不受影响：`config.extra.sep` 与 `theme.toml` 递归合并，取值不变。
- **只复制 `templates/` 不装主题**的站点：原来默认加载 MathJax 与搜索 UI，现在默认关闭。
  需要它们时在站点 `zola.toml` 显式写 `[extra.sep] math = true` / `pagefind = true`。

### 1.3 删除死键 `toc_file`

`theme.toml` 曾声明 `toc_file`，但模板、CSS、JS 全仓零引用——按文档配置它不会有任何效果。
已删除；仍写在站点配置里的键会被 `sepctl check-site` 报为未知键，请移除。

### 1.4 `error_on_missing_language = true`

演示站启用了 Zola 的严格代码块语言检查：未标注或标注不存在的 code fence 会让构建失败。
这是有意的——静默渲染成灰块在文档站里很难被发现。若下游站点的历史内容有大量裸围栏，
可在自己的 `zola.toml` 里不启用该开关（它是站点配置，不属于主题契约）。

## 2. 新增能力（非破坏）

- **面包屑**：`breadcrumbs` 由死键变成真功能，取 `page.ancestors`，逐页可用
  `[extra].breadcrumbs = false` 关闭；新增 zh/en 词典键。首页与 404 不渲染。
- **语法高亮**：`[markdown.highlighting]` 用 class 模式 + github 明暗双主题。Zola 生成的
  `giallo-light.css` / `giallo-dark.css` 位于**输出根**，`audit --expect-integrity` 对它们
  有白名单；主题切换时 `theme.js` 同步调整样式表的 `media`。
- **代码配色**：代码块底色改为暖色令牌，不再用纯白；行间代码改为暖灰 + 边框；高对比度
  模式下复制按钮与代码容器保留系统色边框。未新增任何界面按钮。
- **Rust 门禁**：`tools/sepctl` 单一 CLI，`tools/audit` 并入；`gates.toml` 是门禁清单单一真源。
- **浏览器套件**：Rust CDP + 自托管 axe-core，31 页 × 6 视口 × 2 主题 = 372 次加载，
  覆盖 console、CSP（Log 域）、网络失败、DOM 结构、横向溢出、axe、no-JS 与性能采样。
- **`sepctl prune`**：按需裁剪随主题分发的静态资源（MathJax 17 MB、两套 CJK 字体各 2.6 MB）。

## 3. 工具链边界

生产与部署只依赖 `cargo` / `zola` / `pagefind` / `git`，没有 Node、npm、Bun、Python。
唯一例外是 GitHub 官方 action 内部的 Node 运行时（CI 平台实现，不进入产物）。
本地跑浏览器套件需要 Chrome/Chromium；`pagefind` 必须是 extended 构建：

```sh
cargo install pagefind --features extended --locked
```

`pagefind --version` **不暴露**构建风味，不能用它判断是否 extended；升级版本时按 README
的步骤解压一个中文分片，确认里面有词级切分。
