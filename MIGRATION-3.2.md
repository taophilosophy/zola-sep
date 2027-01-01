# MIGRATION 3.2：从 3.0.x／3.1.x 升级

| 项 | 值 |
| --- | --- |
| 目标版本 | 3.2.0 |
| 日期 | 2026-12-30 |
| 适用 | 使用 3.0.x–3.1.x 的站点与 CI |

3.2.0 是**语义对齐 + 严格校验**：模板补齐 Zola 0.23 已提供但主题未消费的原生字段
（`hidden`、`page.backlinks`、`page.reading_time`），并把写错的 `[extra.sep]` 配置从
「静默回退」改为「构建失败」。

## 1. 破坏性变更

### 1.1 配置 fail-fast：写错即构建失败（specs/086 T-14）

以下三种配置错误此前会被静默忽略或回退默认值，3.2 起 `base.html` 顶层直接 `throw`，
`zola build` 非零退出并在 stderr 给出键名：

| 配置 | 3.1 及以前 | 3.2 起 |
| --- | --- | --- |
| `[extra.sep].preset` 不是 `""` 或 `"sep-cn"` | 静默当作未启用预设 | 构建失败：`[extra.sep] unknown preset: <值>` |
| `[extra.sep].outline`／页面 `[extra].outline` 不是 `false`／数字／`[min, max]`／`"deep"` | 回退 `[2, 3]` | 构建失败：`[extra.sep] invalid outline (expect false \| number \| [min,max] \| "deep")` |
| `csp_extra` 含双引号、换行或回车 | 可能破坏 meta 属性／CSP | 构建失败：`[extra.sep] csp_extra must not contain double quotes or line breaks` |

**不设逃生阀**（裁定：立即 throw）。修复方式：

```toml
[extra.sep]
preset = "sep-cn"        # 或删掉该键（默认 ""）
outline = [2, 3]         # 或 false / 2 / "deep"
csp_extra = ""           # 需要追加指令时只写单引号与空格
```

### 1.2 `hidden` 双读与索引行为（specs/086 T-10）

- 主题同时识别 Zola 0.23 的原生 `hidden = true`（页面／分区 front matter）与旧写法
  `[extra].hidden = true`，两者归一为「隐藏」：不出现在分区列表与侧栏目录、不进
  sitemap（原生 hidden 由 Zola 排除，`[extra].hidden` 由主题 `sitemap.xml` 排除）。
- **旧写法 `[extra].hidden` 保留到 4.0**，4.0 移除；新内容与构建器一律写原生
  `hidden = true`。
- 隐藏页与 `[extra].noindex = true`／`[extra].stub = true` 的页面现在统一输出
  `<meta name="robots" content="noindex, follow">`，且不再带 `data-pagefind-body`
  （改为 `data-pagefind-ignore`）。Pagefind 会跳过 noindex 页面（实测），因此这些页面
  从此**不进搜索索引**；3.1 及以前它们仍会被 Pagefind 收录。
- `noindex`／`stub` 页仍出现在分区列表与侧栏目录（可访问、可导航，只是不索引）；
  `hidden` 页不出现在列表与目录（但 URL 仍渲染可达）。
- 若站点希望某页被搜索收录，请不要给它 `hidden`／`noindex`／`stub`。

### 1.3 CSP 分档与提示块静态文案（specs/086 T-16）

- 提示块（`> [!NOTE]` 等）的标题文案从 `head.html` 的内联 `<style>` 改为
  `sass/css/components.scss`（3.2.0 时位于 `static/css/components.css`，未发布 3.2.x 已迁入
  `sass/css/`，构建输出仍为 `public/css/components.css`）的静态规则：默认英文
  （Note／Tip／Important／Warning／Caution）兜底，`:lang(zh)` 覆盖中文（注意／提示／重要／警告／谨慎）。
  其它语言回退英文。
