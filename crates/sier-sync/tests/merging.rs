//! 同時に編集された 2 つの `.sier` を突き合わせる。

use std::path::{Path, PathBuf};

use sier_ooxml::Package;
use sier_ooxml::edit::{CellEdit, EditValue, apply_edits};
use sier_ooxml::structure::{StructuralEdit, apply_structural};
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Workbook, Worksheet};
use sier_store::Store;
use sier_sync::merge::{self, Resolution};

const SHEET: &str = "画面一覧";

fn sample() -> Package {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/diff-before.xlsx"
    );
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn text(sheet: &str, row: u32, col: u32, value: &str) -> CellEdit {
    CellEdit {
        sheet: sheet.to_owned(),
        row,
        col,
        value: EditValue::Text(value.to_owned()),
    }
}

/// 同じ元ファイルから、2 人が別々に持っている状態を作る。
fn two_copies(dir: &Path) -> (PathBuf, PathBuf) {
    let ours = dir.join("設計書.sier");
    let mut store = Store::create(&ours).unwrap();
    store.commit(&sample(), "山田", "初版").unwrap();
    drop(store);

    // 同期サービスが作る競合コピーと同じ状況（同じ履歴を持つ複製）
    let theirs = dir.join("設計書 (PC2 の競合コピー).sier");
    std::fs::copy(&ours, &theirs).unwrap();
    (ours, theirs)
}

fn edit_and_save(path: &Path, author: &str, message: &str, edits: &[CellEdit]) {
    let mut store = Store::open(path).unwrap();
    let head = store.head().unwrap().unwrap();
    let mut package = store.package(head.id).unwrap();
    apply_edits(&mut package, edits).unwrap();
    store.commit(&package, author, message).unwrap();
}

fn value_at(store: &Store, revision: i64, row: u32, col: u32) -> Option<Value> {
    let package = store.package(revision).unwrap();
    let workbook = Workbook::read(&package).unwrap();
    let sheet_ref = workbook.sheets.iter().find(|s| s.name == SHEET).unwrap();
    let sheet = Worksheet::read(&package, sheet_ref, &workbook.shared_strings).unwrap();
    sheet
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .and_then(|c| c.value.clone())
}

#[test]
fn independent_edits_merge_without_asking() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());
    edit_and_save(
        &ours,
        "山田",
        "備考を更新",
        &[text(SHEET, 3, 5, "認証は SSO（更新）")],
    );
    edit_and_save(
        &theirs,
        "佐藤",
        "画面名を更新",
        &[text(SHEET, 4, 1, "検索画面（一覧）")],
    );

    let mut our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();

    assert_eq!(plan.base, Some(1), "共通の祖先は初版");
    assert!(plan.is_clean(), "衝突しないはず: {:?}", plan.conflicts);
    assert_eq!(plan.automatic.len(), 1);
    assert_eq!(plan.automatic[0].value.as_deref(), Some("検索画面（一覧）"));

    let merged = merge::apply(&mut our_store, &plan, &[], "競合コピーを取り込み", "山田").unwrap();
    // 両方の変更が入っている
    assert_eq!(
        value_at(&our_store, merged.id, 3, 5),
        Some(Value::Text("認証は SSO（更新）".into()))
    );
    assert_eq!(
        value_at(&our_store, merged.id, 4, 1),
        Some(Value::Text("検索画面（一覧）".into()))
    );

    // 監査用の記録が残る
    let events = our_store.events().unwrap();
    assert_eq!(events[0].kind, "merge");
    assert!(events[0].detail.contains("自動 1 セル"));
}

#[test]
fn same_cell_edited_differently_is_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());
    edit_and_save(
        &ours,
        "山田",
        "私の変更",
        &[text(SHEET, 3, 1, "ログイン画面（山田）")],
    );
    edit_and_save(
        &theirs,
        "佐藤",
        "相手の変更",
        &[text(SHEET, 3, 1, "ログイン画面（佐藤）")],
    );

    let mut our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();

    assert!(!plan.is_clean());
    assert_eq!(plan.conflicts.len(), 1);
    let conflict = &plan.conflicts[0];
    assert_eq!(conflict.base.as_deref(), Some("ログイン画面"));
    assert_eq!(conflict.ours.as_deref(), Some("ログイン画面（山田）"));
    assert_eq!(conflict.theirs.as_deref(), Some("ログイン画面（佐藤）"));

    // 相手を採ると、相手の値になる
    let merged = merge::apply(
        &mut our_store,
        &plan,
        &[Resolution::Theirs],
        "相手の変更を採用",
        "山田",
    )
    .unwrap();
    assert_eq!(
        value_at(&our_store, merged.id, 3, 1),
        Some(Value::Text("ログイン画面（佐藤）".into()))
    );
}

#[test]
fn keeping_our_side_leaves_the_cell_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());
    edit_and_save(
        &ours,
        "山田",
        "私の変更",
        &[text(SHEET, 3, 1, "ログイン画面（山田）")],
    );
    edit_and_save(
        &theirs,
        "佐藤",
        "相手の変更",
        &[text(SHEET, 3, 1, "ログイン画面（佐藤）")],
    );

    let mut our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();
    let merged = merge::apply(
        &mut our_store,
        &plan,
        &[Resolution::Ours],
        "自分の変更を採用",
        "山田",
    )
    .unwrap();
    assert_eq!(
        value_at(&our_store, merged.id, 3, 1),
        Some(Value::Text("ログイン画面（山田）".into()))
    );
}

