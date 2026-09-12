# 第三者のソフトウェア・資料のライセンス

千代田セルは SIer への販売を想定している（計画書 §11）。売り物に他人の成果物を同梱する以上、
**何を・どの条件で同梱しているか**を、いつでも説明できる状態にしておく。このファイルはその判断を書いたもの。
機械が作る一覧は `docs/third-party-list.md`（`python3 tools/licenses.py` で作り直せる）。

- 最終確認: 2026-09-12
- 方針: MIT / Apache-2.0 などのゆるいライセンスを優先する。GPL / AGPL は採用前に影響を確認する。
- **免責: これは開発者が調べた内容であって、法律家の判断ではない。販売の直前に、
  弁護士または詳しい人にひととおり見てもらうこと。**

## 1. 今の状態（2026-09-12 時点）

| 対象 | 件数 | GPL / AGPL | 備考 |
|------|------|------------|------|
| Rust のクレート | 494 | 0 件 | ほとんどが `MIT OR Apache-2.0` |
| フロントエンド（npm） | 167 | 0 件 | Univer は Apache-2.0、あとは MIT が中心 |

`python3 tools/licenses.py --check` で、GPL / AGPL / SSPL が混ざっていないかを確かめられる
（見つかると終了コードが 1 になるので、後で CI に入れられる）。

## 2. 気をつける必要があるもの

### 2.1 MPL-2.0（ファイル単位のコピーレフト）

| パッケージ | どこから来ているか |
|------------|--------------------|
| `cssparser` / `cssparser-macros` / `selectors` / `dtoa-short` | Tauri（`tauri-utils` → `dom_query`） |
| `option-ext` | Tauri（`dirs` → `dirs-sys`） |
| `lightningcss`（と OS 別のバイナリ） | Vite（ビルド時だけ使う。配布物には入らない） |

MPL-2.0 は「そのファイルを**改変したら**、改変後のソースを同じ条件で公開する」という条件で、
自分たちのコードまで公開する必要はない（GPL とはここが違う）。**そのまま使う限り、本体を
プロプライエタリのまま売れる。** 条件は次の 2 つ。

- これらのクレートを**フォークして書き換えない**（どうしても直すときは、直した部分を公開する）
- 配布物にライセンス表記を同梱する（後述の NOTICE）

### 2.2 選べる形で copyleft が混ざるもの

`r-efi`（`MIT OR Apache-2.0 OR LGPL-2.1-or-later`）は、こちらが MIT または Apache-2.0 を選べる。
選んだ側の表記だけすればよい。

### 2.3 画面を描く土台（WebView）

Tauri は OS の WebView を使う。同梱するのではなく、OS のものを借りる形になる。

- **Windows（製品の対象）**: Microsoft Edge WebView2 ランタイム。Microsoft の再配布条件に従えば、
  インストーラに同梱・またはブートストラップできる。**販売前に、そのときの配布条件を読み直すこと。**
- Linux（開発時）: WebKitGTK（LGPL）。動的リンクなので、そのまま利用してよい。

### 2.4 Univer（OSS 版）

`@univerjs/*` は Apache-2.0。Apache-2.0 は表記（NOTICE）が要るだけで、プロプライエタリ製品に組み込める。
ただし **Pro 版（`@univerjs-pro/*`）は商用ライセンス**なので、依存に入れないこと（CLAUDE.md の制約）。
メタパッケージ `@univerjs/presets` は Pro を引き込むため使わない。

## 3. `presetShapeDefinitions.xml`（計画書 §12 の未決事項 14）

`crates/sier-ooxml/data/presetShapeDefinitions.xml` は、Office の図形 187 種類の形を決めている定義で、
Apache POI のリポジトリから取得した（バイト単位で同一）。調べた結果は次のとおり。

1. **中身は ECMA-376（Office Open XML）の付属資料**であって、POI が書いたコードではない。
2. Apache POI の `LICENSE` には「APACHE POI SUBCOMPONENTS」として、ECMA-376 由来の定義について
   次の説明がある（`legal/LICENSE`、"Office Open XML schemas" の項）。

   > The Office Open XML schema definitions used by Apache POI are a part of the Office Open XML
   > ECMA Specification (ECMA-376). As defined in section 9.4 of the ECMA bylaws, this specification
   > is available to all interested parties without restriction:
   > **9.4 All documents when approved shall be made available to all interested parties without restriction.**
   > Furthermore, both Microsoft and Adobe have granted patent licenses to this work.

3. POI 自身も、このファイルを **Apache RAT（ライセンスヘッダ検査）の除外リストに入れて**、
   ヘッダを付けずにそのまま配布している（`build.gradle` の `rat` 除外に
   `poi/src/main/resources/org/apache/poi/sl/draw/geom/presetShapeDefinitions.xml` がある）。
   つまり「POI の著作物ではなく、ECMA 由来の資料をそのまま置いている」という扱い。

**暫定の結論:** 同梱してよい。根拠は ECMA の会則 9.4（承認された標準は制限なく誰でも入手できる）と、
Microsoft / Adobe の特許ライセンス（Microsoft Open Specification Promise）。Apache POI の著作権表示を
うたう必要はない（POI の著作物ではないため）。ただし**出どころは明記する**（`data/README.md` と NOTICE）。

**販売前にもう一度見るべき点:** ECMA / ISO の文書そのものの再配布条件は、標準化団体によって
言い回しが変わることがある。契約書を書く段階で、最新の ECMA-376 の配布条件を読み直すこと。

## 4. 配布物に入れるもの（これから作る）

インストーラと、アプリの「このソフトについて」から見られる場所に、次を含める。

1. 本体のライセンス（未決。計画書 §12 の 10 番）
2. `docs/third-party-list.md` をもとにした一覧（名前・版・ライセンス）
3. Apache-2.0 のものについての表記（Univer など）と、MPL-2.0 のものの入手先
4. `presetShapeDefinitions.xml` の出どころ（ECMA-376 / Apache POI 経由）
5. Microsoft Edge WebView2 の再配布条件に沿った表記

## 5. 依存を足すときの決まり

- 新しいライブラリを入れたら `python3 tools/licenses.py` を走らせ、`docs/third-party-list.md` を更新する
- GPL / AGPL / SSPL のものは入れない。どうしても必要なら、その前に影響を書き出して相談する
- MPL-2.0 のものはフォークしない（直したくなったら、上流に出すか、別の手を考える）