- `templates/partials/head.html` 不再输出内联 `<style>`；i18n 词典的 `alert_note`／
  `alert_tip`／`alert_important`／`alert_warning`／`alert_caution` 五个键已移除。若站点
  在 `[extra.sep.i18n.<lang>]` 里覆盖过这些键，需改为在站点 CSS 里覆盖
  `.markdown-alert-*::before { content: "…" }`（否则 `sepctl i18n` 会报键不在词典）。
- `csp.html` 的 `style-src` 按 `math_on` 分档：`math = false` 时只有 `'self'`（页面已无
  内联样式），`math = true` 时保留 `'unsafe-inline'`（MathJax 运行时会写内联样式）。
  既有 `csp = true` 且 `math = false` 的站点从此获得更严的样式策略；若站点自行注入
  内联样式，请改用外部 CSS 或自行在 `csp_extra` 追加（不推荐）。

### 1.4 默认开启的两个新块（预设站点可见变化）

`[extra.sep].backlinks` 与 `[extra.sep].reading_time` 默认值都是 `"auto"`：通用站点
关闭，`preset = "sep-cn"` 的站点默认开启。升级到 3.2 后，SEP 预设站点的词条页会在
标题下出现阅读时长、文末出现「被以下条目引用」区块（有入链时）。不需要时显式写
`false`：

```toml
[extra.sep]
backlinks = false
reading_time = false
```

### 1.5 主题词典迁出 `static/sep-i18n/`

3.1 及以前主题自带 `static/sep-i18n/{zh,en}.toml` 与 `static/sep-i18n/presets/<preset>/{zh,en}.toml`，
Zola 会把主题 static 无条件发布到下游站点根的 `/sep-i18n/*.toml`。3.2 起这两层改由
`theme.toml` 的 `[extra.sep.i18n_defaults.<lang>]` 与 `[extra.sep.preset_i18n_defaults.<preset>.<lang>]`
承载，站点层覆盖方式不变：

- 站点 `i18n/<lang>.toml`、`[extra.sep.i18n.<lang>]` 仍是最高的两层覆盖；
- 旧站点放在 `static/sep-i18n/<lang>.toml` 或根目录 `sep-i18n/<lang>.toml` 的差量文件仍被读取；
- 若站点直接引用 `https://…/sep-i18n/zh.toml` 这类主题词典 URL，请改为在站点 `static/` 下自备文件；
- `sepctl i18n` 改为解析 `theme.toml`，报错文案里的路径也随之改为 `[extra.sep.i18n_defaults.*]`。

### 1.6 其他可见行为变化

- **编辑链接文案**：不再硬编码"在 GitHub 上编辑此页"，改为词典键 `edit_page`（默认
  "编辑此页"／"Edit this page"），站点可在 `[extra.sep.i18n.<lang>]` 覆盖。
- **同一页只输出一个 `rel=icon`**：`[extra.sep.site]` 同时配置 `icon_svg` 与 `favicon` 时，
  `icon_svg` 优先，`favicon` 链接不再重复输出（此前两处各输出一条）。
- **feed 自动发现**：空分区（没有正文页）不再输出 feed 链接；非默认语言的站点 feed 自动发现
  URL 显式带语言前缀（`/<lang>/atom.xml`）；`atom.xml` 的 `<updated>` 恒存在（缺日期用纪元
  时间兜底），摘要先解一次 HTML 实体再按 XML 转义。
- **`rel=license` 收紧**：`site.license_url` 含控制字符或非 `http(s)/mailto/tel` 的 scheme
  时不再输出（此前原样输出）。
- **新增主题选项**（可覆盖，均有兼容默认值）：`doc_key_pattern`、`toc_skip_key`、
  `sitemap_stylesheet`。
- **不再随主题发布 `security.txt`**：`static/security.txt` 与 `static/.well-known/security.txt`
  已移除（此前使用主题的站点都会在站点根多出一份指向主题仓的安全联系入口）。`security.txt`
  属源站级文件（RFC 9116），请在站点 `static/` 下自备；演示站的入口由根域壳站负责。

