#!/usr/bin/env python3
"""主题结构快照：抽取导航/侧栏/TOC/题区/文末/页脚/head 关键片段。

不做全页快照（cachebust、base_url、日期都会变），只比对稳定的结构片段。
用法：
    python3 scripts/snapshot.py            # 比对 public/ 与 tests/snapshots/
    python3 scripts/snapshot.py --update   # 用当前 public/ 重写快照
"""

from __future__ import annotations

import difflib
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# 可指向替代产物目录：本地 public/ 被静态服务器占用时，先构建到别处再比对。
PUBLIC = Path(os.environ.get("SEPSNAP_PUBLIC", ROOT / "public"))
SNAPSHOTS = ROOT / "tests" / "snapshots"

CASES = {
    # 首页按设计不显示侧栏（specs/079：首页只做入口），因此不再取 sidebar 片段。
    "home": (PUBLIC / "index.html", ["csp", "theme_init", "topnav", "footer"]),
    "entry": (
        PUBLIC / "demo" / "entry" / "index.html",
        ["csp", "sidebar", "toc", "entry_meta", "doc_footer", "footer"],
    ),
    "entry_en": (
        PUBLIC / "en" / "demo" / "entry" / "index.html",
        ["csp", "sidebar", "toc", "entry_meta", "doc_footer", "footer"],
    ),
    "404": (PUBLIC / "404.html", ["csp", "theme_init"]),
}

PATTERNS = {
    "csp": r'<meta http-equiv="Content-Security-Policy"[^>]*>',
    "theme_init": r'<script src="[^"]*theme-init\.js[^"]*"[^>]*></script>',
    "topnav": r'<nav class="sep-topnav"[^>]*>.*?</nav>',
    "sidebar": r'<aside class="sep-sidebar"[^>]*>.*?</aside>',
    "toc": r'<aside class="sep-toc"[^>]*>.*?</aside>',
    "entry_meta": r'<div class="sep-entry-meta"[^>]*>.*?</div>',
    "doc_footer": r'<footer class="sep-doc-footer"[^>]*>.*?</footer>',
    "footer": r'<footer class="sep-footer"[^>]*>.*?</footer>',
}


def normalize(fragment: str) -> str:
    fragment = re.sub(r"https?://[^\"'\s>]+", "URL", fragment)
    fragment = re.sub(r"\?h=[0-9a-f]+", "?h=HASH", fragment)
    fragment = re.sub(r'datetime="[^"]+"', 'datetime="DATE"', fragment)
    # SRI 随资源内容变化，快照不比具体哈希，只比属性存在。
    fragment = re.sub(r'integrity="sha384-[^"]+"', 'integrity="sha384-HASH"', fragment)
    return fragment.strip() + "\n"


def extract(path: Path, keys: list[str]) -> str:
    if not path.is_file():
        raise SystemExit(f"缺少构建产物：{path}（先运行 zola build）")
    text = path.read_text(encoding="utf-8")
    out: list[str] = []
    for key in keys:
        match = re.search(PATTERNS[key], text, re.S)
        if not match:
            raise SystemExit(f"{path} 缺少片段 {key}")
        out.append(f"<!-- {key} -->\n{normalize(match.group(0))}")
    return "\n".join(out)


def main() -> int:
    update = "--update" in sys.argv
    SNAPSHOTS.mkdir(parents=True, exist_ok=True)
    failed = 0
    for name, (page, keys) in CASES.items():
        current = extract(page, keys)
        target = SNAPSHOTS / f"{name}.html"
        if update:
            target.write_text(current, encoding="utf-8", newline="\n")
            print(f"updated {target.relative_to(ROOT)}")
            continue
        if not target.is_file():
            print(f"缺少快照 {target.relative_to(ROOT)}；用 --update 生成", file=sys.stderr)
            failed += 1
            continue
        expected = target.read_text(encoding="utf-8")
        if current != expected:
            failed += 1
            diff = difflib.unified_diff(
                expected.splitlines(),
                current.splitlines(),
                fromfile=f"{target.name} (committed)",
                tofile=f"{target.name} (current)",
                lineterm="",
            )
            print("\n".join(diff), file=sys.stderr)
    if update:
        return 0
    if failed:
        print(f"\n结构快照失败：{failed} 个用例", file=sys.stderr)
        return 1
    print(f"结构快照通过：{len(CASES)} 个用例")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
