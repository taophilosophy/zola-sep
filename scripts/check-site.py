#!/usr/bin/env python3
"""sep-site.toml 契约校验：零第三方依赖，Python 3.11+ 的 tomllib。

用法：python3 scripts/check-site.py [sep-site.toml]
校验未知键、导航项的 path/url 二选一、labels/key/text 至少一项、
langs/target/active_match 类型、直出链接字段的 URL scheme（拒绝 javascript: 等，
并拒绝可被浏览器 URL 解析剥除的控制字符与首尾空白），以及可选 analytics 配置。
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

TOP_KEYS = {
    "github",
    "license",
    "logo",
    "logo_dark",
    "og_image",
    "edit_base",
    "brand",
    "tagline",
    "description",
    "nav",
    "analytics",
}
NAV_KEYS = {"key", "text", "labels", "path", "url", "items", "langs", "target", "active_match"}
ANALYTICS_KEYS = {"service", "id", "respect_dnt", "send_page_view"}
TARGETS = {"_blank", "_self", "_parent", "_top"}

# 站点身份里直出到 href/src 的字段只允许 http/https/mailto/tel 或相对路径；
# 拒绝 javascript:/data:/vbscript: 等可被当作可点击链接或图片地址的 scheme。
SAFE_URL_SCHEMES = {"http", "https", "mailto", "tel"}
URL_SCHEME_RE = re.compile(r"^([a-zA-Z][a-zA-Z0-9+.\-]*):")


def check_url(value: object, path: str, errors: list[str]) -> None:
    if not isinstance(value, str) or not value:
        errors.append(f"{path} 必须是非空字符串")
        return
    # 浏览器解析 URL 时会剥除 ASCII 制表符/换行；若不先拒绝控制字符，
    # "java\tscript:" 会绕过下面的 scheme 正则（模板 trim 后同样命中），
    # 最终落成可点击的 javascript: 链接。首尾空白同理，一并拒绝。
    if value != value.strip():
        errors.append(f"{path} 不得含首尾空白")
        return
    if any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in value):
        errors.append(f"{path} 不得含控制字符（会绕过 scheme 检查）")
        return
    match = URL_SCHEME_RE.match(value)
    if match and match.group(1).lower() not in SAFE_URL_SCHEMES:
        errors.append(f"{path} 只允许 http/https/mailto/tel scheme 或相对路径，拒绝 {match.group(1)}:")


def check_localized(value: object, path: str, errors: list[str]) -> None:
    if not isinstance(value, dict):
        errors.append(f"{path} 必须是本地化表 {{ zh = \"...\", en = \"...\" }}")
        return
    if not value:
        errors.append(f"{path} 不能为空")
    for lang, text in value.items():
        if not isinstance(lang, str) or not lang:
            errors.append(f"{path} 的语言键必须是非空字符串")
        if not isinstance(text, str) or not text:
            errors.append(f"{path}.{lang} 必须是非空字符串")


def check_nav(items: object, path: str, errors: list[str]) -> None:
    if not isinstance(items, list):
        errors.append(f"{path} 必须是数组")
        return
    for index, item in enumerate(items):
        here = f"{path}[{index}]"
        if not isinstance(item, dict):
            errors.append(f"{here} 必须是表")
            continue
        unknown = sorted(set(item) - NAV_KEYS)
        if unknown:
            errors.append(f"{here} 有未知键：{', '.join(unknown)}")

        has_path = isinstance(item.get("path"), str) and bool(item["path"])
        has_url = isinstance(item.get("url"), str) and bool(item["url"])
        if has_path and has_url:
            errors.append(f"{here} 不能同时写 path 与 url")
        if not has_path and not has_url and "items" not in item:
            errors.append(f"{here} 必须写 path、url 或 items 之一")
        if has_path and not item["path"].startswith("@/"):
            errors.append(f"{here}.path 必须以 @/ 开头（Zola 内容路径）")
        if has_url:
            check_url(item["url"], f"{here}.url", errors)

        if "labels" in item:
            check_localized(item["labels"], f"{here}.labels", errors)
        if "key" in item and (not isinstance(item["key"], str) or not item["key"]):
            errors.append(f"{here}.key 必须是非空字符串")
        if "text" in item and (not isinstance(item["text"], str) or not item["text"]):
            errors.append(f"{here}.text 必须是非空字符串")
        if not any(k in item for k in ("labels", "key", "text")):
            errors.append(f"{here} 至少要写 labels、key 或 text 之一")

        if "items" in item:
            check_nav(item["items"], f"{here}.items", errors)
        if "langs" in item:
            langs = item["langs"]
            if not isinstance(langs, list) or not all(isinstance(x, str) and x for x in langs):
                errors.append(f"{here}.langs 必须是非空字符串数组")
        if "target" in item and item["target"] not in TARGETS:
            errors.append(f"{here}.target 只能是 {', '.join(sorted(TARGETS))}")
        if "active_match" in item:
            pattern = item["active_match"]
            if not isinstance(pattern, str) or not pattern:
                errors.append(f"{here}.active_match 必须是非空字符串")
            else:
                try:
                    re.compile(pattern)
                except re.error as exc:
                    errors.append(f"{here}.active_match 不是合法正则：{exc}")


def check_analytics(value: object, errors: list[str]) -> None:
    if not isinstance(value, dict):
        errors.append("analytics 必须是表")
        return
    unknown = sorted(set(value) - ANALYTICS_KEYS)
    if unknown:
        errors.append(f"analytics 有未知键：{', '.join(unknown)}")
    if "service" in value and value["service"] not in ("google",):
        errors.append("analytics.service 目前只支持 google")
    if "id" in value:
        ga_id = value["id"]
        if not isinstance(ga_id, str) or not re.fullmatch(r"G-[A-Z0-9]+", ga_id):
            errors.append("analytics.id 必须是 GA4 格式 G-XXXX")
    for key in ("respect_dnt", "send_page_view"):
        if key in value and not isinstance(value[key], bool):
            errors.append(f"analytics.{key} 必须是布尔值")


def main() -> int:
    arg = sys.argv[1] if len(sys.argv) > 1 else "sep-site.toml"
    path = Path(arg)
    if ".." in path.parts:
        print(f"error: 路径不允许包含 ..: {arg}", file=sys.stderr)
        return 1
    if path.suffix != ".toml":
        print(f"error: 只接受 .toml: {arg}", file=sys.stderr)
        return 1
    if not path.is_file():
        print(f"error: 找不到 {path}", file=sys.stderr)
        return 1
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as exc:
        print(f"error: 读取 {path} 失败：{exc}", file=sys.stderr)
        return 1

    errors: list[str] = []
    unknown = sorted(set(data) - TOP_KEYS)
    if unknown:
        errors.append(f"未知顶层键：{', '.join(unknown)}")
    for key in ("github", "logo", "logo_dark", "og_image", "edit_base"):
        if key in data:
            check_url(data[key], key, errors)
    if "license" in data and (not isinstance(data["license"], str) or not data["license"]):
        errors.append("license 必须是非空字符串")
    for key in ("brand", "tagline", "description"):
        if key in data:
            check_localized(data[key], key, errors)
    if "nav" in data:
        check_nav(data["nav"], "nav", errors)
    if "analytics" in data:
        check_analytics(data["analytics"], errors)

    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        print(f"\n{path} 校验失败：{len(errors)} 项", file=sys.stderr)
        return 1
    nav_count = len(data.get("nav", []))
    print(f"{path} 校验通过：{nav_count} 个顶层导航项")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
