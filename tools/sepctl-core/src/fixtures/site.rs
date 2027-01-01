//! 夹具站点的**字面量内容**：每个 case 要写哪些文件、每个文件写什么。
//!
//! 逐条抄自 `scripts/fixture-build.sh` 的 heredoc 与 `scripts/jsonld-fixture.sh`。
//! 抄写规则：
//!   * 一律以 `\n` 结尾（`.gitattributes` 是 `eol=lf`；Windows 上也显式写 `\n`，
//!     避免 Zola 的 front matter 解析在不同行尾下产生差异）；
//!   * bash 的 `<<'TOML'` / `<<'MD'` / `<<'JSON'` 是**不解释转义**的，所以
//!     `java\tscript:` 在文件里就是「反斜杠 + t」两个字符，由 TOML/JSON 解析器
//!     转成真正的制表符。在 Rust 里对应写 `java\\tscript:`（普通字符串）或
//!     `java\tscript:`（`r#"` 原样字符串）；
//!   * 1×1 PNG 直接内嵌字节，不再依赖 base64 解码器（少一个依赖、少一处错位风险）。

use super::{Write, bytes, text};

// ── 复用片段 ─────────────────────────────────────────────────────────────────────

/// 中文首页正文（F1/F3/F4a/F4d/F5/F9/F10/F11/F13 共用）。
pub const HOME_ZH: &str = "+++\ntitle = \"首页\"\n+++\n正文。\n";

/// 1×1 PNG（F5 的 `static/pixel.png`，与 bash 里 `base64 -d` 的结果逐字节相同）。
pub const PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x04, 0x00, 0x00, 0x00, 0xb5, 0x1c, 0x0c,
    0x02, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xff, 0x1f, 0x00,
    0x03, 0x03, 0x02, 0x00, 0xef, 0xbf, 0xa7, 0xdb, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
    0xae, 0x42, 0x60, 0x82,
];

// ── F1：主题目录改名 + 无 sep-site.toml ─────────────────────────────────────────

/// F1 夹具的 `zola.toml`（主题目录改名、无 `sep-site.toml`）。
pub const F1_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Fixture\"
theme = \"renamed-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

// ── F2：RTL 双语 + 站点 i18n 差量覆盖 ───────────────────────────────────────────

/// F2 夹具的 `zola.toml`（RTL 双语与站点 i18n 差量覆盖）。
pub const F2_ZOLA: &str = "\
base_url = \"https://example.com/\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[languages.ar]
title = \"اختبار\"
";

/// F2 的中文 i18n 差量覆盖。
pub const F2_I18N_ZH: &str = "toc = \"检索\"\n";

/// F2 的阿拉伯语首页。
pub const F2_HOME_AR: &str = "+++\ntitle = \"الرئيسية\"\n+++\nنص.\n";

/// F2 的正文页。
pub const F2_PAGE: &str = "+++\ntitle = \"正文页\"\n+++\n## 小节\n\n正文。\n";

// ── F3：Analytics 最小配置 ──────────────────────────────────────────────────────

/// F3 夹具的 `zola.toml`（Analytics 最小配置）。
pub const F3_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Analytics Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// F3 的 `sep-site.toml`（Analytics 站点配置）。
pub const F3_SITE: &str = "\
[brand]
zh = \"Analytics Fixture\"

[analytics]
service = \"google\"
id = \"G-TEST123456\"
";

// ── F4a：config.extra 回退 ──────────────────────────────────────────────────────

/// F4a 夹具的 `zola.toml`（`config.extra` 回退）。
pub const F4A_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Analytics Edge\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.analytics]
service = \"google\"
id = \"G-EXTRA123456\"
";

// ── F4b：站点优先、非法 ID 不回退 ───────────────────────────────────────────────

/// F4b 的 `sep-site.toml`（站点优先、非法 ID 不回退）。
pub const F4B_SITE: &str = "\
[brand]
zh = \"Analytics Edge\"

[analytics]
service = \"google\"
id = \"UA-LEGACY123\"
";

// ── F4c：大小写 + respect_dnt + send_page_view ─────────────────────────────────

/// `service = "Google"`：大小写不敏感的验收点（旧 check-site.py 只收小写）。
pub const F4C_SITE: &str = "\
[brand]
zh = \"Analytics Edge\"

