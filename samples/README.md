# samples — 互換回帰セット v0

`cargo test -p sier-ooxml` は、このフォルダ以下のすべての `.xlsx` / `.xlsm` について
「読み込み → 何も変更せずに書き出し → 全パーツの中身と順序が一致するか」を検証する。

| 置き場所 | 用途 | git |
|----------|------|-----|
| `samples/` 直下・任意のサブフォルダ | 公開してよいファイル（自作のテスト用ブックなど） | コミットされる |
| `samples/private/` | 実案件の仕様書など機密の可能性があるファイル | **コミットされない**（`.gitignore` 済み） |

Excel で開いて壊れていないかを目視確認したいときは:

```sh
cargo run -p sier-ooxml --example roundtrip -- samples/private/基本設計書.xlsx test-output/基本設計書.xlsx
```
