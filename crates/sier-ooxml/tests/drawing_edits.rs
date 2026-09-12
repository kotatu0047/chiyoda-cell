//! 図形の編集（移動・文字・削除・追加）。

use sier_ooxml::drawing::{Anchor, Object};
use sier_ooxml::drawing_edit::{
    AnchorInput, CellPointInput, DrawingEdit, NewShape, apply_drawing_edits,
};
use sier_ooxml::{Drawing, Package};

fn sample(name: &str) -> Package {
    let path = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn round_trip(package: &Package) -> Package {
    Package::from_bytes(package.to_bytes().unwrap()).unwrap()
}

fn drawing(package: &Package) -> Drawing {
    Drawing::read(package, "xl/drawings/drawing1.xml").unwrap()
}

/// 文字が入っている最初の図形（と、その ID）。
fn first_shape_with_text(drawing: &Drawing) -> (u32, String) {
    for object in &drawing.objects {
        if let Object::Shape(shape) = &object.object
            && let Some(body) = &shape.text
            && let Some(run) = body.paragraphs.first().and_then(|p| p.runs.first())
        {
            return (shape.id, run.text.clone());
        }
    }
    panic!("文字のある図形が無い");
}

fn anchor(col: u32, row: u32, width: f64, height: f64) -> AnchorInput {
    AnchorInput {
        from: CellPointInput {
            col,
            col_offset: 0.0,
            row,
            row_offset: 0.0,
        },
        to: CellPointInput {
            col: col + 5,
            col_offset: 0.0,
            row: row + 3,
            row_offset: 0.0,
        },
        width,
        height,
    }
}

#[test]
fn moving_a_shape() {
    let mut package = sample("shapes-demo");
    let (id, _) = first_shape_with_text(&drawing(&package));

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::Move {
            sheet: "構成図".into(),
            id,
            anchor: anchor(20, 30, 120.0, 60.0),
        }],
    )
    .unwrap();

    let after = drawing(&round_trip(&package));
    let moved = after
        .objects
        .iter()
        .find(|o| matches!(&o.object, Object::Shape(s) if s.id == id))
        .unwrap();
    let Anchor::TwoCell { from, to } = moved.anchor else {
        panic!("セル基準の配置のはず");
    };
    assert_eq!((from.col, from.row), (20, 30));
    assert_eq!((to.col, to.row), (25, 33));

    let Object::Shape(shape) = &moved.object else {
        unreachable!()
    };
    // 大きさ（xfrm）も合わせて書き換わる
    assert_eq!(shape.transform.unwrap().ext, (120 * 9525, 60 * 9525));
}

#[test]
fn changing_the_text_of_a_shape() {
    let mut package = sample("shapes-demo");
    let (id, before) = first_shape_with_text(&drawing(&package));
    assert_ne!(before, "書き換えた文字");

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::SetText {
            sheet: "構成図".into(),
            id,
            text: "書き換えた文字\n2 行目".into(),
        }],
    )
    .unwrap();

    let after = drawing(&round_trip(&package));
    let Object::Shape(shape) = &after
        .objects
        .iter()
        .find(|o| matches!(&o.object, Object::Shape(s) if s.id == id))
        .unwrap()
        .object
    else {
        unreachable!()
    };
    let body = shape.text.as_ref().unwrap();
    assert_eq!(body.paragraphs.len(), 2);
    assert_eq!(body.paragraphs[0].runs[0].text, "書き換えた文字");
    assert_eq!(body.paragraphs[1].runs[0].text, "2 行目");
}

#[test]
fn changing_the_colours_of_a_shape() {
    use sier_ooxml::drawing::Fill;

    let mut package = sample("shapes-demo");
    let (id, _) = first_shape_with_text(&drawing(&package));

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::SetStyle {
            sheet: "構成図".into(),
            id,
            fill: Some("#ffd966".into()),
            line: Some("#c00000".into()),
            line_width: Some(3.0),
        }],
    )
    .unwrap();

    let after = drawing(&round_trip(&package));
    let Object::Shape(shape) = &after
        .objects
        .iter()
        .find(|o| matches!(&o.object, Object::Shape(s) if s.id == id))
        .unwrap()
        .object
    else {
        unreachable!()
    };
    let theme = sier_ooxml::Theme::office();
    let Some(Fill::Solid(fill)) = &shape.fill else {
        panic!("塗りが付いていない: {:?}", shape.fill)
    };
    assert_eq!(fill.resolve(&theme, None).hex(), "#ffd966");
    let Some(Fill::Solid(line)) = &shape.line.fill else {
        panic!("線の色が付いていない")
    };
    assert_eq!(line.resolve(&theme, None).hex(), "#c00000");
    assert_eq!(shape.line.width, Some(3 * 9525));
}

