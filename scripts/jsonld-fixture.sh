#!/usr/bin/env bash
# JSON-LD 转义回归：标题/描述里的 </script> 不得提前闭合 JSON-LD 脚本块。
# 用法：ZOLA=/path/to/zola bash scripts/jsonld-fixture.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ZOLA="${ZOLA:-zola}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

SITE="$TMP/jsonld"
mkdir -p "$SITE/themes/zola-sep" "$SITE/content/demo"
cp -R "$ROOT/templates" "$ROOT/static" "$ROOT/theme.toml" "$SITE/themes/zola-sep/"

cat > "$SITE/zola.toml" <<'TOML'
base_url = "https://example.com/"
title = "JSON-LD Fixture"
theme = "zola-sep"
default_language = "zh"
compile_sass = false
build_search_index = false

# JSON-LD 属 SEP 预设；不启用 preset 时页面不输出结构化数据。
[extra.sep]
preset = "sep-cn"
TOML

cat > "$SITE/content/demo/_index.md" <<'MD'
+++
title = "分区"
+++
MD

cat > "$SITE/content/demo/bad.md" <<'MD'
+++
title = "</script><script>alert(1)</script>"
description = "poc"
weight = 1
+++
正文。
MD

(cd "$SITE" && "$ZOLA" build >/dev/null)

PAGE="$SITE/public/demo/bad/index.html"
test -f "$PAGE"
grep -q 'application/ld+json' "$PAGE"
! grep -q '<script>alert(1)</script>' "$PAGE"
# 标题里的 < 必须以 JSON 转义形式出现，而不是裸的 </script>
grep -q '\\u003c/script' "$PAGE"

echo "JSON-LD 转义 fixture 通过"
