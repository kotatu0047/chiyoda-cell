//! 図形入りのサンプル xlsx（`samples/shapes-demo.xlsx`）を作る。
//!
//! 手元に Excel が無いため、図形部分の XML は Excel が出力する形式に合わせて手書きしている。
//! 方眼紙（列 24px・行 20px）の上に、SIer の構成図でよく使う図形を並べる。
//!
//! ```text
//! cargo run -p sier-ooxml --example make_shapes_sample
//! ```

use std::fmt::Write as _;

use rust_xlsxwriter::{Format, FormatAlign, Workbook};
use sier_ooxml::Package;

const COL_PX: u32 = 24;
const ROW_PX: u32 = 20;
const COLS: u16 = 46;
const ROWS: u32 = 26;
const EMU: i64 = 9525;

/// 32x32 のサーバアイコン（PNG）
const ICON_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfc, 0x18, 0xed,
    0xa3, 0x00, 0x00, 0x00, 0x4a, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8, 0x4f, 0x63, 0xc0,
    0x40, 0x3f, 0x0b, 0xe4, 0x2d, 0x52, 0xa8, 0x88, 0xb0, 0x5b, 0x70, 0xed, 0xce, 0x53, 0xaa, 0xa0,
    0x51, 0x0b, 0x06, 0xbd, 0x05, 0x2e, 0x21, 0x59, 0x24, 0x21, 0x88, 0xae, 0x82, 0xb5, 0xee, 0x40,
    0x34, 0x38, 0x2c, 0x18, 0x8d, 0xe4, 0x51, 0x0b, 0x46, 0xf3, 0xc1, 0x68, 0x24, 0x8f, 0x5a, 0x30,
    0x9a, 0x0f, 0x46, 0x23, 0x99, 0x80, 0x05, 0xb4, 0x6d, 0x3a, 0x0e, 0xd5, 0xd6, 0x35, 0x00, 0x83,
    0x44, 0x6a, 0xd4, 0x78, 0xa1, 0x41, 0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

/// Excel の既定の図形スタイル（テーマの青、白文字）
const DEFAULT_STYLE: &str = r#"<xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style>"#;

/// Excel の既定のコネクタスタイル
const CONNECTOR_STYLE: &str = r#"<xdr:style><a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="0"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef></xdr:style>"#;

/// ピクセル単位の矩形
#[derive(Clone, Copy)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

const fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect { x, y, w, h }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = grid_workbook()?;
    let mut package = Package::from_bytes(base)?;

    let mut drawing = Drawing::default();
    drawing.shapes();

    package.set_part("xl/drawings/drawing1.xml", drawing.xml().into_bytes());
    package.set_part(
        "xl/drawings/_rels/drawing1.xml.rels",
        rels(&[(
            "rId1",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image",
            "../media/image1.png",
        )])
        .into_bytes(),
    );
    package.set_part("xl/media/image1.png", ICON_PNG.to_vec());

    // シートから図形パーツへの参照
    assert!(!package.contains("xl/worksheets/_rels/sheet1.xml.rels"));
    package.set_part(
        "xl/worksheets/_rels/sheet1.xml.rels",
        rels(&[(
            "rId1",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing",
            "../drawings/drawing1.xml",
        )])
        .into_bytes(),
    );
    let sheet = String::from_utf8(package.read_part("xl/worksheets/sheet1.xml")?)?;
    let sheet = sheet.replace(
        "</worksheet>",
        r#"<drawing xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></worksheet>"#,
    );
    package.set_part("xl/worksheets/sheet1.xml", sheet.into_bytes());

    let mut types = String::from_utf8(package.read_part("[Content_Types].xml")?)?;
    if !types.contains(r#"Extension="png""#) {
        types = types.replace(
            "<Default ",
            r#"<Default Extension="png" ContentType="image/png"/><Default "#,
        );
    }
    types = types.replace(
        "</Types>",
        r#"<Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/></Types>"#,
    );
    package.set_part("[Content_Types].xml", types.into_bytes());

    let out = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/shapes-demo.xlsx"
    );
    std::fs::write(out, package.to_bytes()?)?;
    println!(
        "書き出しました: samples/shapes-demo.xlsx（図形 {} 個）",
        drawing.count
    );
    Ok(())
}

/// 方眼紙のシート（列 24px・行 20px）に、タイトルと少しの文字を入れる。
fn grid_workbook() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("構成図")?;
    for col in 0..COLS {
        sheet.set_column_width_pixels(col, COL_PX)?;
    }
    for row in 0..ROWS {
        sheet.set_row_height_pixels(row, ROW_PX)?;
    }
    let title = Format::new()
        .set_bold()
        .set_font_size(14)
        .set_align(FormatAlign::VerticalCenter);
    sheet.merge_range(0, 0, 1, 20, "システム構成図（サンプル）", &title)?;
    sheet.write_string(0, 38, "作成者")?;
    sheet.write_string(0, 41, "山田")?;
    sheet.write_string(1, 38, "版数")?;
    sheet.write_number(1, 41, 1.2)?;
    workbook.save_to_buffer()
}

