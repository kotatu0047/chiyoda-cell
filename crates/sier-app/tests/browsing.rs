//! フォルダの中身の一覧（Explorer メタファ）。

use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples")).join(name)
}

/// 「設計書.sier」「その競合コピー」「xlsx」「関係ないファイル」が入ったフォルダを作る。
fn prepare(dir: &Path) -> PathBuf {
    let sier = dir.join("設計書.sier");
    sier_app::save(&sier, &sample("diff-before.xlsx"), "初版").unwrap();
    sier_app::save(&sier, &sample("diff-after.xlsx"), "画面名を直した").unwrap();

    std::fs::copy(&sier, dir.join("設計書 (山田のPC の競合コピー).sier")).unwrap();
    std::fs::copy(sample("styles-demo.xlsx"), dir.join("書式見本.xlsx")).unwrap();
    std::fs::write(dir.join("メモ.txt"), "これは一覧に出さない").unwrap();
    // 名前に `-` があるだけのファイルは、競合コピー扱いしない
    std::fs::copy(sample("diff-before.xlsx"), dir.join("画面一覧-旧.xlsx")).unwrap();
    std::fs::write(dir.join("~$設計書.xlsx"), "Excel の一時ファイル").unwrap();
    sier
}

#[test]
fn listing_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let sier = prepare(dir.path());

    // ファイルを指しても、そのフォルダの中身が返る
    let folder = sier_app::browse(&sier).unwrap();
    let names: Vec<&str> = folder.files.iter().map(|f| f.name.as_str()).collect();
    // 名前順。ただし競合コピーは、もとのファイルのすぐ後ろに並ぶ
    assert_eq!(
        names,
        vec![
            "書式見本.xlsx",
            "画面一覧-旧.xlsx",
            "設計書.sier",
            "設計書 (山田のPC の競合コピー).sier",
        ],
        "開けないファイルや一時ファイルが混じっている"
    );
    assert!(
        folder.files[1].conflict_of.is_none(),
        "ただのファイル名を競合コピーと見なしている"
    );

    let book = &folder.files[2];
    assert_eq!(book.kind, "sier");
    assert_eq!(book.revisions, Some(2));
    assert_eq!(book.message.as_deref(), Some("画面名を直した"));
    assert!(book.author.is_some());
    assert!(book.conflict_of.is_none());
    assert!(book.size > 0);
    assert!(
        book.modified.ends_with('Z'),
        "時刻の形が違う: {}",
        book.modified
    );

    // 競合コピーは、もとのファイルの名前と見出しが分かる
    let copy = &folder.files[3];
    assert_eq!(copy.conflict_of.as_deref(), Some("設計書.sier"));
    assert_eq!(
        copy.conflict_label.as_deref(),
        Some("山田のPC の競合コピー")
    );

    // xlsx には履歴が無い
    let xlsx = &folder.files[0];
    assert_eq!(xlsx.kind, "xlsx");
    assert_eq!(xlsx.revisions, None);
}

#[test]
fn a_folder_can_be_listed_directly() {
    let dir = tempfile::tempdir().unwrap();
    prepare(dir.path());

    let folder = sier_app::browse(dir.path()).unwrap();
    assert_eq!(folder.files.len(), 4);
    assert_eq!(folder.path, dir.path().display().to_string());
    assert!(folder.parent.is_some());
}

#[test]
fn a_broken_sier_is_reported_instead_of_failing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("壊れている.sier"), "これは SQLite ではない").unwrap();

    let folder = sier_app::browse(dir.path()).unwrap();
    assert_eq!(folder.files.len(), 1);
    assert!(folder.files[0].problem.is_some(), "理由が出ていない");
    assert_eq!(folder.files[0].revisions, None);
}

#[test]
fn duplicating_a_file_keeps_the_history() {
    let dir = tempfile::tempdir().unwrap();
    let sier = prepare(dir.path());

    let copy = sier_app::duplicate(&sier).unwrap();
    assert_eq!(copy.file_name().unwrap(), "設計書 のコピー.sier");

    // 履歴ごと複製されている（Explorer の「コピー」＝ clone 相当）
    let opened = sier_app::open(&copy).unwrap();
    assert_eq!(opened.history.unwrap().revisions.len(), 2);

    // 2 つめは番号が付く
    let again = sier_app::duplicate(&sier).unwrap();
    assert_eq!(again.file_name().unwrap(), "設計書 のコピー (2).sier");
}
