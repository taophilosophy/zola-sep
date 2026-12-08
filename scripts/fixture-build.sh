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
grep -q '目录' "$SITE/public/index.html"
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
search = "检索"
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
(cd "$SITE" && "$ZOLA" build >/dev/null)
test -f "$SITE/public/index.html"
test -f "$SITE/public/ar/index.html"
grep -q 'dir="rtl"' "$SITE/public/ar/index.html"
grep -q '检索' "$SITE/public/index.html"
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

echo "fixture 构建通过"
