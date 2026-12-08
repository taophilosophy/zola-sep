#!/usr/bin/env bash
# 主题 i18n 契约校验（只依赖 bash/awk/grep/sed/sort，不需要 Node 或 Bun）：
# 1. templates/**/*.html 中所有静态 i18n.<key> 引用必须同时存在于 zh.toml 与 en.toml；
# 2. zh/en 两份词典的键集必须一致；
# 3. 词典值不得含双引号、反斜杠或换行——head.html 会把提示块文案注入 CSS 字符串。
# 动态键 i18n["lang_" ~ code] 由运行时 | default(value=code) 兜底，不在此列。
set -euo pipefail

# 可选第一个参数指定仓库根（契约 fixture 用）；默认取脚本上一级
ROOT="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
I18N_DIR="$ROOT/static/sep-i18n"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
: > "$TMP/errors"

parse_dict() { # $1=语言名（zh/en） $2=词典文件
  local name="$1" file="$2"
  if [ ! -f "$file" ]; then
    printf 'error: 缺少 static/sep-i18n/%s.toml\n' "$name" >> "$TMP/errors"
    : > "$TMP/$name.keys"
    return
  fi
  awk -v name="$name" -v keys="$TMP/$name.keys" -v errfile="$TMP/errors" '
    {
      line = $0
      sub(/\r$/, "", line)
      if (line !~ /^[A-Za-z0-9_]+[ \t]*=[ \t]*".*"[ \t]*$/) next
      eq = index(line, "=")
      key = substr(line, 1, eq - 1)
      gsub(/[ \t]/, "", key)
      rest = substr(line, eq + 1)
      sub(/^[ \t]+/, "", rest)
      sub(/[ \t]+$/, "", rest)
      val = substr(rest, 2, length(rest) - 2)
      print key > keys
      if (val ~ /["\\\r]/) {
        print "error: " name ".toml: 键 " key " 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入" >> errfile
      }
    }
  ' "$file"
  LC_ALL=C sort -u -o "$TMP/$name.keys" "$TMP/$name.keys"
}

parse_dict zh "$I18N_DIR/zh.toml"
parse_dict en "$I18N_DIR/en.toml"

# 键集一致性：zh 有而 en 无，en 有而 zh 无
LC_ALL=C comm -23 "$TMP/zh.keys" "$TMP/en.keys" | while IFS= read -r key; do
  printf 'error: zh.toml 有键 %s，en.toml 缺失\n' "$key" >> "$TMP/errors"
done
LC_ALL=C comm -13 "$TMP/zh.keys" "$TMP/en.keys" | while IFS= read -r key; do
  printf 'error: en.toml 有键 %s，zh.toml 缺失\n' "$key" >> "$TMP/errors"
done

# 模板静态引用
: > "$TMP/used.tsv"
while IFS= read -r file; do
  rel="${file#"$ROOT"/}"
  rel="${rel//\\//}"
  matches="$(grep -oE 'i18n\.[A-Za-z_][A-Za-z0-9_]*' "$file" || true)"
  if [ -z "$matches" ]; then
    continue
  fi
  printf '%s\n' "$matches" | sed 's/^i18n\.//' | LC_ALL=C sort -u | while IFS= read -r key; do
    printf '%s\t%s\n' "$rel" "$key" >> "$TMP/used.tsv"
  done
done < <(find "$ROOT/templates" -type f -name '*.html' -print | LC_ALL=C sort)

check_refs() { # $1=语言名（zh/en） $2=该语言键表
  awk -F'\t' -v dict="$1" -v errfile="$TMP/errors" '
    NR == FNR { have[$1] = 1; next }
    !($2 in have) {
      print "error: " $1 ": 引用 i18n." $2 ", " dict ".toml 缺失" >> errfile
    }
  ' "$2" "$TMP/used.tsv"
}
check_refs zh "$TMP/zh.keys"
check_refs en "$TMP/en.keys"

cut -f2 "$TMP/used.tsv" | LC_ALL=C sort -u > "$TMP/used.keys"

# 站点配置层：[extra.sep.i18n.<lang>] 的键必须是词典已知键（theme.toml 不放该表）。
if [ -f "$ROOT/zola.toml" ]; then
  awk '
    /^\[extra\.sep\.i18n\.[^]]+\][ \t]*$/ { in_section = 1; next }
    /^\[/ { in_section = 0 }
    in_section && /^[A-Za-z0-9_]+[ \t]*=/ {
      line = $0
      eq = index(line, "=")
      key = substr(line, 1, eq - 1)
      gsub(/[ \t]/, "", key)
      print key
    }
  ' "$ROOT/zola.toml" | LC_ALL=C sort -u > "$TMP/cfg.keys"
  LC_ALL=C comm -13 "$TMP/zh.keys" "$TMP/cfg.keys" | while IFS= read -r key; do
    printf 'error: zola.toml [extra.sep.i18n.*] 的键 %s 不在主题词典中\n' "$key" >> "$TMP/errors"
  done
fi
LC_ALL=C comm -23 "$TMP/zh.keys" "$TMP/used.keys" | while IFS= read -r key; do
  printf 'warn: 键 %s 未被模板直接引用（可能是动态键或预留文案）\n' "$key" >&2
done

if [ -s "$TMP/errors" ]; then
  cat "$TMP/errors" >&2
  n="$(wc -l < "$TMP/errors")"
  n="${n//[[:space:]]/}"
  printf '\ni18n 校验失败：%s 项\n' "$n" >&2
  exit 1
fi

zh_count="$(wc -l < "$TMP/zh.keys")"
used_count="$(wc -l < "$TMP/used.keys")"
printf 'i18n 校验通过：%s 个键，模板引用 %s 个\n' "${zh_count//[[:space:]]/}" "${used_count//[[:space:]]/}"
