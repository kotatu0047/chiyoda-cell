# Claude Code — project context

## プロジェクト: 千代田セル（Chiyoda Cell、仮称）

Excel の上位互換を目指す、ローカルファーストのデスクトップ表計算ソフト。設計のよりどころは
`local-first-spec-tool-plan.md`（計画書）。仕様に迷ったらこの計画書を読み、決定が変わったら更新する。

### 進め方

- **コミットは確認なしで行う。** 区切りのよい単位（テストが通るコード、ドキュメントの更新）ごとに、
  日本語のコミットメッセージでコミットし、結果のハッシュを報告する。
  リモートへの push や外部への公開は、別途確認してから行う。
- **やり取り・コミットメッセージ・コード内のコメントは日本語で書く。**
- 変更後は `cargo fmt --all`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `cargo test --workspace`、`app` では `npm run typecheck` と `npm test` を通す。
- 画面の動きは `node tools/ui-check.mjs`（別の端末で `npm run dev` を上げておく）で点検できる。
  ヘッドレスの Chrome で実際に操作して、「その編集が保存待ちに入るか」「保存できない操作を
  ちゃんと警告するか」を確かめる。手順は `app/src/probe.ts`。

### 制約（重要）

- **資金のない個人開発。商用ライブラリは使わない。** 将来 SIer に販売する想定なので、依存ライブラリは
  MIT / Apache-2.0 などを優先し、GPL / AGPL は採用前に影響を確認する。
- **Univer は OSS 版のみ。** メタパッケージ `@univerjs/presets` は Pro 版（`@univerjs-pro/*`）を
  引き込むため使わない。`@univerjs/preset-sheets-core` と `@univerjs/preset-sheets-drawing` を直接使う。
- **対応形式は xlsx のみ。** 旧形式の `.xls`（BIFF）は対象外。
- **`samples/private/` は機密**（実案件のファイル）。git 管理外で、コミットしない。
- 依存を足したら `python3 tools/licenses.py` で `docs/third-party-list.md` を作り直す。
  判断のまとめは `docs/third-party-licenses.md`。

### 構成

| 場所 | 中身 |
|------|------|
| `crates/sier-ooxml` | xlsx の読み書き。保持型ラウンドトリップ、図形（DrawingML）、書式、編集（値・行列・結合・大きさ・非表示・枠の固定・シート・書式・図形） |
| `crates/sier-render` | 図形の SVG 化と、表示用データ（JSON）の作成 |
| `crates/sier-diff` | 正規化テキストへの投影と、版どうしの差分 |
| `crates/sier-store` | `.sier`（履歴つき単一ファイル）の読み書き |
| `crates/sier-sync` | 競合コピーの検知と三方マージ |
| `crates/sier-app` | アプリの操作（開く・保存・履歴・差分・マージ・フォルダの一覧）。コマンドと Tauri の共通土台 |
| `crates/sier-cli` | コマンド `sier` |
| `app/src-tauri` | デスクトップアプリ（Tauri）の殻 |
| `app/` | Univer での表示（Vite + TypeScript） |
| `samples/` | 互換回帰セット。`make_shapes_sample` / `make_styles_sample` / `make_features_sample` で生成できる |

### 動かし方

```sh
# 1 つの xlsx を見る
cargo run -p sier-cli -- view samples/shapes-demo.xlsx --out app/data/shapes-demo
cd app && npm run dev            # http://localhost:5173/?view=shapes-demo.json

# 履歴つきで見る（保存 → 画面用データ → 表示）
cargo run -p sier-cli -- save 作業.sier samples/diff-before.xlsx -m 初版
cargo run -p sier-cli -- app 作業.sier --out app/data
cd app && npm run dev            # http://localhost:5173/
```

コマンドは `sier`（`crates/sier-cli`）に集約している。
`view` / `save` / `edit` / `apply` / `ls` / `log` / `export` / `diff` / `merge` / `push` / `pull` / `app`。
`apply` は画面と同じ形の編集（JSON）をまとめて反映するので、画面を動かさずに動作を確かめられる。

画面の点検（人が触らずに確かめる）:

```sh
cd app && npm run dev &          # 開発サーバ
node tools/ui-check.mjs          # ヘッドレス Chrome で操作して合否を出す
```

デスクトップアプリ（Tauri）として動かす場合:

```sh
cd app && npm run app     # WSL では WSLg の画面に出る
```

開発は WSL 上。Windows 側のプログラム（ブラウザ、将来は Excel）は `powershell.exe` 経由で呼べる。

<!-- cloude-code-toolbox:mcp-skills-awareness-begin -->

### MCP & Skills awareness (Cloude Code ToolBox)

_Last synced: 2026-09-11T06:01:05.722Z._

- **Full report:** `.claude/cloude-code-toolbox-mcp-skills-awareness.md` in this workspace (auto-overwritten on each scan). Use it as ground truth for configured servers and skill folders.
- **MCP:** For **live tools** in Claude Code, enable the matching server via `/mcp`. Servers are configured in `~/.claude.json` (user) and `.mcp.json` (project).
- **When the user’s task matches a server** (e.g. Confluence work and a **Confluence** / **Atlassian** MCP is listed), **prefer that server id** and plan on tool use—not only file search.
- **Skills:** Folders below contain `SKILL.md`; attach or cite paths in chat when relevant.

#### Workspace MCP

- `/home/yamam/sand/chiyoda/.mcp.json` _(workspace: chiyoda)_ — _file missing_

_No active workspace servers in mcp.json._

#### User MCP

- `/home/yamam/.claude.json` — _file missing_

_No active user-scoped servers in mcp.json._

#### Project skills

_None found (or no workspace open)._

#### User skills

_None found._

<!-- cloude-code-toolbox:mcp-skills-awareness-end -->
