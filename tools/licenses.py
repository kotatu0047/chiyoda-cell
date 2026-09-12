#!/usr/bin/env python3
"""依存ライブラリのライセンス一覧を作る（ネットにつながずに、手元の情報だけで作る）。

Rust は `cargo metadata`、フロントエンドは `app/node_modules/*/package.json` を見る。
出力は `docs/third-party-list.md`（配布物に添える表記のもと）。

    python3 tools/licenses.py           # docs/third-party-list.md を書き直す
    python3 tools/licenses.py --check   # 書き直さず、GPL/AGPL が無いかだけ確かめる
"""

from __future__ import annotations

import collections
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "third-party-list.md"

# 採用を避けるライセンス（選べる形で混ざっているだけなら、許容側を選ぶ）
FORBIDDEN = ("GPL-", "AGPL", "SSPL")
# 条件つきで使えるが、扱いに気をつけるもの
WATCH = ("MPL", "LGPL", "CDDL", "EPL")


def tokens(expression: str) -> list[str]:
    """`MIT OR Apache-2.0` のような書き方を、単語に切り分ける。"""
    for separator in "()/,":
        expression = expression.replace(separator, " ")
    return [word for word in expression.split() if word.upper() not in ("OR", "AND", "WITH")]


def matches(expression: str, keywords: tuple[str, ...]) -> bool:
    """`LGPL-2.1` が `GPL-` に引っかからないよう、単語の頭で見る。"""
    return any(word.startswith(keyword) for word in tokens(expression) for keyword in keywords)


def has_choice(expression: str) -> bool:
    """`A OR B` の形なら、条件のゆるいほうを選べる。"""
    return " OR " in expression.upper() or "/" in expression


def rust_packages() -> list[tuple[str, str, str]]:
    """crates.io などから取ってくるクレート（自分たちのクレートは除く）。"""
    raw = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--all-features"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    packages = []
    for package in json.loads(raw)["packages"]:
        if package.get("source") is None:
            continue  # ワークスペース内の自作クレート
        license_ = package.get("license") or (
            f"ファイル: {package['license_file']}" if package.get("license_file") else "不明"
        )
        packages.append((package["name"], package["version"], license_))
    return sorted(set(packages))


def npm_packages() -> list[tuple[str, str, str]]:
    """`app/node_modules` の直下（とスコープ付き）のパッケージ。"""
    root = ROOT / "app" / "node_modules"
    if not root.is_dir():
        return []

    packages: dict[str, tuple[str, str]] = {}
    for entry in sorted(root.iterdir()):
        candidates = sorted(entry.iterdir()) if entry.name.startswith("@") else [entry]
        for candidate in candidates:
            manifest = candidate / "package.json"
            if not manifest.is_file():
                continue
            try:
                data = json.loads(manifest.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            packages[data.get("name", candidate.name)] = (
                data.get("version", "?"),
                normalize_license(data),
            )
    return sorted((name, version, license_) for name, (version, license_) in packages.items())


def normalize_license(data: dict) -> str:
    """`license` は文字列・辞書・配列のどれもありうる。"""
    value = data.get("license") or data.get("licenses") or "不明"
    if isinstance(value, list):
        return " / ".join(item.get("type", "?") if isinstance(item, dict) else str(item) for item in value)
    if isinstance(value, dict):
        return value.get("type", "?")
    return str(value)


def summarize(packages: list[tuple[str, str, str]]) -> list[tuple[str, int]]:
    return collections.Counter(license_ for _, _, license_ in packages).most_common()


def flagged(packages: list[tuple[str, str, str]], keywords: tuple[str, ...], choosable_is_ok=True):
    return [
        p
        for p in packages
        if matches(p[2], keywords) and not (choosable_is_ok and has_choice(p[2]))
    ]


def table(packages: list[tuple[str, str, str]]) -> str:
    lines = ["| 名前 | 版 | ライセンス |", "|------|----|------------|"]
    lines += [f"| {name} | {version} | {license_} |" for name, version, license_ in packages]
    return "\n".join(lines)


def main() -> int:
    rust = rust_packages()
    npm = npm_packages()

    forbidden = flagged(rust, FORBIDDEN) + flagged(npm, FORBIDDEN)
    for name, version, license_ in forbidden:
        print(f"避けたいライセンス: {name} {version} ({license_})", file=sys.stderr)

    if "--check" in sys.argv:
        print(f"Rust {len(rust)} 件、npm {len(npm)} 件を確認しました")
        return 1 if forbidden else 0

    watch = flagged(rust, WATCH) + flagged(npm, WATCH)
    # 選べる形で copyleft が混ざっているものも、選び方を間違えないよう書き出しておく
    choosable = [
        p
        for p in rust + npm
        if has_choice(p[2]) and matches(p[2], FORBIDDEN + WATCH)
    ]
    body = [
        "# 依存ライブラリの一覧（自動生成）",
        "",
        "`python3 tools/licenses.py` で作り直せる。判断や方針は `docs/third-party-licenses.md` を見ること。",
        "",
        f"- Rust: {len(rust)} 件",
        f"- フロントエンド（npm）: {len(npm)} 件",
        "",
        "## 内訳（Rust）",
        "",
        *(f"- {license_}: {count} 件" for license_, count in summarize(rust)),
        "",
        "## 内訳（npm）",
        "",
        *(f"- {license_}: {count} 件" for license_, count in summarize(npm)),
        "",
        "## 気をつけるもの（MPL / LGPL など）",
        "",
        *(f"- {name} {version}: {license_}" for name, version, license_ in watch),
        "",
        "## 選べる形で copyleft が混ざるもの（ゆるいほうを選ぶ）",
        "",
        *(f"- {name} {version}: {license_}" for name, version, license_ in choosable),
        "",
        "## Rust のクレート",
        "",
        table(rust),
        "",
        "## npm のパッケージ",
        "",
        table(npm),
        "",
    ]
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text("\n".join(body), encoding="utf-8")
    print(f"{OUT.relative_to(ROOT)} を書きました（Rust {len(rust)} 件、npm {len(npm)} 件）")
    return 1 if forbidden else 0


if __name__ == "__main__":
    raise SystemExit(main())