## 2. 新增能力（非破坏）

- **被引用区块**（T-11）：`backlinks`（`true`／`false`／`"auto"`，默认 `"auto"`）与
  `backlinks_limit`（整数，默认 `50`）；读 Zola 0.23 的 `page.backlinks`，空则不输出，
  超出上限显示「其余 N 条略」（i18n 键 `backlinks_more`）。
- **阅读时长**（T-12）：`reading_time`（`true`／`false`／`"auto"`，默认 `"auto"`）；
  读 `page.reading_time`，文案取 i18n 键 `reading_time`（`$NUMBER` 占位，中文「约 N 分钟」）。
- 两个开关的 `"auto"` 都表示「跟随预设」：`sep-cn` 开、通用站关；显式 `true`／`false`
  可覆盖任一预设。
- **Atom feed**（T-13）：`templates/atom.xml` 覆盖内置模板（作者优先读 `[extra].authors`，
  回退顶层 `authors`／`config.author`；条目为纯文本摘要而非整页 HTML）；head 在卷分区
  `generate_feeds = true`（卷内页继承该卷 feed）或站点 `config.generate_feeds = true` 时
  输出 feed 自动发现链接。构建器 `sepctl site build` 为卷分区写 `generate_feeds = true`、
  为词条页写 `date`（实质修订日优先、回退首次发布日）、为骨架／目录／无版本辅助页写
  `include_in_feeds = false`。
- **作者索引 `/authors/`**（T-15）：构建器聚合 zh 词条 `extra.authors`（用
  `zh/ren-ming-biao.md` 归一别名与中文译名），写 `content/authors.json` 与
  `content/authors.md`；主题 `templates/authors.html` 渲染 A–Z 单页（26 节锚点齐全）。
  不启 taxonomy、不建 per-author URL。`authors.json` 是构建期数据，需在站点
  `zola.toml` 的 `ignored_content` 加 `**/authors.json`（`sepctl site build` 也会清理）。
- **构建期数据迁 `static/`**（T-21）：`sepctl site build` 现在把 `toc.<lang>.json`、
  `toc.doc.<卷>.<lang>.json`、`toc.catalog.<卷>.<lang>.json` 写到站点 `static/`
  （**同时**仍写一份到 `content/` 作过渡）。迁移原因：`content/` 是内容树，构建期数据
  混在里面只能靠 `ignored_content` 挡，且容易与真实内容页混淆；`static/` 用
  `ignored_static` 精确排除更干净。**模板无需改动**——实测 Zola 0.23.6 的 `load_data`
  搜索顺序是 **static 优先于 content**，`load_data(path="toc.zh.json")` 自动命中新位置。
  站点若尚未配置 `ignored_static`，请在 `zola.toml` 补：

  ```toml
  ignored_static = ["**/toc.*.json", "**/toc.json", "**/sidebar*.json"]
  ```

  必须带 `**/`：实测 `ignored_static` 与 `ignored_content` 一样按**完整路径**匹配，
  裸 `toc.*.json` 只命中根层字面名，命不中嵌套文件。

## 3. 升级检查清单

1. 全局搜索 `preset =`、`outline =`、`csp_extra =`，确认没有 3.2 会拒绝的取值。
2. 把 `[extra].hidden = true` 改为原生 `hidden = true`（旧写法仍可用，4.0 移除）。
3. 确认隐藏页／noindex 页不再需要被 Pagefind 收录；需要则去掉对应标记。
4. 预设站点如不需要新块，显式写 `backlinks = false`／`reading_time = false`。
5. 站点 `zola.toml` 补 `ignored_static`（见 §2 最后一条），否则 `static/` 里的
   TOC JSON 会被原样复制进产物。
6. 若站点引用过主题的 `/sep-i18n/*.toml` URL 或自备同名文件，按 §1.5 迁到站点自有路径。
7. 复跑：`sepctl theme-contract`、`sepctl i18n`、`sepctl fixtures`、`sepctl gates`。
