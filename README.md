# 千代田セル（Chiyoda Cell）

**Excel の上位互換をめざす、ローカルファーストのデスクトップ表計算**（試作中）。

SIer の設計書は Excel で書かれ、Excel のまま回覧され、`設計書_最終_v3_山田修正.xlsx` になる。
千代田セルは、その現場をそのまま受け止めたうえで、**版管理・意味のある差分・競合の取り込み**を
ファイル操作の言葉のまま足すことを目指している。

- **Excel 互換が本体**: xlsx をそのまま開き、そのまま返す。図形・結合・書式・数式を保つ
- **保存 ＝ 版を積む**: `.sier`（履歴込みの単一ファイル）に保存すると、そのつど版が残る
- **差分は人が読める形で**: 1 行 = シートの 1 行に直したテキストとして比べる
- **競合コピーを取り込める**: OneDrive などが作る「〜の競合コピー」を見つけて三方マージする
- **Git の言葉は出さない**: コピー・上書き保存・共有フォルダへ送る／受け取る、で通す

設計のよりどころは [`local-first-spec-tool-plan.md`](local-first-spec-tool-plan.md)（計画書）。
開発の決まりごとは [`CLAUDE.md`](CLAUDE.md) にある。

## 今できること

| | 状況 |
|---|---|
| xlsx を開く・書き出す | セル・数式・書式・結合・行列の大きさ・図形（DrawingML を SVG に描き直す） |
| 編集して保存する | 値・数式・書式、行や列の増減、結合、大きさ、非表示、ウィンドウ枠の固定、シートの操作、図形の追加・移動・文字・色、セルの移動 |
| 履歴（`.sier`） | 保存のたびに版を積む。版を選んで表示・書き出し |
| 差分 | 版どうしを行・語の単位で比べ、変わったセルに色を付ける |
| マージ | 競合コピーを見つけて三方マージ。衝突は左右に並べて選ぶ。両方が行を増減した場合も突き合わせる |
| 共有 | 共有フォルダへ送る／受け取る。フォルダの中身を版の数つきで一覧する |

**まだできないこと**: 行や列そのものの移動、シートの保護、EMF/WMF 画像の表示、マクロの実行。
保存できない操作をしたときは、保存前に画面が知らせる（黙って失わない）。

**未検証**: 本物の Excel での読み込み確認はこれから（開発機に Excel が無いため）。
その代わり、`samples/` の往復テストと、ヘッドレスブラウザでの画面の点検で見張っている。

## 作り

Rust のワークスペース＋ Tauri 2 ＋ Univer（OSS 版）。

| 場所 | 中身 |
|------|------|
| `crates/sier-ooxml` | xlsx の読み書き。**保持型**（作り直さず、変える所の XML だけを書き換える） |
| `crates/sier-render` | 図形の SVG 化と、画面用データ（JSON）の作成 |
| `crates/sier-diff` | 正規化テキストへの投影と、版どうしの差分 |
| `crates/sier-store` | `.sier`（SQLite の単一ファイル）の読み書き |
| `crates/sier-sync` | 競合コピーの検知と三方マージ、フォルダの監視 |
| `crates/sier-app` | アプリの操作をまとめた層（コマンドと Tauri の共通土台） |
| `crates/sier-cli` | コマンド `sier` |
| `app/` | 画面（Vite + TypeScript + Univer） |
| `app/src-tauri` | デスクトップアプリの殻（Tauri 2） |

**保持型** が中核の考え方。読んで書き直すと、知らない設定（入力規則・条件付き書式・
ピボット・マクロなど）が落ちる。だから元の XML をほぼそのまま残し、変えるところの
バイト範囲だけを差し替える。`samples/features-demo.xlsx` が、その見張り役。

## 動かす

必要なもの: Rust 1.88 以上、Node.js 22 以上。

```sh
# 1 つの xlsx を見る
cargo run -p sier-cli -- view samples/shapes-demo.xlsx --out app/data/shapes-demo
cd app && npm install && npm run dev     # http://localhost:5173/?view=shapes-demo.json

# 履歴つきで見る（保存 → 画面用データ → 表示）
cargo run -p sier-cli -- save 作業.sier samples/diff-before.xlsx -m 初版
cargo run -p sier-cli -- app 作業.sier --out app/data
cd app && npm run dev                    # http://localhost:5173/

# デスクトップアプリとして動かす
cd app && npm run app
```

コマンドは `sier` に集約している。
`view` / `save` / `edit` / `apply` / `ls` / `log` / `export` / `diff` / `merge` / `push` / `pull` / `app`。

## 確かめる

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                   # 154 件
cd app && npm run typecheck && npm test  # 26 件

# 画面の動きを、人が触らずに点検する（別の端末で npm run dev を上げておく）
node tools/ui-check.mjs                  # ヘッドレス Chrome で実際に操作して合否を出す
```

## ライセンスと依存

本体のライセンスは未定（販売を検討中）。依存ライブラリは MIT / Apache-2.0 を中心に選んでいて、
**GPL / AGPL は 0 件**。調べた内容と、同梱している ECMA-376 由来の資料の扱いは
[`docs/third-party-licenses.md`](docs/third-party-licenses.md) にまとめてある。
一覧は `python3 tools/licenses.py` で作り直せる。

---

Excel および Microsoft は Microsoft Corporation の商標。本プロジェクトは Microsoft とは関係がない。
