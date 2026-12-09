#!/usr/bin/env bash
# 主题契约 fixture：在临时目录搭最小站点，验证主题改名、无站点身份、
# 单语与 RTL 双语四条回退路径都能构建。CI 与本地（Git Bash）都可运行：
#   ZOLA=/path/to/zola bash scripts/fixture-build.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ZOLA="${ZOLA:-zola}"
PYTHON="${PYTHON:-python3}"
command -v "$PYTHON" >/dev/null 2>&1 || PYTHON=python
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

make_theme() {
  local site="$1" name="$2"
  mkdir -p "$site/themes/$name"
  cp -R "$ROOT/templates" "$ROOT/static" "$ROOT/theme.toml" "$site/themes/$name/"
}

# 1) 单语 + 主题目录改名 + 无 sep-site.toml
SITE="$TMP/renamed"
make_theme "$SITE" "renamed-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Fixture"
theme = "renamed-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
test -f "$SITE/public/index.html"
grep -q 'Fixture' "$SITE/public/index.html"
grep -q '首页' "$SITE/public/index.html"
# 首页按设计不显示侧栏（specs/079）；目录文案出现在正文页的侧栏里。
! grep -q 'has-sidebar' "$SITE/public/index.html"
! grep -q 'googletagmanager' "$SITE/public/index.html"

# 2) RTL 双语 + 站点 i18n 差量覆盖（只写一个键，其余取主题默认）
SITE="$TMP/rtl"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content" "$SITE/i18n"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[languages.ar]
title = "اختبار"
TOML
cat > "$SITE/i18n/zh.toml" <<'TOML'
toc = "检索"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
cat > "$SITE/content/_index.ar.md" <<'MD'
+++
title = "الرئيسية"
+++
نص.
MD
# 正文页用于验证「本页目录」文案的站点差量；首页按设计不渲染右栏。
cat > "$SITE/content/page.md" <<'MD'
+++
title = "正文页"
+++
## 小节

正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
test -f "$SITE/public/index.html"
test -f "$SITE/public/ar/index.html"
grep -q 'dir="rtl"' "$SITE/public/ar/index.html"
# 站点差量覆盖生效：正文页的「本页目录」标签改为「检索」。
grep -q '检索' "$SITE/public/page/index.html"
! grep -q 'googletagmanager' "$SITE/public/index.html"

# 3) Google Analytics：未配置零请求，配置后输出带 ID 的 gtag.js
SITE="$TMP/analytics"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Analytics Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Analytics Fixture"

[analytics]
service = "google"
id = "G-TEST123456"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q 'name="sep-analytics" content="G-TEST123456"' "$SITE/public/index.html"
grep -q 'js/analytics.js' "$SITE/public/index.html"
! grep -q '<script>' "$SITE/public/index.html"

# 4) 分析边界：config.extra 回退、site 优先与非法 ID、respect_dnt 分支
SITE="$TMP/analytics-edge"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Analytics Edge"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[extra.analytics]
service = "google"
id = "G-EXTRA123456"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q 'name="sep-analytics" content="G-EXTRA123456"' "$SITE/public/index.html"

# site.analytics 优先；非法 ID 不再回退 config.extra
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Analytics Edge"

[analytics]
service = "google"
id = "UA-LEGACY123"
TOML
(cd "$SITE" && "$ZOLA" build >/dev/null)
! grep -q 'sep-analytics' "$SITE/public/index.html"

# 合法 ID + respect_dnt：只输出 DNT 分支，且没有静态 preconnect
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Analytics Edge"

[analytics]
service = "Google"
id = "G-EDGE123456"
respect_dnt = true
send_page_view = false
TOML
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q 'data-respect-dnt="true"' "$SITE/public/index.html"
grep -q 'data-send-page-view="false"' "$SITE/public/index.html"
grep -q 'js/analytics.js' "$SITE/public/index.html"
! grep -q 'rel="preconnect"' "$SITE/public/index.html"

