//! 画面での編集を保存する流れ。

use std::path::{Path, PathBuf};

use sier_app::{CellEdit, CellStyleInput, Changes, EditValue, StructuralEdit, StyleEdit};

/// セルの書き換えだけをまとめる。
fn cells(cells: Vec<CellEdit>) -> Changes {
    Changes {
        cells,
        ..Default::default()
    }
}

fn sample(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples")).join(name)
}

fn edit(sheet: &str, row: u32, col: u32, text: &str) -> CellEdit {
    CellEdit {
        sheet: sheet.to_owned(),
        row,
        col,
        value: EditValue::Text(text.to_owned()),
    }
}

fn text_at(view: &sier_render::View, sheet: &str, row: u32, col: u32) -> Option<String> {
    view.sheets
        .iter()
        .find(|s| s.name == sheet)?
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)?
        .value
        .as_ref()?
        .as_str()
        .map(str::to_owned)
}

fn copy_sample(dir: &Path, name: &str) -> PathBuf {
    let target = dir.join(name);
    std::fs::copy(sample(name), &target).unwrap();
    target
}

#[test]
fn editing_a_sier_adds_a_revision() {
    let dir = tempfile::tempdir().unwrap();
    let sier = dir.path().join("設計書.sier");
    sier_app::save(&sier, &sample("diff-before.xlsx"), "初版").unwrap();

    let result = sier_app::save_edits(
        &sier,
        &cells(vec![edit("画面一覧", 3, 1, "ログイン画面（改訂）")]),
        "画面名を直した",
    )
    .unwrap();
    assert_eq!(result.kind, "sier");
    assert!(result.created);
    assert_eq!(result.edited_cells, 1);

    let opened = sier_app::open(&sier).unwrap();
    assert_eq!(opened.revision, Some(2));
    assert_eq!(
        text_at(&opened.view, "画面一覧", 3, 1).as_deref(),
        Some("ログイン画面（改訂）")
    );
    // 直前の版との差分に、その変更が出る
    let diff = opened.diff.unwrap();
    assert_eq!(diff.summary.changed_cells, 1);
}

#[test]
fn editing_an_xlsx_writes_the_file_itself() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = copy_sample(dir.path(), "diff-before.xlsx");

    let result = sier_app::save_edits(
        &xlsx,
        &cells(vec![edit("画面一覧", 3, 5, "備考を更新")]),
        "",
    )
    .unwrap();
    assert_eq!(result.kind, "xlsx");
    assert!(result.revision.is_none(), "xlsx には履歴が付かない");

    let opened = sier_app::open(&xlsx).unwrap();
    assert_eq!(
        text_at(&opened.view, "画面一覧", 3, 5).as_deref(),
        Some("備考を更新")
    );
}

#[test]
fn starting_history_keeps_the_current_content_as_the_first_version() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = copy_sample(dir.path(), "diff-before.xlsx");

    let (sier, saved) = sier_app::start_history(&xlsx).unwrap();
    assert_eq!(sier, dir.path().join("diff-before.sier"));
    assert!(saved.created);
    assert_eq!(saved.revision.id, 1);

    // 図形入りのブックでも、中身は保たれている
    let opened = sier_app::open(&sier).unwrap();
    assert_eq!(opened.kind, "sier");
    assert_eq!(
        text_at(&opened.view, "画面一覧", 3, 0).as_deref(),
        Some("SC-001")
    );
}

#[test]
fn editing_keeps_shapes_and_formats() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = copy_sample(dir.path(), "shapes-demo.xlsx");
    let before = sier_app::open(&xlsx).unwrap();

    sier_app::save_edits(&xlsx, &cells(vec![edit("構成図", 0, 41, "佐藤")]), "").unwrap();

    let after = sier_app::open(&xlsx).unwrap();
    assert_eq!(
        text_at(&after.view, "構成図", 0, 41).as_deref(),
        Some("佐藤")
    );
    assert_eq!(
        after.view.sheets[0].images.len(),
        before.view.sheets[0].images.len(),
        "図形が失われている"
    );
    assert_eq!(
        after.view.sheets[0].merges, before.view.sheets[0].merges,
        "結合が失われている"
    );
}

