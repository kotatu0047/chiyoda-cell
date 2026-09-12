//! 共有フォルダへ送る・受け取る（Explorer メタファ、計画書 §4.1）。

use std::path::{Path, PathBuf};

use sier_app::{CellEdit, Changes, EditValue, ShareResult};

/// セルの書き換えだけをまとめる。
fn cells(cells: Vec<CellEdit>) -> Changes {
    Changes {
        cells,
        ..Default::default()
    }
}

fn sample() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/diff-before.xlsx"
    ))
}

fn edit(row: u32, col: u32, text: &str) -> CellEdit {
    CellEdit {
        sheet: "画面一覧".to_owned(),
        row,
        col,
        value: EditValue::Text(text.to_owned()),
    }
}

/// 手元と共有フォルダを用意し、手元に初版を作る。
fn setup(dir: &Path) -> (PathBuf, PathBuf) {
    let local = dir.join("手元");
    let shared = dir.join("共有");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::create_dir_all(&shared).unwrap();

    let sier = local.join("設計書.sier");
    sier_app::save(&sier, &sample(), "初版").unwrap();
    (sier, shared)
}

#[test]
fn sending_to_an_empty_shared_folder_just_copies() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());

    let result = sier_app::push(&sier, &shared).unwrap();
    assert!(matches!(result, ShareResult::Copied { .. }));
    assert!(shared.join("設計書.sier").exists());
}

#[test]
fn sending_again_after_editing_replaces_the_shared_file() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());
    sier_app::push(&sier, &shared).unwrap();

    sier_app::save_edits(
        &sier,
        &cells(vec![edit(3, 1, "ログイン画面（改）")]),
        "画面名を直した",
    )
    .unwrap();
    let result = sier_app::push(&sier, &shared).unwrap();
    assert!(matches!(result, ShareResult::Copied { .. }));

    // 共有側にも新しい版が入っている
    let opened = sier_app::open(&shared.join("設計書.sier")).unwrap();
    assert_eq!(opened.revision, Some(2));
}

#[test]
fn sending_when_the_shared_file_is_newer_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());
    sier_app::push(&sier, &shared).unwrap();

    // 共有側だけが進んだ状態
    let remote = shared.join("設計書.sier");
    sier_app::save_edits(
        &remote,
        &cells(vec![edit(3, 1, "ログイン画面（共有）")]),
        "共有側の変更",
    )
    .unwrap();

    let result = sier_app::push(&sier, &shared).unwrap();
    assert!(matches!(result, ShareResult::AlreadyUpToDate), "{result:?}");
}

#[test]
fn receiving_brings_the_shared_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());
    sier_app::push(&sier, &shared).unwrap();
    let remote = shared.join("設計書.sier");
    sier_app::save_edits(
        &remote,
        &cells(vec![edit(3, 1, "ログイン画面（共有）")]),
        "共有側の変更",
    )
    .unwrap();

    let result = sier_app::pull(&sier, &shared).unwrap();
    assert!(matches!(result, ShareResult::Copied { .. }));

    let opened = sier_app::open(&sier).unwrap();
    assert_eq!(opened.revision, Some(2));
}

#[test]
fn both_sides_changed_needs_a_merge() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());
    sier_app::push(&sier, &shared).unwrap();
    let remote = shared.join("設計書.sier");

    sier_app::save_edits(&sier, &cells(vec![edit(3, 5, "手元の備考")]), "手元の変更").unwrap();
    sier_app::save_edits(
        &remote,
        &cells(vec![edit(4, 1, "検索画面（共有）")]),
        "共有側の変更",
    )
    .unwrap();

    let result = sier_app::pull(&sier, &shared).unwrap();
    let ShareResult::NeedsMerge { plan, theirs } = result else {
        panic!("取り込みが必要なはず: {result:?}");
    };
    assert_eq!(plan.automatic.len(), 1, "相手の変更はそのまま取り込める");
    assert!(plan.conflicts.is_empty());

    // 取り込むと、両方の変更が入った新しい版になる
    let revision =
        sier_app::merge_conflict_copy(&sier, Path::new(&theirs), &[], "共有から取り込み").unwrap();
    assert_eq!(revision.id, 3);
}

#[test]
fn after_merging_the_result_can_be_sent_back() {
    let dir = tempfile::tempdir().unwrap();
    let (sier, shared) = setup(dir.path());
    sier_app::push(&sier, &shared).unwrap();
    let remote = shared.join("設計書.sier");

    sier_app::save_edits(&sier, &cells(vec![edit(3, 5, "手元の備考")]), "手元の変更").unwrap();
    sier_app::save_edits(
        &remote,
        &cells(vec![edit(4, 1, "検索画面（共有）")]),
        "共有側の変更",
    )
    .unwrap();
    sier_app::merge_conflict_copy(&sier, &remote, &[], "共有から取り込み").unwrap();

    // 取り込んだ後は、そのまま共有フォルダへ送れる
    let sent = sier_app::push(&sier, &shared).unwrap();
    assert!(matches!(sent, ShareResult::Copied { .. }), "{sent:?}");

    // 送ったあとに受け取っても、もう何も起きない
    let received = sier_app::pull(&sier, &shared).unwrap();
    assert!(
        matches!(received, ShareResult::AlreadyUpToDate),
        "{received:?}"
    );
}