# 4b) CSP 与 GA 共存：CSP 自动追加 GA 源，且仍无内联脚本
SITE="$TMP/analytics-csp"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Analytics CSP"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[extra.sep]
csp = true
TOML
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Analytics CSP"

[analytics]
service = "google"
id = "G-CSP123456"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q "script-src 'self' 'wasm-unsafe-eval' https://www.googletagmanager.com" "$SITE/public/index.html"
grep -q "connect-src 'self' https://www.googletagmanager.com" "$SITE/public/index.html"
grep -q 'name="sep-analytics" content="G-CSP123456"' "$SITE/public/index.html"
! grep -q '<script>' "$SITE/public/index.html"

# 5) 组件属性白名单：onerror/onclick 丢弃，合法透传属性保留
SITE="$TMP/components"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content" "$SITE/static"
printf 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/p9sAAAAASUVORK5CYII=' | base64 -d > "$SITE/static/pixel.png"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Components Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
cat > "$SITE/content/components.md" <<'MD'
+++
title = "组件"
+++
{{<image src="pixel.png" alt="占位" onerror="alert(1)" fetchpriority="high" />}}

{{<figure src="pixel.png" alt="图" caption="说明" onclick="alert(1)" />}}
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
test -f "$SITE/public/components/index.html"
grep -q 'fetchpriority="high"' "$SITE/public/components/index.html"
! grep -q 'onerror' "$SITE/public/components/index.html"
! grep -q 'onclick' "$SITE/public/components/index.html"

# 6) javascript: 图片地址：要么构建失败，要么产物里不出现该 scheme
SITE="$TMP/bad-image"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Bad Image Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
{{<image src="javascript:alert(1)" alt="坏图" />}}
MD
if (cd "$SITE" && "$ZOLA" build >/dev/null 2>&1); then
  ! grep -rq 'javascript:' "$SITE/public"
fi

# 7) 站点身份 URL scheme：javascript: 必须被 check-site.py 拒绝
SITE="$TMP/bad-url"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Bad URL Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/sep-site.toml" <<'TOML'
github = "javascript:alert(document.domain)"

[brand]
zh = "Bad URL"

[[nav]]
key = "nav_home"
url = "javascript:alert(1)"
labels = { zh = "首页" }
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
if "$PYTHON" "$ROOT/scripts/check-site.py" "$SITE/sep-site.toml" >/dev/null 2>&1; then
  echo "error: check-site.py 未拒绝 javascript: 站点身份 URL" >&2
  exit 1
fi

# 8) 功能开关：站点关闭 math/copy_code/lightbox/pagefind 后对应资源不渲染；
#    页面级 math = true 可重新打开。
SITE="$TMP/switches"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content/demo"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Switch Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[extra.sep]
math = false
copy_code = false
lightbox = false
pagefind = false
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
cat > "$SITE/content/demo/_index.md" <<'MD'
+++
title = "分区"
+++
MD
cat > "$SITE/content/demo/page.md" <<'MD'
+++
title = "页"
[extra]
math = true
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
! grep -q 'js/math.js' "$SITE/public/index.html"
! grep -q 'js/copy-code.js' "$SITE/public/index.html"
! grep -q 'js/medium-zoom.min.js' "$SITE/public/index.html"
! grep -q 'js/search.js' "$SITE/public/index.html"
! grep -q 'sep-search' "$SITE/public/index.html"
! grep -q 'sep-search-btn' "$SITE/public/index.html"
grep -q 'js/math.js' "$SITE/public/demo/page/index.html"

# 9) 界面文案配置层：[extra.sep.i18n.zh] 覆盖词典，无需站点 i18n/ 文件。
SITE="$TMP/i18n-extra"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "i18n Extra"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[extra.sep.i18n.zh]
skip = "跳到主要内容"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q '跳到主要内容' "$SITE/public/index.html"