#[test]
fn styles_and_rows_are_saved_together() {
    let dir = tempfile::tempdir().unwrap();
    let sier = dir.path().join("設計書.sier");
    sier_app::save(&sier, &sample("diff-before.xlsx"), "初版").unwrap();

    // 3 行目に 1 行入れて、そこに値と書式を入れる
    let changes = Changes {
        structural: vec![StructuralEdit::insert_rows("画面一覧", 3, 1)],
        cells: vec![edit("画面一覧", 3, 0, "SC-000")],
        styles: vec![StyleEdit {
            sheet: "画面一覧".to_owned(),
            row: 3,
            col: 0,
            style: CellStyleInput {
                bold: true,
                fill: Some("#fff2cc".to_owned()),
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    let result = sier_app::save_edits(&sier, &changes, "画面を 1 つ追加").unwrap();
    assert!(result.created);

    let opened = sier_app::open(&sier).unwrap();
    assert_eq!(
        text_at(&opened.view, "画面一覧", 3, 0).as_deref(),
        Some("SC-000")
    );
    // 元の 3 行目は 1 つ下がる
    assert_eq!(
        text_at(&opened.view, "画面一覧", 4, 0).as_deref(),
        Some("SC-001")
    );
    // 書式も付いている
    let cell = opened.view.sheets[0]
        .cells
        .iter()
        .find(|c| c.row == 3 && c.col == 0)
        .unwrap();
    let style = &opened.view.styles[cell.style as usize];
    assert!(style.bold);
    assert_eq!(style.fill.as_deref(), Some("#fff2cc"));
}

/// 画面から届く JSON の形のまま、シートの操作までまとめて保存できる。
#[test]
fn changes_from_the_screen_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = copy_sample(dir.path(), "diff-before.xlsx");

    let changes: Changes = serde_json::from_str(
        r#"{
            "workbook": [
                { "kind": "addSheet", "name": "新しいシート", "index": 1 },
                { "kind": "renameSheet", "from": "旧仕様", "to": "旧仕様（保存用）" }
            ],
            "structural": [
                { "sheet": "画面一覧", "shift": { "axis": "row", "at": 3, "count": 1, "insert": true } }
            ],
            "sheets": [
                { "kind": "merge", "sheet": "画面一覧", "range": "B2:D2" },
                { "kind": "resize", "sheet": "画面一覧", "axis": "row", "index": 3, "size": 48 },
                { "kind": "resize", "sheet": "画面一覧", "axis": "column", "index": 2, "size": 180 }
            ],
            "cells": [
                { "sheet": "画面一覧", "row": 3, "col": 0, "value": { "type": "text", "value": "SC-000" } }
            ],
            "styles": [],
            "drawings": []
        }"#,
    )
    .unwrap();

    sier_app::save_edits(&xlsx, &changes, "").unwrap();

    let view = sier_app::open(&xlsx).unwrap().view;
    let names: Vec<&str> = view.sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["画面一覧", "新しいシート", "旧仕様（保存用）"]);

    let sheet = &view.sheets[0];
    assert_eq!(sheet.merges, vec![[1, 1, 1, 3]]);
    assert_eq!(sheet.row_heights.get(&3), Some(&48.0));
    assert_eq!(sheet.column_widths.get(&2), Some(&180.0));
    // 挿入した行に、画面で見えている位置のまま値が入る
    assert_eq!(text_at(&view, "画面一覧", 3, 0).as_deref(), Some("SC-000"));
}

/// 非表示・ウィンドウ枠の固定・見出しの色も、画面から届く形のまま保存できる。
#[test]
fn view_settings_from_the_screen_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = copy_sample(dir.path(), "diff-before.xlsx");

    let changes: Changes = serde_json::from_str(
        r##"{
            "workbook": [
                { "kind": "setSheetVisible", "name": "旧仕様", "visible": false }
            ],
            "sheets": [
                { "kind": "hide", "sheet": "画面一覧", "axis": "row", "index": 5, "hidden": true },
                { "kind": "freeze", "sheet": "画面一覧", "rows": 3, "columns": 1 },
                { "kind": "tabColor", "sheet": "画面一覧", "color": "#00b050" }
            ]
        }"##,
    )
    .unwrap();

    sier_app::save_edits(&xlsx, &changes, "").unwrap();

    let view = sier_app::open(&xlsx).unwrap().view;
    let sheet = &view.sheets[0];
    assert_eq!(sheet.freeze, Some([3, 1]));
    assert_eq!(sheet.tab_color.as_deref(), Some("#00b050"));
    // 隠した行は高さ 0 として届く
    assert_eq!(sheet.row_heights.get(&5), Some(&0.0));
    assert!(view.sheets[1].hidden, "シートが隠れていない");
}
