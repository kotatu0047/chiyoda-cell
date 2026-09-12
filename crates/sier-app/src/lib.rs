//! アプリの操作をまとめた層。コマンド（`sier`）と Tauri の画面から同じものを使う。
//!
//! - xlsx か `.sier` を開いて画面に必要なデータを作るのが [`open`]
//! - 版を切り替えるのが [`revision_view`]
//! - xlsx を `.sier` に保存する（＝リビジョンの追加）のが [`save`]
//! - 版を履歴なしの xlsx として書き出すのが [`export`]
//! - 共有フォルダへ送る・受け取るのが [`push`] と [`pull`]

mod browse;
mod error;
mod model;
mod share;

pub use browse::{FileEntry, Folder, browse, duplicate, folder_of};
pub use error::{Error, Result};
pub use model::{Changes, History, Opened, RevisionInfo, RevisionView, SaveResult, Saved};
pub use share::{ShareResult, pull, push};
pub use sier_ooxml::drawing_edit::{AnchorInput, CellPointInput, DrawingEdit, NewShape};
pub use sier_ooxml::edit::{CachedValue, CellEdit, EditValue};
pub use sier_ooxml::structure::StructuralEdit;
pub use sier_ooxml::style_write::{BorderInput, BorderSideInput, CellStyleInput, StyleEdit};
pub use sier_sync::{Change, ConflictCopy, MergePlan, Resolution, Watch};

use std::path::Path;

use sier_diff::{WorkbookDiff, canonical_workbook, diff_workbooks};
use sier_ooxml::Package;
use sier_ooxml::drawing_edit::apply_drawing_edits;
use sier_ooxml::edit::apply_edits;
use sier_ooxml::sheet_edit::apply_sheet_edits;
use sier_ooxml::structure::apply_structural;
use sier_ooxml::style_write::apply_style_edits;
use sier_ooxml::workbook_edit::apply_workbook_edits;
use sier_render::View;
use sier_store::{Store, default_author};

/// 拡張子で `.sier` かどうかを見分ける。
pub fn is_sier(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sier"))
}

/// ファイルを開く。`.sier` なら最新版を表示し、履歴も返す。
pub fn open(path: &Path) -> Result<Opened> {
    if !is_sier(path) {
        let package = Package::from_bytes(std::fs::read(path)?)?;
        return Ok(Opened {
            kind: "xlsx",
            path: path.display().to_string(),
            view: sier_render::build_view(&package)?,
            history: None,
            revision: None,
            diff: None,
        });
    }

    let store = Store::open(path)?;
    let history = history_of(&store)?;
    let head = store.head()?.ok_or(Error::NoRevisions)?;
    let RevisionView { view, diff } = revision_view_in(&store, head.id)?;
    Ok(Opened {
        kind: "sier",
        path: path.display().to_string(),
        view,
        history: Some(history),
        revision: Some(head.id),
        diff,
    })
}

/// `.sier` の中の 1 つの版を表示するためのデータ。
pub fn revision_view(sier: &Path, revision: i64) -> Result<RevisionView> {
    revision_view_in(&Store::open(sier)?, revision)
}

pub fn history(sier: &Path) -> Result<History> {
    history_of(&Store::open(sier)?)
}

/// xlsx を `.sier` に保存する。`.sier` が無ければ作る。
pub fn save(sier: &Path, xlsx: &Path, message: &str) -> Result<Saved> {
    let package = Package::from_bytes(std::fs::read(xlsx)?)?;
    let mut store = Store::open_or_create(sier)?;
    let commit = store.commit(&package, &default_author(), message)?;
    let revision = commit.revision().clone();
    if commit.is_new() {
        store.record_event(
            Some(revision.id),
            "import",
            &format!("{} を取り込み", xlsx.display()),
        )?;
    }
    Ok(Saved {
        created: commit.is_new(),
        revision: RevisionInfo::from_store(&revision, None),
    })
}

/// 画面での編集を保存する。
///
/// `.sier` なら新しいリビジョンを積む。xlsx をそのまま開いている場合は、そのファイルを
/// 書き換える（履歴は残らない。履歴を残すには [`start_history`] で `.sier` にする）。
pub fn save_edits(path: &Path, changes: &Changes, message: &str) -> Result<SaveResult> {
    if is_sier(path) {
        let mut store = Store::open(path)?;
        let head = store.head()?.ok_or(Error::NoRevisions)?;
        let mut package = store.package(head.id)?;
        let changed = apply_changes(&mut package, changes)?;
        let commit = store.commit(&package, &default_author(), message)?;
        return Ok(SaveResult {
            kind: "sier",
            path: path.display().to_string(),
            edited_cells: changed,
            created: commit.is_new(),
            revision: Some(RevisionInfo::from_store(commit.revision(), None)),
        });
    }

    let mut package = Package::from_bytes(std::fs::read(path)?)?;
    let changed = apply_changes(&mut package, changes)?;
    sier_store::write_atomic(path, &package.to_bytes()?)?;
    Ok(SaveResult {
        kind: "xlsx",
        path: path.display().to_string(),
        edited_cells: changed,
        created: false,
        revision: None,
    })
}