#[test]
fn line_settings_other_than_colour_are_kept() {
    let mut package = sample("shapes-demo");
    // 破線のコネクタ（矢印つき）を探す
    let source = drawing(&package);
    let (id, _) = source
        .objects
        .iter()
        .filter_map(|o| match &o.object {
            Object::Shape(s) if s.line.dash.is_some() && s.line.tail.is_some() => {
                Some((s.id, s.line.tail.clone()))
            }
            _ => None,
        })
        .next()
        .expect("破線で矢印つきの図形が無い");

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::SetStyle {
            sheet: "構成図".into(),
            id,
            fill: None,
            line: Some("#0070c0".into()),
            line_width: None,
        }],
    )
    .unwrap();

    let after = drawing(&round_trip(&package));
    let Object::Shape(shape) = &after
        .objects
        .iter()
        .find(|o| matches!(&o.object, Object::Shape(s) if s.id == id))
        .unwrap()
        .object
    else {
        unreachable!()
    };
    assert_eq!(shape.line.dash.as_deref(), Some("dash"), "破線が消えている");
    assert!(shape.line.tail.is_some(), "矢印が消えている");
}

#[test]
fn deleting_a_shape() {
    let mut package = sample("shapes-demo");
    let before = drawing(&package);
    let (id, _) = first_shape_with_text(&before);

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::Delete {
            sheet: "構成図".into(),
            id,
        }],
    )
    .unwrap();

    let after = drawing(&round_trip(&package));
    assert_eq!(after.objects.len(), before.objects.len() - 1);
    assert!(
        !after
            .objects
            .iter()
            .any(|o| matches!(&o.object, Object::Shape(s) if s.id == id))
    );
}

#[test]
fn adding_a_shape_to_a_sheet_without_drawings() {
    let mut package = sample("diff-before");
    assert!(!package.contains("xl/drawings/drawing1.xml"));

    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::Insert {
            sheet: "画面一覧".into(),
            shape: NewShape {
                preset: "roundRect".into(),
                text: "新しい図形".into(),
                anchor: anchor(2, 20, 160.0, 60.0),
            },
        }],
    )
    .unwrap();

    let reopened = round_trip(&package);
    // 図形パーツ・関連付け・種類の登録が揃っている
    assert!(reopened.contains("xl/drawings/drawing1.xml"));
    assert!(reopened.contains("xl/worksheets/_rels/sheet1.xml.rels"));
    let types = String::from_utf8(reopened.read_part("[Content_Types].xml").unwrap()).unwrap();
    assert!(types.contains("drawing1.xml"));

    let after = drawing(&reopened);
    assert_eq!(after.objects.len(), 1);
    let Object::Shape(shape) = &after.objects[0].object else {
        panic!("図形のはず");
    };
    assert_eq!(
        shape.text.as_ref().unwrap().paragraphs[0].runs[0].text,
        "新しい図形"
    );
}

#[test]
fn other_parts_are_untouched() {
    let original = sample("shapes-demo");
    let mut package = sample("shapes-demo");
    let (id, _) = first_shape_with_text(&drawing(&package));
    apply_drawing_edits(
        &mut package,
        &[DrawingEdit::Move {
            sheet: "構成図".into(),
            id,
            anchor: anchor(3, 3, 100.0, 50.0),
        }],
    )
    .unwrap();

    for name in original.part_names() {
        if name.contains("drawings/drawing1.xml") {
            continue;
        }
        assert_eq!(
            original.read_part(name).unwrap(),
            package.read_part(name).unwrap(),
            "{name} が変わっている"
        );
    }
}