[analytics]
service = \"Google\"
id = \"G-EDGE123456\"
respect_dnt = true
send_page_view = false
";

// ── F4d：CSP 与 GA 共存 ────────────────────────────────────────────────────────

/// F4d 夹具的 `zola.toml`（CSP 与 GA 共存）。
pub const F4D_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Analytics CSP\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
csp = true
";

/// F4d 的 `sep-site.toml`。
pub const F4D_SITE: &str = "\
[brand]
zh = \"Analytics CSP\"

[analytics]
service = \"google\"
id = \"G-CSP123456\"
";

// ── F5：组件属性白名单 ─────────────────────────────────────────────────────────

/// F5 夹具的 `zola.toml`（组件属性白名单）。
pub const F5_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Components Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// `onerror` / `onclick` 是故意写进去的：它们必须被短代码的属性白名单丢弃。
pub const F5_COMPONENTS: &str = "\
+++
title = \"组件\"
+++
{{<image src=\"pixel.png\" alt=\"占位\" onerror=\"alert(1)\" fetchpriority=\"high\" />}}

{{<figure src=\"pixel.png\" alt=\"图\" caption=\"说明\" onclick=\"alert(1)\" />}}
";

// ── F6：javascript: 图片地址 ────────────────────────────────────────────────────

/// F6 夹具的 `zola.toml`（`javascript:` 图片地址）。
pub const F6_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Bad Image Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// F6 的首页（含 `javascript:` 图片）。
pub const F6_HOME: &str = "\
+++
title = \"首页\"
+++
{{<image src=\"javascript:alert(1)\" alt=\"坏图\" />}}
";

// ── F7：站点身份 URL scheme ────────────────────────────────────────────────────

/// F7 夹具的 `zola.toml`（身份 URL scheme）。
pub const F7_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Bad URL Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// F7 的 `sep-site.toml`（含非法身份 URL scheme）。
pub const F7_SITE: &str = "\
github = \"javascript:alert(document.domain)\"

[brand]
zh = \"Bad URL\"

[[nav]]
key = \"nav_home\"
url = \"javascript:alert(1)\"
labels = { zh = \"首页\" }
";

// ── F8：功能开关 ────────────────────────────────────────────────────────────────

/// F8 夹具的 `zola.toml`（功能开关关闭）。
pub const F8_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Switch Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
math = false
copy_code = false
lightbox = false
pagefind = false
";

/// F8 的分区页。
pub const F8_SECTION: &str = "+++\ntitle = \"分区\"\n+++\n";

/// 页面级 `math = true` 必须能压过站点级 `math = false`。
pub const F8_PAGE: &str = "\
+++
title = \"页\"
[extra]
math = true
+++
正文。
";

// ── F9：界面文案配置层 ──────────────────────────────────────────────────────────

/// F9 夹具的 `zola.toml`（界面文案配置层）。
pub const F9_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"i18n Extra\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep.i18n.zh]
skip = \"跳到主要内容\"
";

// ── F10：导航 href 的 scheme 白名单 ─────────────────────────────────────────────

/// F10 夹具的 `zola.toml`（导航 href 的 scheme 白名单）。
pub const F10_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Nav Scheme\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// F10 的 `sep-site.toml`（含 `javascript:` 导航）。
pub const F10_SITE: &str = "\
[brand]
zh = \"Nav Scheme\"

[[nav]]
text = \"安全\"
url = \"javascript:alert(1)\"

[[nav]]
text = \"正常\"
url = \"https://example.com/\"
";

// ── F11：父分区 [extra] 覆盖 ───────────────────────────────────────────────────

/// F11 夹具的 `zola.toml`（父分区 `extra` 覆盖）。
pub const F11_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Section Setting\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// F11 的首页。
pub const F11_HOME: &str = "+++\ntitle = \"首页\"\n+++\n";

/// F11 的父分区（`copy_code = false`）。
pub const F11_SECTION: &str = "\
+++
title = \"分区\"
[extra]
copy_code = false
+++
";

/// F11 的子页。
pub const F11_PAGE: &str = "+++\ntitle = \"子页\"\n+++\n正文。\n";

// ── F12：数据驱动侧栏 ──────────────────────────────────────────────────────────

/// F12 夹具的 `zola.toml`（数据驱动侧栏）。
pub const F12_ZOLA: &str = "\
base_url = \"https://example.com/\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[languages.en]
title = \"Sidebar Data\"
";

/// 注意 `java\tscript:alert(1)`：JSON 里 `\t` 是制表符转义，解析后是真正的 TAB。
pub const F12_SIDEBAR: &str = r#"{
  "groups": [
    {
      "title": "数据目录",
      "key": "root",
      "items": [
        { "title": "首页", "path": "@/_index.md", "key": "_index" },
        { "title": "分区", "path": "@/demo/_index.md", "key": "demo", "children": [
          { "title": "示例页", "path": "@/demo/page.md", "key": "demo/page" },
          { "title": "外部链接", "href": "https://example.com/" },
          { "title": "坏链接", "href": "java\tscript:alert(1)" }
        ] }
      ]
    }
  ]
}
"#;

/// F12 的英文侧栏数据 `sidebar.en.json`。
pub const F12_SIDEBAR_EN: &str = r#"{
  "groups": [
    { "title": "Data contents", "key": "root", "items": [
      { "title": "Home", "path": "@/_index.md", "key": "_index" },
      { "title": "Demo", "path": "@/demo/_index.md", "key": "demo", "children": [
        { "title": "Example page", "path": "@/demo/page.md", "key": "demo/page" }
      ] }
    ] }
  ]
}
"#;

/// F12 的首页。
pub const F12_HOME: &str = "+++\ntitle = \"首页\"\n+++\n";

/// F12 的分区页。
pub const F12_SECTION: &str = "+++\ntitle = \"分区\"\n+++\n";

/// F12 的正文页。
pub const F12_PAGE: &str = "+++\ntitle = \"页\"\n+++\n正文。\n";

/// F12 的英文正文页。
pub const F12_PAGE_EN: &str = "+++\ntitle = \"Page\"\n+++\nBody.\n";

// ── F13：控制字符走私 scheme ───────────────────────────────────────────────────

/// F13 夹具的 `zola.toml`（控制字符走私 scheme）。
pub const F13_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Control Scheme\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// `java\tscript:` 在 TOML 里解析后是 `java<TAB>script:`——浏览器解析 URL 时会剥掉 TAB，
/// 于是变成 `javascript:`。check-site 必须先拒绝它。
pub const F13_SITE: &str = "\
[brand]
zh = \"Control Scheme\"

[[nav]]
text = \"坏链接\"
url = \"java\\tscript:alert(1)\"

[[nav]]
text = \"正常\"
url = \"https://example.com/\"
";

// ── F15：主题默认值（T08） ──────────────────────────────────────────────────────

/// 站点**不写** `[extra.sep]`：所有行为都取 theme.toml 的默认值。
/// 用来钉住 `math = false` / `pagefind = false` 这两个默认值（此前无人覆盖）。
pub const F15_ZOLA: &str = "base_url = \"https://example.com/\"
title = \"Theme Defaults Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

// ── F16：sitemap 过滤 stub/noindex ───────────────────────────────────────────

/// F16 夹具的 `zola.toml`（sitemap 过滤 stub/noindex）。
pub const F16_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Sitemap Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
generate_sitemap = true
";

/// F16 的普通保留页。
pub const F16_KEEP: &str = "+++\ntitle = \"Keep\"\n+++\n正文。\n";

/// F16 的 `stub = true` 页面。
pub const F16_STUB: &str = "\
+++
title = \"Stub\"
[extra]
stub = true
+++
正文。
";

/// F16 的 `noindex = true` 页面。
pub const F16_NOINDEX: &str = "\
+++
title = \"Noindex\"
[extra]
noindex = true
+++
正文。
";

// ── F14：JSON-LD 转义 ─────────────────────────────────────────────────────────

/// F14 夹具的 `zola.toml`（JSON-LD 转义）。
pub const F14_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"JSON-LD Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

# JSON-LD 属 SEP 预设；不启用 preset 时页面不输出结构化数据。
[extra.sep]
preset = \"sep-cn\"
";

/// F14 的分区页。
pub const F14_SECTION: &str = "+++\ntitle = \"分区\"\n+++\n";

/// F14 的恶意标题页面（`</script>` 注入测试）。
pub const F14_BAD: &str = "\
+++
title = \"</script><script>alert(1)</script>\"
description = \"poc\"
weight = 1
+++
正文。
";

// ── F17：head 元数据与站点图标组（T-02／T-03／T-04） ─────────────────────────

/// F17 夹具的 `zola.toml`（head 元数据与站点图标）。
pub const F17_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Head Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep.site]
license = \"CC BY 4.0\"
license_url = \"https://creativecommons.org/licenses/by/4.0/\"
author = \"Fixture Author\"
favicon = \"favicon.ico\"
icon_svg = \"logo.svg\"
apple_touch_icon = \"apple-touch-icon.png\"
manifest = \"site.webmanifest\"
theme_color = { light = \"#ffffff\", dark = \"#18181b\" }
";

/// F17 的正文页。
pub const F17_PAGE: &str = "+++\ntitle = \"Page\"\n+++\n正文。\n";

/// F17 的 stub 页面。
pub const F17_STUB: &str = "\
+++
title = \"Stub\"
[extra]
stub = true
+++
正文。
";

// F17B：只配 favicon、不配 icon_svg —— 此时唯一的 rel=icon 必须指向 favicon
// （F17 同时配了 icon_svg 与 favicon，按"同一页只输出一个 rel=icon、icon_svg 优先"
// 判 F17-⑥ 断言 favicon 链接**不**出现）。
/// F17B 夹具的 `zola.toml`（仅配置 favicon）。
pub const F17B_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Favicon Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep.site]
favicon = \"favicon.ico\"
";

// ── F18：代码块官方属性 data-copy／data-name（T-05） ────────────────────────

/// F18 夹具的 `zola.toml`（代码块官方属性）。
pub const F18_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Code Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[markdown.highlighting]
style = \"class\"
light_theme = \"github-light\"
dark_theme = \"github-dark\"
data_attr_position = \"pre\"
";

/// F18 的代码块展示页。
pub const F18_PAGE: &str = "\
+++
title = \"Code\"
+++
```rust
fn main() {}
```

```rust,copy=false
let x = 1;
```

```rust,name=mod.rs
let y = 2;
```
";

// ── F19：配置 fail-fast（T-14：未知 preset／非法 outline／csp_extra 含引号） ──

/// 合法基线：三个阶段各自覆盖 `zola.toml`，每次只写错一个键。
pub const F19_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Config Failfast Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// 未知 preset → base.html throw。
pub const F19_ZOLA_PRESET: &str = "\
base_url = \"https://example.com/\"
title = \"Config Failfast Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
preset = \"bogus\"
";

/// 非法 outline（字符串且不是 "deep"）→ base.html throw。
pub const F19_ZOLA_OUTLINE: &str = "\
base_url = \"https://example.com/\"
title = \"Config Failfast Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
outline = \"wide\"
";

/// `csp_extra` 含双引号（TOML 转义后值里有 `"`）→ base.html throw。
pub const F19_ZOLA_CSP: &str = "\
base_url = \"https://example.com/\"
title = \"Config Failfast Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
csp_extra = \"script-src 'self' \\\"https://example.com\\\"\"
";

/// F19 的正文页。
pub const F19_PAGE: &str = "+++\ntitle = \"Page\"\n+++\n## 小节\n\n正文。\n";

// ── F20：backlinks 与 reading_time（T-11／T-12） ─────────────────────────────

/// 预设 sep-cn：backlinks／reading_time 取 "auto" → 开启（theme.toml 默认）。
pub const F20_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Backlinks Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
preset = \"sep-cn\"
";

/// 显式关闭两个开关。
pub const F20_ZOLA_OFF: &str = "\
base_url = \"https://example.com/\"
title = \"Backlinks Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
preset = \"sep-cn\"
backlinks = false
reading_time = false
";

/// 打开 backlinks 并把上限压到 1（beta 有 alpha／gamma 两个引用 → 截断并提示）。
pub const F20_ZOLA_LIMIT: &str = "\
base_url = \"https://example.com/\"
title = \"Backlinks Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
preset = \"sep-cn\"
backlinks = true
backlinks_limit = 1
reading_time = false
";

/// 接入 Zola 官方 `[translations]`（L4 最高优先覆盖层）：应盖过主题默认与 L3。
pub const F20_ZOLA_OFFICIAL: &str = "\
base_url = \"https://example.com/\"
title = \"Backlinks Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
preset = \"sep-cn\"

[extra.sep.i18n.zh]
reading_time = \"L3层 · 约 $NUMBER 分钟\"
word_count = \"$NUMBER 字（L3层）\"

[translations]
reading_time = \"官方层 · 约 $NUMBER 分钟\"
word_count = \"$NUMBER 字（官方层）\"
";

/// F20 英语补测：`languages.en` 下展示单复数与千分位格式化。
pub const F20_ZOLA_EN: &str = "\
base_url = \"https://example.com/\"
title = \"Backlinks Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[languages.en]
title = \"Backlinks Fixture EN\"

[extra.sep]
preset = \"sep-cn\"
";

/// F20 英语首页（满足语言内容检查）。
pub const F20_EN_HOME: &str = "+++\ntitle = \"Home EN\"\n+++\n";

/// F20 英语单数页：正文恰好 1 个词。
pub const F20_EN_WORD: &str = "\
+++
title = \"One Word\"
+++
Hello
";

macro_rules! f20_words10 {
    ($word:literal) => {
        concat!(
            $word, " ", $word, " ", $word, " ", $word, " ", $word, " ", $word, " ", $word, " ",
            $word, " ", $word, " ", $word, " "
        )
    };
}

macro_rules! f20_words100 {
    ($word:literal) => {
        concat!(
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word),
            f20_words10!($word)
        )
    };
}

macro_rules! f20_words1000 {
    ($word:literal) => {
        concat!(
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word),
            f20_words100!($word)
        )
    };
}

/// F20 英语千分位页：正文恰好 1000 个词（渲染为 `1,000 words`）。
pub const F20_EN_THOUSAND: &str = concat!(
    "+++\ntitle = \"Many Words\"\n+++\n",
    f20_words1000!("alpha"),
    "\n"
);

/// F20 的 Alpha 页（引用 Beta）。
pub const F20_ALPHA: &str = "\
+++
title = \"Alpha Page\"
+++
参见 [Beta 页](@/beta.md)。
";

/// F20 的 Gamma 页（引用 Beta）。
pub const F20_GAMMA: &str = "\
+++
title = \"Gamma Page\"
+++
参见 [Beta 页](@/beta.md)。
";

/// F20 的 Beta 页（被引用目标）。
pub const F20_BETA: &str = "\
+++
title = \"Beta Page\"
+++
贝塔正文。
";

// ── F21：hidden 双读与 noindex（T-10） ───────────────────────────────────────

/// F21 夹具的 `zola.toml`（hidden 双读与 noindex）。
pub const F21_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Hidden Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
generate_sitemap = true
";

/// F21 的分区页。
pub const F21_SECTION: &str = "+++\ntitle = \"分区\"\n+++\n";

/// F21 的普通页。
pub const F21_NORMAL: &str = "+++\ntitle = \"Normal Entry\"\n+++\n正文。\n";

/// 原生 hidden（Zola 0.23 起）：渲染但不进 section 列表／sitemap／search。
pub const F21_NATIVE_HIDDEN: &str = "\
+++
title = \"Native Hidden\"
hidden = true
+++
正文。
";

/// 旧写法 `[extra].hidden`：模板双读，行为与原生 hidden 对齐。
pub const F21_EXTRA_HIDDEN: &str = "\
+++
title = \"Extra Hidden\"
[extra]
hidden = true
+++
正文。
";

/// noindex：可访问、仍在 section 列表，但不进 sitemap 与 search。
pub const F21_NOINDEX: &str = "\
+++
title = \"Noindex Entry\"
[extra]
noindex = true
+++
正文。
";

// ── F22：Atom/RSS feed 与 head 自动发现（T-13） ─────────────────────────────

/// 站点级 feed 开启＋限流 `2；feed_filenames` 同时列 Atom 与 RSS；卷分区另开 section feed。
pub const F22_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Feed Fixture\"
author = \"Fixture Author\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
generate_feeds = true
feed_filenames = [\"atom.xml\", \"rss.xml\"]
feed_limit = 2
";

/// F22 的显式空 `feed_filenames`：Zola 不产出任何 feed，head 不得输出自动发现链接。
pub const F22_ZOLA_EMPTY: &str = "\
base_url = \"https://example.com/\"
title = \"Feed Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
generate_feeds = true
feed_filenames = []
";

/// F22 的卷一分区（开启分区 feed）。
pub const F22_SECTION: &str = "\
+++
title = \"卷一\"
generate_feeds = true
+++
卷一说明。
";

/// F22 的旧文（2026-01-01）。
pub const F22_OLD: &str = "\
+++
title = \"Old Entry\"
date = 2026-01-01
+++
旧文。
";

/// F22 的中期文（2026-02-01）。
pub const F22_MID: &str = "\
+++
title = \"Mid Entry\"
date = 2026-02-01
+++
中文。
";

/// F22 的新文（2026-03-01）。
pub const F22_NEW: &str = "\
+++
title = \"New Entry\"
date = 2026-03-01
+++
新文。
";

/// 最新但显式 `include_in_feeds = false`，不得进 feed。
pub const F22_SKIP: &str = "\
+++
title = \"Skipped Entry\"
date = 2026-04-01
include_in_feeds = false
+++
不进 feed。
";

/// 无 `date`，Zola 不放进 feed。
pub const F22_NODATE: &str = "\
+++
title = \"No Date Entry\"
+++
无日期。
";

// ── F23：作者单页 /authors/（T-15） ─────────────────────────────────────────

/// 构建器生成的作者页 front matter（与 `write_authors` 输出同形）。
pub const F23_AUTHORS_MD: &str = "\
+++
title = \"作者列表\"
template = \"authors.html\"
path = \"authors\"
weight = 999999

[extra]
layout = \"wide\"
sidebar = false
lang = \"zh\"
source = \"authors\"
+++
";

/// 26 个字母分节齐全（A–Z，空节也保留以保证锚点齐全）；A、D 两节有作者。
pub const F23_AUTHORS_JSON: &str = r#"{"count":2,"entry_count":3,"groups":[{"letter":"A","authors":[{"name":"Peter Aczel","zh":null,"sort":"Aczel, Peter","entries":[{"title":"词条三","url":"/a/aczel/"}]}]},{"letter":"B","authors":[]},{"letter":"C","authors":[]},{"letter":"D","authors":[{"name":"Corey Dyck","zh":"科里·戴克","sort":"Dyck, Corey","entries":[{"title":"词条一","url":"/1/entry-one/"},{"title":"词条二","url":"/2/entry-two/"}]}]},{"letter":"E","authors":[]},{"letter":"F","authors":[]},{"letter":"G","authors":[]},{"letter":"H","authors":[]},{"letter":"I","authors":[]},{"letter":"J","authors":[]},{"letter":"K","authors":[]},{"letter":"L","authors":[]},{"letter":"M","authors":[]},{"letter":"N","authors":[]},{"letter":"O","authors":[]},{"letter":"P","authors":[]},{"letter":"Q","authors":[]},{"letter":"R","authors":[]},{"letter":"S","authors":[]},{"letter":"T","authors":[]},{"letter":"U","authors":[]},{"letter":"V","authors":[]},{"letter":"W","authors":[]},{"letter":"X","authors":[]},{"letter":"Y","authors":[]},{"letter":"Z","authors":[]}]}"#;

// ── F24：CSP 分档与提示块静态文案（T-16） ───────────────────────────────────

/// F24 的 `zola.toml`（CSP 开启、math 关闭）。
pub const F24_ZOLA_MATH_OFF: &str = "\
base_url = \"https://example.com/\"
title = \"CSP Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[markdown]
github_alerts = true

[extra.sep]
csp = true
math = false
";

/// F24 的 `zola.toml`（CSP 开启、math 开启）。
pub const F24_ZOLA_MATH_ON: &str = "\
base_url = \"https://example.com/\"
title = \"CSP Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[markdown]
github_alerts = true

[extra.sep]
csp = true
math = true
";

/// F24 的 `zola.toml`（CSP 与 math 均关闭）。
pub const F24_ZOLA_CSP_OFF: &str = "\
base_url = \"https://example.com/\"
title = \"CSP Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[markdown]
github_alerts = true

[extra.sep]
csp = false
math = false
";

/// F24 的提示块与数学公式页面。
pub const F24_PAGE: &str = "\
+++
title = \"CSP Page\"
+++
> [!NOTE]
> 提示块。

正文 $x$。
";

// ── F25：404 搜索入口（specs/086 T-20） ───────────────────────────────────────

/// F25 的 `zola.toml`（pagefind 开启）。
pub const F25_ZOLA_PAGEFIND_ON: &str = "\
base_url = \"https://example.com/\"
title = \"404 Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
pagefind = true
";

/// F25 的 `zola.toml`（pagefind 关闭）。
pub const F25_ZOLA_PAGEFIND_OFF: &str = "\
base_url = \"https://example.com/\"
title = \"404 Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[extra.sep]
pagefind = false
";

/// F25 的首页。
pub const F25_HOME: &str = "\
+++
title = \"首页\"
+++

正文。
";

// ── F26：响应式图片（specs/086 T-22） ─────────────────────────────────────────

/// F26 夹具的 `zola.toml`（响应式图片）。
pub const F26_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Image Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// 三个分支一次覆盖：传 widths 的位图（多尺寸）、不传 widths 的位图（单图）、
/// 传 widths 的 SVG（必须回落单图，`resize_image` 对 SVG 会硬失败）。
pub const F26_PAGE: &str = "\
+++
title = \"图片页\"
+++
{{<image src=\"photo.png\" alt=\"位图\" widths={[16, 32]} format=\"webp\" />}}

{{<image src=\"photo.png\" alt=\"单图\" />}}

{{<image src=\"pic.svg\" alt=\"矢量图\" widths={[16]} format=\"webp\" />}}
";

/// F26 的 SVG 测试素材。
pub const F26_SVG: &str = "\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"100\">\
<rect width=\"200\" height=\"100\" fill=\"#336\"/></svg>
";

/// 64×32 纯色 PNG（F26 的 `static/photo.png`）。要真有宽度才测得出多尺寸：
/// 组件会跳过「大于原图宽度」的档位，1×1 会让所有档位都落空。
pub const F26_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x20, 0x08, 0x06, 0x00, 0x00, 0x00, 0xa2, 0x9d, 0x7e,
    0x84, 0x00, 0x00, 0x00, 0x01, 0x73, 0x52, 0x47, 0x42, 0x00, 0xae, 0xce, 0x1c, 0xe9, 0x00, 0x00,
    0x00, 0x04, 0x67, 0x41, 0x4d, 0x41, 0x00, 0x00, 0xb1, 0x8f, 0x0b, 0xfc, 0x61, 0x05, 0x00, 0x00,
    0x00, 0x09, 0x70, 0x48, 0x59, 0x73, 0x00, 0x00, 0x0e, 0xc3, 0x00, 0x00, 0x0e, 0xc3, 0x01, 0xc7,
    0x6f, 0xa8, 0x64, 0x00, 0x00, 0x00, 0x52, 0x49, 0x44, 0x41, 0x54, 0x68, 0x43, 0xe5, 0xc8, 0x31,
    0x01, 0x00, 0x00, 0x08, 0xc0, 0x20, 0xa3, 0xdb, 0x5c, 0x03, 0x2c, 0x02, 0x07, 0x0f, 0x33, 0xbb,
    0x47, 0x4b, 0x68, 0x12, 0x9a, 0x84, 0x26, 0xa1, 0x49, 0x68, 0x12, 0x9a, 0x84, 0x26, 0xa1, 0x49,
    0x68, 0x12, 0x9a, 0x84, 0x26, 0xa1, 0x49, 0x68, 0x12, 0x9a, 0x84, 0x26, 0xa1, 0x49, 0x68, 0x12,
    0x9a, 0x84, 0x26, 0xa1, 0x49, 0x68, 0x12, 0x9a, 0x84, 0x26, 0xa1, 0x49, 0x68, 0x12, 0x9a, 0x84,
    0x26, 0xa1, 0x49, 0x68, 0x12, 0x9a, 0x04, 0xe6, 0x01, 0xb3, 0xbe, 0xf8, 0xe2, 0x26, 0xb2, 0x49,
    0x4b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// F26 的 `static/photo.png` 与 `static/pic.svg`。
#[must_use]
pub const fn f26_assets() -> [Write; 2] {
    [
        bytes("static/photo.png", F26_PNG),
        text("static/pic.svg", F26_SVG),
    ]
}

// ── F28：行号与高亮行（specs/086 T-36／R-19） ─────────────────────────────────

/// 站点侧必须显式开 `data_attr_position = "pre"`（演示站的写法），并开 class 式高亮。
pub const F28_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Linenos Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false

[markdown.highlighting]
style = \"class\"
light_theme = \"github-light-high-contrast\"
dark_theme = \"github-dark\"
data_attr_position = \"pre\"
";

/// 三块：纯行号、`linenostart` 偏移＋高亮、无行号对照。
/// 判据是 giallo 的**输出结构**（`giallo-ln` span 与 `z-l-hl` 类），
/// 不是主题样式——样式由 `components.css` 的 `.giallo-ln` 规则承担，视觉由
/// `sepctl visual` 的截图基线覆盖。
pub const F28_PAGE: &str = "\
+++
title = \"行号页\"
+++

```rust,linenos
fn short() {}
```

```rust,linenos,linenostart=98,hl_lines=3
fn a() {}
fn b() {}
fn c() {}
fn d() {}
```

```rust
fn plain() {}
```
";

// ── F29：宽版布局 layout = "wide"（2026-12-29） ──────────────────────────────

/// 页面有二级标题（能产生大纲），但 `layout = "wide"` 必须让侧栏、右栏大纲一并关闭，
/// 正文列与首页同宽 80vw（CSS 由 layout.css 的 `body.layout-wide .sep-entry` 承担）。
pub const F29_PAGE: &str = "\
+++
title = \"宽版页\"
[extra]
layout = \"wide\"
+++

## 小节

正文。
";

// ── F27：正文组件的 markdown-safe 约束（specs/086 T-30） ──────────────────────

/// F27 夹具的 `zola.toml`（markdown-safe 约束）。
pub const F27_ZOLA: &str = "\
base_url = \"https://example.com/\"
title = \"Markdown Safe Fixture\"
theme = \"zola-sep\"
default_language = \"zh\"
compile_sass = false
build_search_index = false
";

/// 五种调用形态一次覆盖：多行参数、行首缩进、顶格多行、列表内 4 空格缩进、
/// 行内调用。判据是**输出仍是 HTML 而不是代码块**——组件先求值再进 markdown，
/// 若输出带空行或 4 空格缩进，CommonMark 会把它当缩进代码块（serene 的注释点）。
/// 更关键的是列表内 4 空格：那正好是列表续行的合法缩进，组件输出若把
/// `<figure>` 顶到行首，会被降级成 `<pre><code>`。
pub const F27_PAGE: &str = "\
+++
title = \"调用形态\"
+++

段落一。

{{<figure
  src=\"pic.png\"
  alt=\"多行参数\"
  caption=\"多行 caption\" />}}

  {{<badge text=\"行首缩进\" />}}

{{<image
src=\"pic.png\"
alt=\"顶格多行\"
/>}}

1. 列表第一步：

    {{<figure src=\"pic.png\" alt=\"列表内的图\" caption=\"列表内 caption\" />}}

    说明文字。

2. 列表第二步，行内 {{<badge text=\"行内\" />}} 之后还有文字。

3. 列表第三步：

    {{<image src=\"pic.png\" alt=\"列表内多尺寸\" widths={[16, 32]} />}}
";

/// F27 的 `static/pic.png`（复用 F26 的 64×32 纯色 PNG）。
#[must_use]
pub const fn f27_assets() -> [Write; 1] {
    [bytes("static/pic.png", F26_PNG)]
}

// ── 便捷构造：把常量包成 Write ─────────────────────────────────────────────────

/// F5 的 `static/pixel.png`（二进制写入）。
#[must_use]
pub fn pixel_png() -> Write {
    bytes("static/pixel.png", PIXEL_PNG)
}

/// 把一个文本常量包成 Write（路径 + 内容）。
#[must_use]
pub const fn w(path: &'static str, body: &'static str) -> Write {
    text(path, body)
}
