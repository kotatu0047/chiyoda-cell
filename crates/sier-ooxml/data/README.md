# data/

## presetShapeDefinitions.xml

Excel などの Office 図形の「プリセット形状」（187 種類）の定義。ECMA-376（Office Open XML）の
付属資料に含まれるもので、Apache POI のリポジトリにあるコピーを取得した。

- 取得元: https://github.com/apache/poi/blob/trunk/poi/src/main/resources/org/apache/poi/sl/draw/geom/presetShapeDefinitions.xml
- 取得日: 2026-09-12
- 元の出典: ECMA-376 Part 1 付属資料（Ecma International）

**ライセンス:** 同梱してよい、というのが今の結論。Apache POI の `legal/LICENSE` は、ECMA-376 由来の
定義について「ECMA の会則 9.4 により、承認された標準は制限なく誰でも入手できる」と説明しており、
POI 自身もこのファイルをライセンスヘッダ検査（Apache RAT）の除外に入れて、ヘッダなしで配布している。
POI の著作物ではないので、POI の著作権表示は不要。調べた根拠と、販売前に見直す点は
`docs/third-party-licenses.md` の第 3 節にまとめてある。