/// 画面で見えている位置に合わせて、外側（シート・行）から順に反映する。
fn apply_changes(package: &mut Package, changes: &Changes) -> Result<usize> {
    let workbook = apply_workbook_edits(package, &changes.workbook)?;
    apply_structural(package, &changes.structural)?;
    let sheets = apply_sheet_edits(package, &changes.sheets)?;
    let cells = apply_edits(package, &changes.cells)?;
    let styles = apply_style_edits(package, &changes.styles)?;
    let drawings = apply_drawing_edits(package, &changes.drawings)?;
    Ok(workbook + changes.structural.len() + sheets + cells + styles + drawings)
}

/// xlsx の履歴を取り始める。同じ場所に `.sier` を作り、今の内容を最初の版として保存する。
pub fn start_history(xlsx: &Path) -> Result<(std::path::PathBuf, Saved)> {
    let sier = xlsx.with_extension("sier");
    let saved = save(&sier, xlsx, "初版（xlsx から取り込み）")?;
    Ok((sier, saved))
}

/// 版を履歴なしの xlsx として書き出す（客提出用）。
pub fn export(sier: &Path, revision: Option<i64>, output: &Path) -> Result<i64> {
    let store = Store::open(sier)?;
    let revision = match revision {
        Some(id) => id,
        None => store.head()?.ok_or(Error::NoRevisions)?.id,
    };
    sier_store::write_atomic(output, &store.export_xlsx(revision)?)?;
    store.record_event(Some(revision), "export", &output.display().to_string())?;
    Ok(revision)
}

/// 同じフォルダにある競合コピーを探す（計画書 §7.1）。
pub fn conflicts(sier: &Path) -> Result<Vec<ConflictCopy>> {
    Ok(sier_sync::find_for(sier)?)
}

/// 競合コピーを取り込む計画を立てる（まだ保存はしない）。
pub fn merge_plan(sier: &Path, theirs: &Path) -> Result<MergePlan> {
    let ours = Store::open(sier)?;
    let theirs = Store::open(theirs)?;
    Ok(sier_sync::merge::plan(&ours, &theirs)?)
}

/// 計画にしたがって取り込み、新しい版として保存する。
///
/// `choices` は衝突と同じ並びで、どちらを採るかを渡す。
pub fn merge_apply(
    sier: &Path,
    plan: &MergePlan,
    choices: &[Resolution],
    message: &str,
) -> Result<RevisionInfo> {
    let mut ours = Store::open(sier)?;
    let revision = sier_sync::merge::apply(&mut ours, plan, choices, message, &default_author())?;
    Ok(RevisionInfo::from_store(&revision, None))
}

/// 開いているファイルのフォルダを見張る。返ってきた持ち手を捨てると見張りを終える。
pub fn watch(file: &Path, on_change: impl Fn(Change) + Send + 'static) -> Result<Watch> {
    Ok(sier_sync::watch_file(file, on_change)?)
}

/// 競合コピーを取り込んで保存する。計画は中で立て直すので、画面からは選択だけを渡せばよい。
///
/// `choices` は衝突と同じ並び。
pub fn merge_conflict_copy(
    sier: &Path,
    theirs: &Path,
    choices: &[Resolution],
    message: &str,
) -> Result<RevisionInfo> {
    let plan = merge_plan(sier, theirs)?;
    merge_apply(sier, &plan, choices, message)
}

/// 2 つのブック（xlsx でも版でもよい）を比べる。
pub fn diff_packages(before: &Package, after: &Package) -> Result<WorkbookDiff> {
    let old = canonical_workbook(before)?;
    let new = canonical_workbook(after)?;
    Ok(diff_workbooks(&old, &new))
}

fn revision_view_in(store: &Store, revision: i64) -> Result<RevisionView> {
    let package = store.package(revision)?;
    let view: View = sier_render::build_view(&package)?;
    let parent = store.revision(revision)?.parent;
    let diff = match parent {
        Some(parent) => Some(diff_packages(&store.package(parent)?, &package)?),
        None => None,
    };
    Ok(RevisionView { view, diff })
}

fn history_of(store: &Store) -> Result<History> {
    let revisions = store.log()?;
    let mut infos = Vec::with_capacity(revisions.len());
    for revision in &revisions {
        // 親からの変更の要約（履歴一覧に出す）
        let changes = match revision.parent {
            Some(parent) => Some(
                diff_packages(&store.package(parent)?, &store.package(revision.id)?)?
                    .summary
                    .clone(),
            ),
            None => None,
        };
        infos.push(RevisionInfo::from_store(revision, changes));
    }
    Ok(History {
        file: store
            .path()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        revisions: infos,
    })
}