#[test]
fn several_changes_are_listed_once_each() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());
    edit_and_save(
        &ours,
        "山田",
        "私の変更",
        &[text(SHEET, 3, 1, "ログイン画面（山田）")],
    );
    edit_and_save(
        &theirs,
        "佐藤",
        "相手の変更",
        &[
            text(SHEET, 3, 1, "ログイン画面（佐藤）"),
            text(SHEET, 4, 5, "備考を追記"),
        ],
    );

    let our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();
    assert_eq!(plan.conflicts.len(), 1, "同じセルが 2 回出ている");
    assert_eq!(plan.automatic.len(), 1, "同じセルが 2 回出ている");
}

/// 相手が行を挿入し、自分は別の行を直した場合。
#[test]
fn a_row_inserted_by_the_other_side_is_brought_over() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());

    // 自分: 既存の行の備考を直す
    edit_and_save(
        &ours,
        "山田",
        "備考を直した",
        &[text(SHEET, 3, 5, "認証は SSO（更新）")],
    );

    // 相手: 5 行目に行を挿入して、内容を入れる
    {
        let mut store = Store::open(&theirs).unwrap();
        let head = store.head().unwrap().unwrap();
        let mut package = store.package(head.id).unwrap();
        apply_structural(&mut package, &[StructuralEdit::insert_rows(SHEET, 5, 1)]).unwrap();
        apply_edits(
            &mut package,
            &[
                text(SHEET, 5, 0, "SC-010"),
                text(SHEET, 5, 1, "追加された画面"),
            ],
        )
        .unwrap();
        store.commit(&package, "佐藤", "画面を 1 つ追加").unwrap();
    }

    let mut our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();

    assert_eq!(plan.structural.len(), 1, "行の挿入を見つけていない");
    assert!(plan.is_clean(), "衝突しないはず: {:?}", plan.conflicts);

    let merged = merge::apply(&mut our_store, &plan, &[], "取り込み", "山田").unwrap();
    // 相手が足した行が入り、自分の変更も残っている
    assert_eq!(
        value_at(&our_store, merged.id, 5, 1),
        Some(Value::Text("追加された画面".into()))
    );
    assert_eq!(
        value_at(&our_store, merged.id, 3, 5),
        Some(Value::Text("認証は SSO（更新）".into()))
    );
    // 挿入で 1 行ずつ下がる（もとは 5 行目が SC-003、6 行目が SC-004）
    assert_eq!(
        value_at(&our_store, merged.id, 6, 0),
        Some(Value::Text("SC-003".into()))
    );
    assert_eq!(
        value_at(&our_store, merged.id, 7, 0),
        Some(Value::Text("SC-004".into()))
    );
}

/// 両方が離れた場所に行を入れた場合は、どちらの行も取り込む。
#[test]
fn rows_inserted_by_both_sides_are_brought_over() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());

    for (path, author, at, label) in [
        (&ours, "山田", 5, "自分が足した行"),
        (&theirs, "佐藤", 8, "相手が足した行"),
    ] {
        let mut store = Store::open(path).unwrap();
        let head = store.head().unwrap().unwrap();
        let mut package = store.package(head.id).unwrap();
        apply_structural(&mut package, &[StructuralEdit::insert_rows(SHEET, at, 1)]).unwrap();
        apply_edits(&mut package, &[text(SHEET, at, 0, label)]).unwrap();
        store.commit(&package, author, "行を追加").unwrap();
    }

    let mut our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();

    assert_eq!(
        plan.structural.len(),
        1,
        "相手の行の挿入が取り込まれていない"
    );
    assert!(plan.is_clean(), "衝突しないはず: {:?}", plan.conflicts);

    let merged = merge::apply(&mut our_store, &plan, &[], "取り込み", "山田").unwrap();
    // 自分の行はそのまま、相手の行は自分の挿入のぶん 1 行下がって入る
    assert_eq!(
        value_at(&our_store, merged.id, 5, 0),
        Some(Value::Text("自分が足した行".into()))
    );
    assert_eq!(
        value_at(&our_store, merged.id, 9, 0),
        Some(Value::Text("相手が足した行".into()))
    );
}

/// 同じあたりの行を両方が増減した場合は、取り込んだうえで注意書きを出す。
#[test]
fn rows_changed_at_the_same_place_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());

    // 自分は 5 行目を、相手は 5〜6 行目を消す（重なっている）
    for (path, author, count) in [(&ours, "山田", 1), (&theirs, "佐藤", 2)] {
        let mut store = Store::open(path).unwrap();
        let head = store.head().unwrap().unwrap();
        let mut package = store.package(head.id).unwrap();
        apply_structural(
            &mut package,
            &[StructuralEdit::delete_rows(SHEET, 5, count)],
        )
        .unwrap();
        store.commit(&package, author, "行を消した").unwrap();
    }

    let our_store = Store::open(&ours).unwrap();
    let their_store = Store::open(&theirs).unwrap();
    let plan = merge::plan(&our_store, &their_store).unwrap();

    // 自分が消した 1 行は数に入れず、残りの 1 行だけを消す
    assert_eq!(plan.structural.len(), 1, "{:?}", plan.structural);
    assert!(
        plan.notes.iter().any(|n| n.contains("近いところの行")),
        "注意書きが無い: {:?}",
        plan.notes
    );
}

#[test]
fn merging_a_copy_found_in_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = two_copies(dir.path());
    edit_and_save(
        &theirs,
        "佐藤",
        "相手の変更",
        &[text(SHEET, 4, 1, "検索画面（一覧）")],
    );

    // 競合コピーはフォルダの中から名前で見つけられる
    let found = sier_sync::find_for(&ours).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, theirs);
    assert!(found[0].explicit, "名前に「競合コピー」と書いてある");
}
