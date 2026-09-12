//! `samples/shapes-demo.xlsx`（`examples/make_shapes_sample.rs` で生成）の図形を読むテスト。

use sier_ooxml::drawing::{Anchor, Fill, Object, VerticalAnchor};
use sier_ooxml::worksheet::CellRange;
use sier_ooxml::{Drawing, Package, Workbook, Worksheet};

fn open() -> (Package, Workbook) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/shapes-demo.xlsx"
    );
    let package = Package::from_bytes(std::fs::read(path).unwrap()).unwrap();
    let workbook = Workbook::read(&package).unwrap();
    (package, workbook)
}

fn shapes_of(objects: &[sier_ooxml::drawing::Anchored]) -> Vec<&sier_ooxml::drawing::Shape> {
    objects
        .iter()
        .filter_map(|a| match &a.object {
            Object::Shape(s) => Some(s.as_ref()),
            _ => None,
        })
        .collect()
}

#[test]
fn sheet_and_drawing_are_resolved() {
    let (package, workbook) = open();
    assert_eq!(workbook.sheets[0].name, "構成図");

    let sheet = Worksheet::read(&package, &workbook.sheets[0], &workbook.shared_strings).unwrap();
    assert_eq!(sheet.drawing.as_deref(), Some("xl/drawings/drawing1.xml"));
    assert!(sheet.merges.contains(&CellRange {
        first_row: 0,
        first_col: 0,
        last_row: 1,
        last_col: 20
    }));
    assert!(sheet.cells.iter().any(|c| c.value
        == Some(sier_ooxml::worksheet::Value::Text(
            "システム構成図（サンプル）".into()
        ))));
}

#[test]
fn shapes_are_read() {
    let (package, _) = open();
    let drawing = Drawing::read(&package, "xl/drawings/drawing1.xml").unwrap();
    assert_eq!(drawing.objects.len(), 19);
    assert!(
        drawing
            .objects
            .iter()
            .all(|o| matches!(o.anchor, Anchor::TwoCell { .. }))
    );

    let shapes = shapes_of(&drawing.objects);
    let connectors = shapes.iter().filter(|s| s.connector).count();
    assert_eq!(connectors, 5);

    let web = shapes
        .iter()
        .find(|s| {
            s.text
                .as_ref()
                .is_some_and(|t| t.paragraphs[0].runs[0].text == "Webサーバ")
        })
        .unwrap();
    assert!(web.fill.is_none(), "既定の図形は塗りをスタイルに任せる");
    assert_eq!(web.style.as_ref().unwrap().fill.idx, 1);
    assert_eq!(web.text.as_ref().unwrap().anchor, VerticalAnchor::Middle);

    let callout = shapes
        .iter()
        .find(|s| matches!(&s.geometry, sier_ooxml::drawing::Geometry::Preset { name, .. } if name == "wedgeRoundRectCallout"))
        .unwrap();
    assert_eq!(callout.text.as_ref().unwrap().paragraphs.len(), 2);
    assert!(matches!(callout.fill, Some(Fill::Solid(_))));

    let ellipse = shapes
        .iter()
        .find(|s| s.transform.is_some_and(|t| t.rotation != 0.0))
        .unwrap();
    assert_eq!(ellipse.transform.unwrap().rotation, 30.0);

    let arrow = shapes
        .iter()
        .find(|s| matches!(&s.geometry, sier_ooxml::drawing::Geometry::Preset { name, .. } if name == "rightArrow"))
        .unwrap();
    assert!(arrow.transform.unwrap().flip_h);
}

#[test]
fn group_and_picture_are_read() {
    let (package, _) = open();
    let drawing = Drawing::read(&package, "xl/drawings/drawing1.xml").unwrap();

    let group = drawing
        .objects
        .iter()
        .find_map(|o| match &o.object {
            Object::Group(g) => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(group.children.len(), 3);
    assert_eq!(group.child_ext.0, group.transform.ext.0 * 2);

    let picture = drawing
        .objects
        .iter()
        .find_map(|o| match &o.object {
            Object::Picture(p) => Some(p),
            _ => None,
        })
        .unwrap();
    assert_eq!(picture.media.as_deref(), Some("xl/media/image1.png"));
    assert!(package.contains("xl/media/image1.png"));
}
