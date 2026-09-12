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
  `cargo test --workspace`、`app` では `npx tsc --noEmit` を通す。

### 制約（重要）

- **資金のない個人開発。商用ライブラリは使わない。** 将来 SIer に販売する想定なので、依存ライブラリは
  MIT / Apache-2.0 などを優先し、GPL / AGPL は採用前に影響を確認する。
- **Univer は OSS 版のみ。** メタパッケージ `@univerjs/presets` は Pro 版（`@univerjs-pro/*`）を
  引き込むため使わない。`@univerjs/preset-sheets-core` と `@univerjs/preset-sheets-drawing` を直接使う。
- **対応形式は xlsx のみ。** 旧形式の `.xls`（BIFF）は対象外。
- **`samples/private/` は機密**（実案件のファイル）。git 管理外で、コミットしない。

### 構成

| 場所 | 中身 |
|------|------|
| `crates/sier-ooxml` | xlsx の読み書き。保持型ラウンドトリップ、図形（DrawingML）、書式 |
| `crates/sier-render` | 図形の SVG 化と、表示用データ（JSON）の作成 |
| `app/` | Univer での表示（Vite + TypeScript） |
| `samples/` | 互換回帰セット。`make_shapes_sample` / `make_styles_sample` で生成できる |

### 動かし方

```sh
cargo run -p sier-render --example preview -- samples/shapes-demo.xlsx test-output/shapes-demo
cd app && npm run dev   # http://localhost:5173/?view=shapes-demo.json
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
