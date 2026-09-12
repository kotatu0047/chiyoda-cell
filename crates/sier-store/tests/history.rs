//! `.sier` に版を積み、取り出せるかのテスト。

use sier_diff::{canonical_workbook, diff_workbooks};
use sier_ooxml::Package;
use sier_store::{Commit, Store};

fn sample(name: &str) -> Package {
    let path = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn parts(package: &Package) -> Vec<(String, Vec<u8>)> {
    package
        .part_names()
        .map(|n| (n.to_owned(), package.read_part(n).unwrap()))
        .collect()
}

#[test]
fn saving_adds_a_revision_and_restores_the_same_parts() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("設計書.sier")).unwrap();

    let original = sample("diff-before");
    let commit = store.commit(&original, "山田", "初版").unwrap();
    assert!(commit.is_new());
    let revision = commit.revision().clone();
    assert_eq!(revision.parent, None);
    assert_eq!(revision.author, "山田");
    assert_eq!(revision.part_count as usize, original.part_names().count());

    let restored = store.package(revision.id).unwrap();
    assert_eq!(parts(&restored), parts(&original), "パーツが元と違う");
}

#[test]
fn saving_the_same_content_does_not_add_a_revision() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.sier")).unwrap();
    let package = sample("diff-before");

    let first = store.commit(&package, "山田", "初版").unwrap();
    let second = store.commit(&package, "山田", "変更なし").unwrap();
    assert!(matches!(second, Commit::Unchanged(_)));
    assert_eq!(first.revision().id, second.revision().id);
    assert_eq!(store.log().unwrap().len(), 1);
}

#[test]
fn unchanged_parts_are_shared_between_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.sier")).unwrap();
    let before = sample("diff-before");
    let after = sample("diff-after");

    store.commit(&before, "山田", "初版").unwrap();
    store.commit(&after, "佐藤", "SC-002 を修正").unwrap();

    let log = store.log().unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].parent, Some(log[1].id));
    assert_eq!(log[0].author, "佐藤");

    // 2 版ぶんのパーツを単純に貯めるより、共有されているぶん少ないこと
    let total: i64 = log.iter().map(|r| r.part_count).sum();
    assert!(
        store.blob_count().unwrap() < total,
        "同じ内容のパーツが共有されていない"
    );
}

#[test]
fn versions_in_one_file_can_be_compared() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.sier")).unwrap();
    let first = store
        .commit(&sample("diff-before"), "山田", "初版")
        .unwrap()
        .revision()
        .id;
    let second = store
        .commit(&sample("diff-after"), "佐藤", "修正")
        .unwrap()
        .revision()
        .id;

    let old = canonical_workbook(&store.package(first).unwrap()).unwrap();
    let new = canonical_workbook(&store.package(second).unwrap()).unwrap();
    let diff = diff_workbooks(&old, &new);
    assert!(diff.summary.changed_lines > 0);
    assert!(diff.summary.added_lines > 0);
}

#[test]
fn exported_xlsx_opens_as_a_workbook_without_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.sier")).unwrap();
    let id = store
        .commit(&sample("shapes-demo"), "山田", "図形あり")
        .unwrap()
        .revision()
        .id;

    let bytes = store.export_xlsx(id).unwrap();
    let exported = Package::from_bytes(bytes).unwrap();
    assert_eq!(parts(&exported), parts(&sample("shapes-demo")));
    // 履歴は xlsx には入らない
    assert!(!exported.part_names().any(|n| n.contains("sier")));
}

#[test]
fn events_are_recorded_for_auditing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::create(dir.path().join("a.sier")).unwrap();
    let id = store
        .commit(&sample("diff-before"), "山田", "初版")
        .unwrap()
        .revision()
        .id;
    store
        .record_event(Some(id), "import", "diff-before.xlsx を取り込み")
        .unwrap();

    let events = store.events().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "import");
    assert_eq!(events[0].revision, Some(id));
}

#[test]
fn a_file_that_is_not_sier_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ただのDB.sqlite");
    rusqlite_create_plain(&path);
    let error = Store::open(&path).unwrap_err();
    assert!(
        matches!(error, sier_store::Error::NotSierFile(_)),
        "{error:?}"
    );
}

fn rusqlite_create_plain(path: &std::path::Path) {
    // .sier の目印が無い、ただの SQLite ファイルを作る
    let mut store = Store::create(path).unwrap();
    store.commit(&sample("diff-before"), "山田", "x").unwrap();
    drop(store);
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute_batch("PRAGMA application_id = 0;")
        .unwrap();
}
