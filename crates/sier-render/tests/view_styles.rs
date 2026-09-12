//! `samples/styles-demo.xlsx`（`make_styles_sample` で生成）の書式が表示用データに正しく出るか。

use sier_ooxml::Package;
use sier_render::{CellStyle, View, build_view};

fn view() -> View {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/styles-demo.xlsx"
    );
    let package = Package::from_bytes(std::fs::read(path).unwrap()).unwrap();
    build_view(&package).unwrap()
}

fn style_at(view: &View, row: u32, col: u32) -> &CellStyle {
    let cell = view.sheets[0]
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .unwrap_or_else(|| panic!("({row}, {col}) のセルが無い"));
    &view.styles[cell.style as usize]
}

#[test]
fn default_style_is_the_workbook_font() {
    let view = view();
    assert_eq!(view.styles[0].font_name.as_deref(), Some("游ゴシック"));
    assert_eq!(view.sheets[0].default_row_height, 25.0);
    assert_eq!(view.sheets[0].default_column_width, 72.0);
}

#[test]
fn header_row_has_fill_border_and_alignment() {
    let view = view();
    let header = style_at(&view, 2, 0);
    assert!(header.bold);
    assert!(header.fill.is_some());
    assert_eq!(header.border.top.as_ref().unwrap().style, "thin");
    assert_eq!(header.h_align.as_deref(), Some("center"));
}

#[test]
fn empty_cells_with_borders_are_kept() {
    let view = view();
    let cell = view.sheets[0]
        .cells
        .iter()
        .find(|c| c.row == 8 && c.col == 3)
        .expect("罫線だけの空セルが無い");
    assert!(cell.value.is_none());
    assert!(view.styles[cell.style as usize].border.bottom.is_some());
}

#[test]
fn number_formats_and_font_effects() {
    let view = view();
    assert_eq!(
        style_at(&view, 3, 1).number_format.as_deref(),
        Some("yyyy/m/d")
    );
    assert_eq!(
        style_at(&view, 18, 3).number_format.as_deref(),
        Some("#,##0")
    );
    assert!(style_at(&view, 6, 4).strike);
    assert_eq!(style_at(&view, 6, 2).color.as_deref(), Some("#c00000"));
    assert!(style_at(&view, 24, 3).border.diagonal_down.is_some());
    assert_eq!(style_at(&view, 26, 2).rotation, 255);
}
