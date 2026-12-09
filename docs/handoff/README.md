# 引き継ぎ資料（2026-12-09 作成）

別の PC で千代田セルの開発を続けるための資料。最初にこのファイルを読み、
細かい経緯が要るときは [`会話ログ-2026-09.md`](会話ログ-2026-09.md) を見る。

| ファイル | 中身 |
|----------|------|
| `README.md`（これ） | 現状・環境の作り方・決まりごと・次にやること |
| `会話ログ-2026-09.md` | これまでの Claude Code との会話（2026-09-11〜12、ユーザーの発言と返答の本文） |
| `memory/` | Claude Code が覚えていた「決まりごと」の写し。新しい PC の Claude Code に戻す（下記） |

---

## 1. いまの状態

- リポジトリ: https://github.com/kotatu0047/chiyoda-cell （private、ブランチ `main`）
- 最後のコミット（この資料の前）: `93c209c` README を書き、Tauri の生成ファイルを追跡から外す
- テスト（前回 9/12 時点）: `cargo test --workspace` 154 件、`app` の `npm test` 26 件、画面の点検 `tools/ui-check.mjs` 10 項目、すべて合格
- 計画書 `local-first-spec-tool-plan.md` §10.5 のとおり、**MVP 8 項目はすべて「可」または「一部可」**
  - 1〜7: 可（xlsx の編集と保持型の書き出し、`.sier` 保存、Univer 表示、差分、エクスポート、競合コピーのマージ、Explorer 風の一覧）
  - 8 互換回帰セット: 一部可（`samples/features-demo.xlsx` などの自作見本で見張っている。実案件ファイルと本物の Excel との比較はまだ）

### まだできないこと（画面では警告が出る）

- 行・列そのものの移動の保存
- シートの保護
- EMF / WMF 画像の表示（Visio 由来の図。計画書 §12 の 15）
- マクロ（`vbaProject.bin` は壊さず残すだけ）

---

## 2. 新しい PC での環境の作り方

前の PC は **Windows + WSL2（Ubuntu）** で、作業場所は `~/sand/chiyoda`。同じ形にするのがいちばん楽。

### 2.1 必要なもの

| もの | 前の PC の版 | 最低 |
|------|-------------|------|
| Rust（rustup） | 1.95.0 | 1.88（edition 2024） |
| Node.js / npm | 22.22.3 / 10.9.8 | Node 22 |
| Git、GitHub CLI（`gh`） | — | — |
| Windows 側の Google Chrome | — | 画面の点検（`ui-check.mjs`）が `/mnt/c/Program Files/Google/Chrome/...` を使う |

Tauri（デスクトップアプリ）を WSL で動かすための Ubuntu パッケージ:

```sh
sudo apt update
sudo apt install -y build-essential curl wget file libssl-dev pkg-config \
  libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev
```

### 2.2 取ってきて動かす

```sh
gh auth login                                   # GitHub に入る（private リポジトリのため）
mkdir -p ~/sand && cd ~/sand
gh repo clone kotatu0047/chiyoda-cell chiyoda   # フォルダ名は chiyoda にそろえる（下の 2.3 のため）
cd chiyoda

cargo test --workspace                          # 初回は依存の取得とビルドで時間がかかる
cd app && npm install && npm run typecheck && npm test
```

画面を見る・点検する手順はリポジトリ直下の `README.md` と `CLAUDE.md` の「動かし方」のとおり。

### 2.3 Claude Code の記憶を戻す

Claude Code の「記憶」はリポジトリではなく PC 側（`~/.claude/projects/<作業場所>/memory/`）にあるため、
写しを `docs/handoff/memory/` に置いた。作業場所が `/home/<ユーザー名>/sand/chiyoda` なら、
フォルダ名は `/` を `-` に置き換えたものになる。

```sh
# 例: ユーザー名が yamam で ~/sand/chiyoda に置いた場合
mkdir -p ~/.claude/projects/-home-yamam-sand-chiyoda/memory
cp docs/handoff/memory/*.md ~/.claude/projects/-home-yamam-sand-chiyoda/memory/
```

