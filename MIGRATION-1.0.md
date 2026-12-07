# 从 0.4.x 升级到 1.0.0

1.0.0 冻结主题契约。页面 front matter、`sep-site.toml` 字段与 `badge`/`image`/`figure`
组件名保持不变；需要处理的是 i18n 文件位置与扩展方式。

## 1. i18n：主题词典搬家，站点只写差量

- 主题默认词典从 `i18n/zh.toml`、`i18n/en.toml` 移到
  `static/sep-i18n/zh.toml`、`static/sep-i18n/en.toml`。
- 站点根目录的 `i18n/<lang>.toml` 仍然是站点覆盖层，但现在**只写需要改的键**，
  不用再整份复制主题词典；缺键自动回退主题默认值。
- 如果站点此前把主题词典整份复制到了根 `i18n/`，建议删掉未改动的键，只保留差量。
- 主题目录名不再参与文案加载：`git submodule add ... themes/任意名` 都能读到主题词典。
- `anchor-link.html` 的“锚点链接”文案也走同一套主题词典，不再硬编码主题目录名。

## 2. 扩展：优先用 block

`base.html` 新增四个 block：

| block | 位置 |
| ---- | ---- |
| `head_extra` | `</head>` 前 |
| `content_before` / `content_after` | 正文前后 |
| `body_end` | 页脚之后、脚本之前 |

站点模板覆盖时可用 `{{ super() }}` 保留父内容；不需要再复制整份 `partials/head.html`
或 `base.html`。已有 `toc`、`scripts` block 保持不变。

## 3. 组件

- `badge` 的 `type` 只接受 `note/tip/important/warning/caution/danger/info`，
  其他值按 `tip` 渲染。
- `image`/`figure` 接受少量透传属性（`fetchpriority`、`sizes`、`role`、`aria-label` 等）。
- `figure` 支持块形式 body 作为 HTML 图注：

```markdown
{% <figure src="assets/pic.png" alt="说明"> %}
图注可以用 <strong>HTML</strong>。
{% </figure> %}
```

- 组件名与调用方式不变，现有内容无需改写。

## 4. 构建与 CI

- 需要 Zola 0.23.6（Tera 2.4，组件隐式参数）。旧版 Zola 不支持 `@lang` 等隐式参数。
- 仓库不依赖 Node/Bun，也没有 npm 脚本；直接用 Zola 与随仓校验脚本：

```sh
zola build                        # 演示站
zola check --skip-external-links  # 链接检查
bash scripts/check-i18n.sh        # 词典键集与模板引用校验
bash scripts/fixture-build.sh     # 改名/无站点身份/单语/RTL fixture
```

- 若站点有自定义 CI，建议在主题目录运行 `bash scripts/check-i18n.sh`，并追加 fixture 脚本。
- 搜索索引由 Pagefind 独立二进制在构建后生成（中文用 `pagefind_extended`），不需要 npm/npx。

## 5. 已知差异

- 结构化数据使用 schema.org 微数据（`ScholarlyArticle`），不是 JSON-LD；
  Zola/Tera 没有 JSON 编码过滤器，微数据可避免手写 JSON 的转义风险。
- 提示块标题通过 CSS 变量注入，词典值不能含双引号、反斜杠或换行（CI 校验）。
- `base-bare.html` 是新增骨架；若站点曾覆盖 `404.html`，可改为 `extends "base-bare.html"`，
  或保留原覆盖（仍可用）。