fn rels(items: &[(&str, &str, &str)]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, rel_type, target) in items {
        let _ = write!(
            xml,
            r#"<Relationship Id="{id}" Type="{rel_type}" Target="{target}"/>"#
        );
    }
    xml.push_str("</Relationships>");
    xml
}

#[derive(Default)]
struct Drawing {
    body: String,
    count: u32,
}

impl Drawing {
    fn shapes(&mut self) {
        // 1 段目: インターネット → Web ⇄ AP → DB
        self.shape(
            rect(40, 70, 150, 90),
            "cloud",
            "",
            DEFAULT_STYLE,
            &text_ctr("インターネット", "", None),
        );
        self.shape(
            rect(300, 80, 130, 60),
            "rect",
            "",
            DEFAULT_STYLE,
            &text_ctr("Webサーバ", "", None),
        );
        self.shape(
            rect(520, 80, 130, 60),
            "roundRect",
            r#"<a:solidFill><a:srgbClr val="E2EFDA"/></a:solidFill><a:ln w="19050"><a:solidFill><a:srgbClr val="70AD47"/></a:solidFill></a:ln>"#,
            DEFAULT_STYLE,
            &text_ctr("APサーバ", r#" b="1""#, Some(r#"<a:srgbClr val="000000"/>"#)),
        );
        self.shape(
            rect(730, 70, 90, 90),
            "can",
            r#"<a:solidFill><a:schemeClr val="accent4"><a:lumMod val="60000"/><a:lumOff val="40000"/></a:schemeClr></a:solidFill>"#,
            DEFAULT_STYLE,
            &text_ctr("DB", r#" b="1""#, Some(r#"<a:schemeClr val="tx1"/>"#)),
        );
        self.connector(
            (190, 115),
            (300, 110),
            "straightConnector1",
            "",
            false,
            true,
        );
        self.connector((430, 110), (520, 110), "straightConnector1", "", true, true);
        self.connector(
            (650, 110),
            (730, 115),
            "straightConnector1",
            "",
            false,
            true,
        );

        // 2 段目: バッチ・監視
        self.shape(
            rect(520, 230, 130, 60),
            "rect",
            "",
            DEFAULT_STYLE,
            &text_ctr("バッチサーバ", "", None),
        );
        self.shape(
            rect(730, 300, 120, 50),
            "rect",
            r#"<a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:ln w="12700"><a:solidFill><a:srgbClr val="7F7F7F"/></a:solidFill><a:prstDash val="dash"/></a:ln>"#,
            DEFAULT_STYLE,
            &text_ctr("監視サーバ", "", Some(r#"<a:srgbClr val="404040"/>"#)),
        );
        // バッチ（左）から Web（下）へ、L 字のコネクタ（左右・上下反転）
        self.connector((520, 260), (365, 140), "bentConnector2", "", false, true);
        // バッチ（右）から監視（左）へ、コの字の破線コネクタ
        self.connector(
            (650, 260),
            (730, 325),
            "bentConnector3",
            r#"<a:prstDash val="dash"/>"#,
            false,
            true,
        );

        // 吹き出し（しっぽは AP サーバを指す）
        let callout = rect(250, 330, 210, 70);
        let tip = (560.0, 145.0);
        let adj1 = ((tip.0 - (callout.x as f64 + callout.w as f64 / 2.0)) / callout.w as f64
            * 100_000.0)
            .round();
        let adj2 = ((tip.1 - (callout.y as f64 + callout.h as f64 / 2.0)) / callout.h as f64
            * 100_000.0)
            .round();
        self.shape_with_geom(
            callout,
            &format!(
                r#"<a:prstGeom prst="wedgeRoundRectCallout"><a:avLst><a:gd name="adj1" fmla="val {adj1}"/><a:gd name="adj2" fmla="val {adj2}"/><a:gd name="adj3" fmla="val 16667"/></a:avLst></a:prstGeom><a:solidFill><a:srgbClr val="FFF2CC"/></a:solidFill><a:ln w="12700"><a:solidFill><a:srgbClr val="BF9000"/></a:solidFill></a:ln>"#
            ),
            "",
            DEFAULT_STYLE,
            r#"<xdr:txBody><a:bodyPr rtlCol="0" anchor="t"/><a:lstStyle/><a:p><a:r><a:rPr lang="ja-JP" sz="1000" b="1"><a:solidFill><a:srgbClr val="7F6000"/></a:solidFill></a:rPr><a:t>ここに注意：</a:t></a:r></a:p><a:p><a:r><a:rPr lang="ja-JP" sz="1000"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:rPr><a:t>AP サーバのタイムアウトは 30 秒。長い文章は図形の幅で折り返されます。</a:t></a:r></a:p></xdr:txBody>"#,
        );

        // フローチャートの判断・回転した楕円・反転した矢印
        self.shape(
            rect(40, 240, 130, 80),
            "flowChartDecision",
            r#"<a:solidFill><a:schemeClr val="accent6"/></a:solidFill>"#,
            DEFAULT_STYLE,
            &text_ctr("判定", "", None),
        );
        self.shape_with_geom(
            rect(50, 370, 120, 60),
            r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent2"/></a:solidFill>"#,
            r#" rot="1800000""#,
            DEFAULT_STYLE,
            &text_ctr("回転 30°", "", None),
        );
        self.shape_with_geom(
            rect(880, 90, 100, 50),
            r#"<a:prstGeom prst="rightArrow"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent5"/></a:solidFill>"#,
            r#" flipH="1""#,
            DEFAULT_STYLE,
            &text_ctr("戻り", "", None),
        );

        // ユーザー定義形状（五角形のフリーフォーム、パス座標は 0〜1000）
        self.shape_with_geom(
            rect(320, 430, 90, 60),
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="1000" h="1000"><a:moveTo><a:pt x="500" y="0"/></a:moveTo><a:lnTo><a:pt x="1000" y="380"/></a:lnTo><a:lnTo><a:pt x="800" y="1000"/></a:lnTo><a:lnTo><a:pt x="200" y="1000"/></a:lnTo><a:lnTo><a:pt x="0" y="380"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom><a:solidFill><a:srgbClr val="D9D2E9"/></a:solidFill><a:ln w="9525"><a:solidFill><a:srgbClr val="674EA7"/></a:solidFill></a:ln>"#,
            "",
            DEFAULT_STYLE,
            "",
        );

        // テキストボックス（塗りなし・線なし）
        self.shape_with_geom(
            rect(40, 460, 260, 30),
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="9525" cmpd="sng"><a:noFill/></a:ln>"#,
            "",
            "",
            r#"<xdr:txBody><a:bodyPr vertOverflow="clip" horzOverflow="clip" wrap="square" rtlCol="0" anchor="t"/><a:lstStyle/><a:p><a:r><a:rPr lang="ja-JP" sz="900"><a:solidFill><a:srgbClr val="7F7F7F"/></a:solidFill></a:rPr><a:t>※本図はサンプルです（手書きの DrawingML）</a:t></a:r></a:p></xdr:txBody>"#,
        );

        self.group(rect(880, 200, 140, 140));
        self.picture(rect(1030, 90, 48, 48));
    }

    fn anchor(&mut self, r: Rect, object: &str) {
        let (fc, fco) = (r.x / COL_PX, (r.x % COL_PX) as i64 * EMU);
        let (fr, fro) = (r.y / ROW_PX, (r.y % ROW_PX) as i64 * EMU);
        let (tc, tco) = ((r.x + r.w) / COL_PX, ((r.x + r.w) % COL_PX) as i64 * EMU);
        let (tr, tro) = ((r.y + r.h) / ROW_PX, ((r.y + r.h) % ROW_PX) as i64 * EMU);
        let _ = write!(
            self.body,
            "<xdr:twoCellAnchor><xdr:from><xdr:col>{fc}</xdr:col><xdr:colOff>{fco}</xdr:colOff><xdr:row>{fr}</xdr:row><xdr:rowOff>{fro}</xdr:rowOff></xdr:from><xdr:to><xdr:col>{tc}</xdr:col><xdr:colOff>{tco}</xdr:colOff><xdr:row>{tr}</xdr:row><xdr:rowOff>{tro}</xdr:rowOff></xdr:to>{object}<xdr:clientData/></xdr:twoCellAnchor>"
        );
    }

    fn next_id(&mut self) -> u32 {
        self.count += 1;
        self.count + 1
    }

    fn shape(&mut self, r: Rect, prst: &str, sp_extra: &str, style: &str, text: &str) {
        let geom = format!(r#"<a:prstGeom prst="{prst}"><a:avLst/></a:prstGeom>{sp_extra}"#);
        self.shape_with_geom(r, &geom, "", style, text);
    }

    fn shape_with_geom(&mut self, r: Rect, geom: &str, xfrm_attrs: &str, style: &str, text: &str) {
        let id = self.next_id();
        let xml = format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="図形 {id}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{xfrm}{geom}</xdr:spPr>{style}{text}</xdr:sp>"#,
            xfrm = xfrm(r, xfrm_attrs),
        );
        self.anchor(r, &xml);
    }

    /// `from` から `to` へのコネクタ。向きは反転で表す（Excel と同じ）。
    fn connector(
        &mut self,
        from: (u32, u32),
        to: (u32, u32),
        prst: &str,
        ln_extra: &str,
        head: bool,
        tail: bool,
    ) {
        let id = self.next_id();
        let r = rect(
            from.0.min(to.0),
            from.1.min(to.1),
            from.0.abs_diff(to.0),
            from.1.abs_diff(to.1),
        );
        let mut attrs = String::new();
        if to.0 < from.0 {
            attrs.push_str(r#" flipH="1""#);
        }
        if to.1 < from.1 {
            attrs.push_str(r#" flipV="1""#);
        }
        let head = if head {
            r#"<a:headEnd type="triangle"/>"#
        } else {
            ""
        };
        let tail = if tail {
            r#"<a:tailEnd type="triangle"/>"#
        } else {
            ""
        };
        let xml = format!(
            r#"<xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="{id}" name="コネクタ {id}"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{xfrm}<a:prstGeom prst="{prst}"><a:avLst/></a:prstGeom><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill>{ln_extra}{head}{tail}</a:ln></xdr:spPr>{CONNECTOR_STYLE}</xdr:cxnSp>"#,
            xfrm = xfrm(r, &attrs),
        );
        self.anchor(r, &xml);
    }

    /// ラック（枠）とサーバ 2 台のグループ。子の座標系はグループの 2 倍の大きさ。
    fn group(&mut self, r: Rect) {
        let id = self.next_id();
        let scale = 2;
        let child =
            |x: u32, y: u32, w: u32, h: u32| rect(x * scale, y * scale, w * scale, h * scale);
        let mut children = String::new();
        for (i, (c, fill, text)) in [
            (child(0, 0, 140, 140), "<a:noFill/>", "ラック"),
            (
                child(15, 35, 110, 40),
                r#"<a:solidFill><a:srgbClr val="DEEBF7"/></a:solidFill>"#,
                "SV1",
            ),
            (
                child(15, 85, 110, 40),
                r#"<a:solidFill><a:srgbClr val="DEEBF7"/></a:solidFill>"#,
                "SV2",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let anchor = if i == 0 { "t" } else { "ctr" };
            let _ = write!(
                children,
                r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{cid}" name="{text}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{xfrm}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}<a:ln w="12700"><a:solidFill><a:srgbClr val="404040"/></a:solidFill></a:ln></xdr:spPr><xdr:txBody><a:bodyPr anchor="{anchor}"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="ja-JP" sz="1000"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:rPr><a:t>{text}</a:t></a:r></a:p></xdr:txBody></xdr:sp>"#,
                cid = id * 10 + i as u32,
                xfrm = xfrm(c, ""),
            );
        }
        let xml = format!(
            r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="{id}" name="グループ {id}"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/><a:chOff x="0" y="0"/><a:chExt cx="{cw}" cy="{ch}"/></a:xfrm></xdr:grpSpPr>{children}</xdr:grpSp>"#,
            x = r.x as i64 * EMU,
            y = r.y as i64 * EMU,
            w = r.w as i64 * EMU,
            h = r.h as i64 * EMU,
            cw = (r.w * scale) as i64 * EMU,
            ch = (r.h * scale) as i64 * EMU,
        );
        self.anchor(r, &xml);
    }

    fn picture(&mut self, r: Rect) {
        let id = self.next_id();
        let xml = format!(
            r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="図 {id}"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{xfrm}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#,
            xfrm = xfrm(r, ""),
        );
        self.anchor(r, &xml);
    }

    fn xml(&self) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{}</xdr:wsDr>"#,
            self.body
        )
    }
}

fn xfrm(r: Rect, attrs: &str) -> String {
    format!(
        r#"<a:xfrm{attrs}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
        r.x as i64 * EMU,
        r.y as i64 * EMU,
        r.w as i64 * EMU,
        r.h as i64 * EMU
    )
}

/// 中央揃え・上下中央の 1 行テキスト。`attrs` は `a:rPr` に足す属性、`color` は文字色の要素。
fn text_ctr(text: &str, attrs: &str, color: Option<&str>) -> String {
    let rpr = match color {
        Some(c) => format!(
            r#"<a:rPr lang="ja-JP" sz="1100"{attrs}><a:solidFill>{c}</a:solidFill></a:rPr>"#
        ),
        None => format!(r#"<a:rPr lang="ja-JP" sz="1100"{attrs}/>"#),
    };
    format!(
        r#"<xdr:txBody><a:bodyPr vertOverflow="clip" horzOverflow="clip" rtlCol="0" anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r>{rpr}<a:t>{text}</a:t></a:r></a:p></xdr:txBody>"#
    )
}
