#!/usr/bin/env python3
"""第三方产物完整性校验：把随主题分发的 MathJax / SRE / littlefoot / 字体等
第三方文件的 SHA-256 钉进 THIRD-PARTY.lock，比对工作树，发现被改动或替换。

用法：
    python3 scripts/verify-third-party-lock.py          # 校验
    python3 scripts/verify-third-party-lock.py --print  # 打印当前应写入的锁内容
"""

from __future__ import annotations

import hashlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCK = ROOT / "THIRD-PARTY.lock"

# 组 = 名称 → (版本, 许可, 来源, 文件 glob 列表)
GROUPS = {
    "mathjax-tex-svg": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        ["static/mathjax/tex-svg.js"],
    ),
    "mathjax-tex-extensions": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        ["static/mathjax/input/tex/extensions/*.js"],
    ),
    "mathjax-sre-worker": (
        "4.1.3 (SRE 4.1.2)",
        "Apache-2.0",
        "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        ["static/mathjax/sre/speech-worker.js"],
    ),
    "mathjax-sre-require": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        ["static/mathjax/sre/require.mjs", "static/mathjax/sre/require.d.mts"],
    ),
    "mathjax-mathmaps": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        ["static/mathjax/sre/mathmaps/*.json"],
    ),
    "mathjax-newcm-font": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/@mathjax/mathjax-newcm-font/-/mathjax-newcm-font-4.1.3.tgz",
        [
            "static/mathjax/fonts/mathjax-newcm-font/package.json",
            "static/mathjax/fonts/mathjax-newcm-font/svg.js",
            "static/mathjax/fonts/mathjax-newcm-font/svg/dynamic/*.js",
        ],
    ),
    "mathjax-mhchem-font": (
        "4.1.3",
        "Apache-2.0",
        "https://registry.npmjs.org/@mathjax/mathjax-mhchem-font-extension/-/mathjax-mhchem-font-extension-4.1.3.tgz",
        [
            "static/mathjax/fonts/mathjax-mhchem-font-extension/package.json",
            "static/mathjax/fonts/mathjax-mhchem-font-extension/svg.js",
        ],
    ),
    "littlefoot-js": (
        "4.1.4",
        "MIT",
        "https://github.com/davidchambers/littlefoot/releases/tag/v4.1.4",
        ["static/js/littlefoot.js"],
    ),
    "littlefoot-css": (
        "4.1.4",
        "MIT",
        "https://github.com/davidchambers/littlefoot/releases/tag/v4.1.4",
        ["static/css/littlefoot.css"],
    ),
    "medium-zoom": (
        "1.1.2",
        "MIT",
        "https://registry.npmjs.org/medium-zoom/-/medium-zoom-1.1.2.tgz",
        [
            "static/js/medium-zoom.min.js",
            "static/js/medium-zoom.LICENSE.txt",
        ],
    ),
    "fonts-lxgwwenkaigb": (
        "LXGW WenKai GB 1.530",
        "SIL OFL 1.1",
        "https://github.com/lxgw/LxGWTeXWen/releases/tag/v1.530",
        ["static/fonts/lxgwwenkaigb/*.woff2"],
    ),
    "fonts-lxgwwenkaimonogb": (
        "LXGW WenKai Mono GB 1.530",
        "SIL OFL 1.1",
        "https://github.com/lxgw/LxGWTeXWen/releases/tag/v1.530",
        ["static/fonts/lxgwwenkaimonogb/*.woff2"],
    ),
    "fonts-sourcesanspro": (
        "Source Sans Pro v24 (Google Fonts static)",
        "SIL OFL 1.1",
        "https://github.com/google/fonts/raw/main/ofl/sourcesans3/SourceSans3%5Bopsz%2Cwght%5D.ttf",
        ["static/fonts/sourcesanspro/*.woff2"],
    ),
    "fonts-license": (
        "SIL OFL 1.1",
        "SIL OFL 1.1",
        "https://openfontlicense.org/open-font-license-official-text/",
        ["static/fonts/OFL.txt"],
    ),
}


def files_of(patterns: list[str]) -> list[Path]:
    found: list[Path] = []
    for pattern in patterns:
        found.extend(ROOT.glob(pattern))
    return sorted(found)


def aggregate(files: list[Path]) -> str:
    hasher = hashlib.sha256()
    for file in files:
        digest = hashlib.sha256(file.read_bytes()).hexdigest()
        hasher.update(f"{digest}  {file.relative_to(ROOT).as_posix()}\n".encode("utf-8"))
    return hasher.hexdigest()


def render() -> str:
    lines = [
        "# THIRD-PARTY.lock —— 随主题分发的第三方产物完整性清单。",
        "# 每组 sha256 = 对“每文件 sha256 + 相对路径”排序拼接后再取 sha256；",
        "# 用 python3 scripts/verify-third-party-lock.py 比对工作树。",
        "# Pagefind 不随主题分发（构建后由站点生成），故不在此列。",
        "",
    ]
    for name, (version, license, source, patterns) in GROUPS.items():
        files = files_of(patterns)
        lines.append(f"[{name}]")
        lines.append(f"version = {version}")
        lines.append(f"license = {license}")
        lines.append(f"source = {source}")
        lines.append(f"count = {len(files)}")
        lines.append(f"sha256 = {aggregate(files)}")
        lines.append("")
    return "\n".join(lines)


def verify() -> int:
    if not LOCK.is_file():
        print(f"error: 缺少 {LOCK.relative_to(ROOT)}；先用 --print 生成", file=sys.stderr)
        return 1
    text = LOCK.read_text(encoding="utf-8")
    current: dict[str, str] = {}
    for block in text.split("\n["):
        if "]" not in block:
            continue
        header, _, body = block.partition("]")
        name = header.strip()
        if not name:
            continue
        for line in body.splitlines():
            if line.strip().startswith("sha256 ="):
                current[name] = line.split("=", 1)[1].strip()
    failed = 0
    for name, (version, _license, _source, patterns) in GROUPS.items():
        files = files_of(patterns)
        actual = aggregate(files)
        expected = current.get(name)
        if expected is None:
            print(f"error: {name} 未在锁文件中登记", file=sys.stderr)
            failed += 1
        elif expected != actual:
            print(f"error: {name} 哈希不符（期望 {expected}，实际 {actual}）", file=sys.stderr)
            if name == "mathjax-newcm-font":
                for file in files:
                    print(f"  debug {file.relative_to(ROOT).as_posix()} {hashlib.sha256(file.read_bytes()).hexdigest()}", file=sys.stderr)
            failed += 1
        else:
            print(f"ok {name} ({len(files)} 个文件)")
    if failed:
        print(f"\n第三方完整性校验失败：{failed} 组", file=sys.stderr)
        return 1
    print("\n第三方完整性校验通过")
    return 0


if __name__ == "__main__":
    if "--print" in sys.argv:
        sys.stdout.write(render())
    else:
        raise SystemExit(verify())