戻さなくても `CLAUDE.md` に主な決まりごとは書いてあるので大きくは困らないが、戻しておくと確実。

> 前の会話そのものを続き（`claude --resume`）で開きたい場合は、前の PC の
> `~/.claude/projects/-home-yamam-sand-chiyoda/*.jsonl` を同じ場所へコピーする。
> ただし大きい（約 14 MB）うえ、作業場所の道のりが同じでないと一覧に出ない。
> 通常は新しい会話で「`docs/handoff/README.md` を読んで続きを」と頼めば十分。

### 2.4 前の PC から手で運ぶもの

git に入っていないので、必要なら手で運ぶ。

- `samples/private/` — 実案件の機密ファイル置き場（**現時点では空**。今後入れた場合は git でなく安全な手段で運ぶ）
- `*.sier` などの作業ファイル（試しに作ったものだけなら不要）
- `app/data/`、`target/`、`node_modules/`、`test-output/` は作り直せるので運ばない

---

## 3. 決まりごと（ユーザーの指示）

`CLAUDE.md` と `memory/` にも同じことが書いてある。

- **商用ライブラリは使わない**（資金のない個人開発）。将来 SIer に売るので MIT / Apache-2.0 を優先、GPL / AGPL は採用前に影響を確認
- **Univer は OSS 版のみ**。`@univerjs/presets` は Pro 版を引き込むので使わない
- **xlsx のみ**。旧 `.xls` は対象外
- **コミットは確認なしで行う**（日本語のメッセージ、ハッシュを報告）。**push や外部への公開は確認してから**
- **聞かないと分からないことが出るまで、自分で実装を進める**。次の作業は計画書の MVP と未決事項から選ぶ
- **「Excel の横で動くコンパニオン」案は却下済み**。本製品は Excel の上位互換エディタそのもの
- ユーザーは Rust / Tauri を学びながら進めているので、コードは素直に書き、分かりにくい所は日本語で説明する
- やり取り・コメント・コミットメッセージは日本語
- 変更後は `cargo fmt --all` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace`、`app` で `npm run typecheck` と `npm test`

---

## 4. 次にやること（候補）

止まっている大物は **本物の Excel での比較**（ユーザーが Excel を買ったら着手）。
Windows 側の Excel を `powershell.exe` 経由で COM 操作し、書き出した xlsx を開いて壊れていないか・
見た目が合うかを確かめる計画（計画書 §5.4）。

Excel がなくてもできるもの:

1. 行・列そのものの移動を保存できるようにする（今は警告だけ）
2. EMF / WMF 画像の表示（未決事項 15）
3. Tauri の実機（WSLg / Windows）での一通りの動作確認
4. シートの保護の保持と編集
5. 未決事項（計画書 §12）のうち決められるもの: 許容差分ポリシー、主ファイル規約、Diff の可視化方式など

実案件の xlsx が手に入ったら `samples/private/` に置いて `cargo test -p sier-ooxml` を回すと、
本物のファイルで往復が壊れないかを確かめられる（いちばん効く検証）。

---

## 5. ハマりどころ（前の PC で分かったこと）

- **WSL には Linux 版のブラウザが無い**。画面の確認は Windows の Chrome をヘッドレスで呼ぶ（`tools/ui-check.mjs` が自動で探す）。
  Windows の Chrome は WSL 側の道のり（`/home/...`）を読めないので、ファイルは開発サーバ経由で渡す
- **Tauri を WSLg で動かすとき**は `WEBKIT_DISABLE_DMABUF_RENDERER=1` が要ることがある（画面が真っ白になる場合）
- **Excel の日付シリアル値**は 1900 年のうるう年バグのため 60 を境に 1 日ずれる（実装済み）
- **保持型の書き換え**: シートの XML は作り直さず、変わった属性・要素のバイト範囲だけを後ろから置き換える。
  この方針を崩す変更（XML の再生成）は入れない
