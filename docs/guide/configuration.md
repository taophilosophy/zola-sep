# 配置参考

原则：**新站点只用一份 `zola.toml`**。

- `[extra.sep]`：主题行为选项（全部默认值来自 `theme.toml`，站点只写需要覆盖的键）。
- `[extra.sep.site]`：站点身份（品牌、导航、仓库、编辑入口、分享图、语言显示名、
  构建器显示文案），键集与原 `site.toml` 相同。

## 兼容层（旧站点无需修改）

读取优先级（高 → 低）：

1. `zola.toml` 的 `[extra.sep.site]`（非空时生效）
2. 站点根目录 `site.toml`（2.x）
3. 站点根目录 `sep-site.toml`（1.x）
4. 无身份配置：品牌回退 `config.title`、描述回退 `config.description`，零配置可构建

新旧并存时 `sepctl check-site` 告警，实际以 `[extra.sep.site]` 为准。
`[build]` 表（构建器显示文案）同样可写在 `[extra.sep.site.build]` 或旧 `site.toml`。

## 站点身份示例

```toml
[extra.sep.site]
github = "https://github.com/you/repo"
license = "CC BY-SA 4.0"
logo = "logo.svg"             # static/ 内路径或绝对 URL
logo_dark = "logo-dark.svg"   # 可选，暗色主题用
logo_alt = "Site logo"
og_image = "og-cover.png"
edit_base = "https://github.com/you/repo/edit/main/"

[extra.sep.site.brand]
zh = "我的文档"
en = "My Docs"

[extra.sep.site.tagline]
zh = "副标题"
en = "Tagline"

[extra.sep.site.description]
zh = "分享与搜索描述"
en = "Description for meta"

[extra.sep.site.language_labels]
zh = "简体中文"
en = "English"

# 构建器显示文案（可选）
[extra.sep.site.build]
summary_title = { zh = "目录", en = "Catalog" }
home_fallback_title = { zh = "首页", en = "Home" }
supplement_suffix = { zh = "（补充材料）", en = " (Supplement)" }
date_formats = { zh = "{year}年{month}月{day}日", en = "{year}-{month}-{day}" }
reference_note_marker = "参考文献已转为脚注引用"

# 顶部导航；<48rem 自动进导航屏
[[extra.sep.site.nav]]
key = "nav_home"
path = "@/_index.md"                 # 站内页/分区
labels = { zh = "首页", en = "Home" }

[[extra.sep.site.nav]]
key = "nav_repo"
url = "https://github.com/you/repo"  # 外链
langs = ["zh"]                        # 语言过滤；旧名 langs 等价
labels = { zh = "仓库", en = "Repo" }
```

## 主题行为选项

全部键与默认值见 [README.md](../../README.md#extrasep-选项默认值以-themetoml-为准)；
逐页/逐分区覆盖用页面 front matter `[extra]`（如 `sidebar = false`、`outline = [2, 4]`、
`math = false`、`edit_link = false`），优先级：页面 → 父分区 → `[extra.sep]` → 内置默认。

完整旧版说明（侧栏数据契约、i18n 合并、页面组件、提示块、分析、安全边界等）保留在
[reference.md](reference.md)。

## 搜索与 Pagefind

- `pagefind = true` 时主题渲染搜索按钮；构建后必须对 `public/` 运行 Pagefind extended：
  `cargo install pagefind --features extended --locked`（或下载官方
  `pagefind_extended-*` 资产并校验 sha256）。
- `sepctl site build` 在 `pagefind` 在 PATH 时自动生成索引；未安装时跳过并告警。

## 主题预设

`preset = "sep-cn"` 启用 SEP 词条语义（作者/版次/pubinfo/`ScholarlyArticle` JSON-LD/
预设文案）。通用文档站保持默认空字符串。
