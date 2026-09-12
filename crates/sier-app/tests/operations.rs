//! 開く・保存する・版を切り替える・書き出す、の一連の動き。

use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples")).join(name)
}

fn prepared(dir: &Path) -> PathBuf {
    let sier = dir.join("設計書.sier");
    sier_app::save(&sier, &sample("diff-before.xlsx"), "初版").unwrap();
    sier_app::save(&sier, &sample("diff-after.xlsx"), "SC-002 を修正").unwrap();
    sier
}

#[test]
fn opening_an_xlsx_has_no_history() {
    let opened = sier_app::open(&sample("shapes-demo.xlsx")).unwrap();
    assert_eq!(opened.kind, "xlsx");
    assert!(opened.history.is_none());
    assert_eq!(opened.view.sheets[0].name, "構成図");
    assert_eq!(opened.view.sheets[0].images.len(), 19);
}

#[test]
fn opening_a_sier_shows_the_latest_version_with_its_changes() {
    let dir = tempfile::tempdir().unwrap();
    let sier = prepared(dir.path());

    let opened = sier_app::open(&sier).unwrap();
    assert_eq!(opened.kind, "sier");
    assert_eq!(opened.revision, Some(2));
    let history = opened.history.unwrap();
    assert_eq!(history.file, "設計書.sier");
    assert_eq!(history.revisions.len(), 2);
    // 一覧は新しい順。最初の版には「前の版からの変更」が無い
    assert_eq!(history.revisions[0].id, 2);
    assert!(history.revisions[0].changes.is_some());
    assert!(history.revisions[1].changes.is_none());

    let diff = opened.diff.expect("親の版からの差分");
    assert!(diff.summary.changed_cells > 0);
}

#[test]
fn switching_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let sier = prepared(dir.path());

    let first = sier_app::revision_view(&sier, 1).unwrap();
    assert!(first.diff.is_none(), "最初の版には比べる相手がいない");
    // 初版には SC-003 の行がある
    assert!(has_text(&first.view, "SC-003"));

    let second = sier_app::revision_view(&sier, 2).unwrap();
    assert!(
        !has_text(&second.view, "SC-003"),
        "2 版目では削除されている"
    );
    assert!(second.diff.is_some());
}

#[test]
fn saving_the_same_file_twice_does_not_add_a_version() {
    let dir = tempfile::tempdir().unwrap();
    let sier = dir.path().join("a.sier");
    let first = sier_app::save(&sier, &sample("diff-before.xlsx"), "初版").unwrap();
    let again = sier_app::save(&sier, &sample("diff-before.xlsx"), "同じ内容").unwrap();
    assert!(first.created);
    assert!(!again.created);
    assert_eq!(first.revision.id, again.revision.id);
}

#[test]
fn exporting_writes_an_xlsx_without_history() {
    let dir = tempfile::tempdir().unwrap();
    let sier = prepared(dir.path());
    let output = dir.path().join("提出用.xlsx");

    let revision = sier_app::export(&sier, None, &output).unwrap();
    assert_eq!(revision, 2, "省略したときは最新版");

    // 書き出した xlsx は、そのまま開ける
    let reopened = sier_app::open(&output).unwrap();
    assert_eq!(reopened.kind, "xlsx");
    assert!(reopened.history.is_none());
    assert!(!has_text(&reopened.view, "SC-003"));
}

fn has_text(view: &sier_render::View, text: &str) -> bool {
    view.sheets.iter().any(|sheet| {
        sheet
            .cells
            .iter()
            .any(|cell| cell.value.as_ref().and_then(|v| v.as_str()) == Some(text))
    })
}