# 10) 导航 href 的 scheme 白名单：javascript: 不进入产物，正常外链照旧。
SITE="$TMP/nav-scheme"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Nav Scheme"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Nav Scheme"

[[nav]]
text = "安全"
url = "javascript:alert(1)"

[[nav]]
text = "正常"
url = "https://example.com/"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
! grep -q 'javascript:alert' "$SITE/public/index.html"
grep -q '>正常<' "$SITE/public/index.html"

# 11) 父分区的 [extra] 覆盖：子页继承 copy_code = false，首页仍取站点默认。
SITE="$TMP/section-setting"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content/part"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Section Setting"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
MD
cat > "$SITE/content/part/_index.md" <<'MD'
+++
title = "分区"
[extra]
copy_code = false
+++
MD
cat > "$SITE/content/part/page.md" <<'MD'
+++
title = "子页"
+++
正文。
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
! grep -q 'js/copy-code.js' "$SITE/public/part/page/index.html"
grep -q 'js/copy-code.js' "$SITE/public/index.html"

# 12) 数据驱动侧栏：sidebar.json 优先于 section 树，支持外链与活跃高亮；
#     sidebar.<lang>.json 覆盖默认语言文件。
SITE="$TMP/sidebar-data"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content/demo"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

[languages.en]
title = "Sidebar Data"
TOML
cat > "$SITE/sidebar.json" <<'JSON'
{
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
JSON
cat > "$SITE/sidebar.en.json" <<'JSON'
{
  "groups": [
    { "title": "Data contents", "key": "root", "items": [
      { "title": "Home", "path": "@/_index.md", "key": "_index" },
      { "title": "Demo", "path": "@/demo/_index.md", "key": "demo", "children": [
        { "title": "Example page", "path": "@/demo/page.md", "key": "demo/page" }
      ] }
    ] }
  ]
}
JSON
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
MD
cat > "$SITE/content/demo/_index.md" <<'MD'
+++
title = "分区"
+++
MD
cat > "$SITE/content/demo/page.md" <<'MD'
+++
title = "页"
+++
正文。
MD
cat > "$SITE/content/demo/page.en.md" <<'MD'
+++
title = "Page"
+++
Body.
MD
(cd "$SITE" && "$ZOLA" build >/dev/null)
grep -q '数据目录' "$SITE/public/demo/page/index.html"
grep -q 'sep-nav-page is-active' "$SITE/public/demo/page/index.html"
grep -q '>外部链接<' "$SITE/public/demo/page/index.html"
! grep -q 'script:alert' "$SITE/public/demo/page/index.html"
! grep -q 'data-sidebar-source' "$SITE/public/demo/page/index.html"
grep -q 'Example page' "$SITE/public/en/demo/page/index.html"

# 13) 控制字符走私 scheme：check-site 必须拒绝，模板也不得渲染成可点击链接。
#     浏览器解析 URL 时会剥除制表符/换行，"java\tscript:" 会变成 javascript:。
SITE="$TMP/control-scheme"
make_theme "$SITE" "zola-sep"
mkdir -p "$SITE/content"
cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "Control Scheme"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false
TOML
cat > "$SITE/sep-site.toml" <<'TOML'
[brand]
zh = "Control Scheme"

[[nav]]
text = "坏链接"
url = "java\tscript:alert(1)"

[[nav]]
text = "正常"
url = "https://example.com/"
TOML
cat > "$SITE/content/_index.md" <<'MD'
+++
title = "首页"
+++
正文。
MD
if "$PYTHON" "$ROOT/scripts/check-site.py" "$SITE/sep-site.toml" >/dev/null 2>&1; then
  echo "error: check-site.py 未拒绝控制字符走私的 javascript: URL" >&2
  exit 1
fi
(cd "$SITE" && "$ZOLA" build >/dev/null)
! grep -q 'script:alert' "$SITE/public/index.html"
grep -q '>正常<' "$SITE/public/index.html"

echo "fixture 构建通过"
