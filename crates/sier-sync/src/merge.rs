//! 版どうしのマージ（計画書 §8.2〜§8.4）。
//!
//! 共通の祖先・自分の版・相手の版の 3 つを比べる（三方マージ）。
//! - 相手だけが変えたセル → そのまま取り込む
//! - 両方が同じ値に変えたセル → 変更なし扱い
//! - 両方が違う値に変えたセル → 衝突。どちらを採るかは人が決める

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sier_ooxml::Package;
use sier_ooxml::edit::{CellEdit, EditValue, apply_edits};
use sier_ooxml::structure::{StructuralEdit, apply_structural};
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Workbook, Worksheet};
use sier_store::{Revision, Store};
use similar::TextDiff;

use crate::{Error, Result};

/// セルの場所（シート名・行・列）。
type CellKey = (String, u32, u32);
type Cells = BTreeMap<CellKey, Value>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePlan {
    /// 共通の祖先（自分側のリビジョン番号）。見つからなければ `None`
    pub base: Option<i64>,
    /// 自分側の最新版
    pub ours: i64,
    /// 相手側の最新版
    pub theirs: i64,
    /// 相手側の最新版の指紋（取り込んだ記録に使う）
    pub theirs_fingerprint: String,
    /// 相手が入れた・消した行（そのまま取り込む）
    pub structural: Vec<StructuralEdit>,
    /// そのまま取り込めるセル
    pub automatic: Vec<CellChange>,
    /// 人が決める必要があるセル
    pub conflicts: Vec<CellConflict>,
    /// 自動では扱えないこと（シートの増減など）の注意書き
    pub notes: Vec<String>,
}

impl MergePlan {
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellChange {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    /// 取り込む値（表示用の文字列）
    pub value: Option<String>,
    #[serde(skip)]
    edit: CellEdit,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellConflict {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    #[serde(skip)]
    theirs_edit: CellEdit,
}

/// 衝突したセルを、どちらの内容にするか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Ours,
    Theirs,
}

/// 2 つの `.sier` を見比べて、マージの計画を立てる。
pub fn plan(ours: &Store, theirs: &Store) -> Result<MergePlan> {
    let our_head = ours.head()?.ok_or(Error::NoRevisions)?;
    let their_head = theirs.head()?.ok_or(Error::NoRevisions)?;

    let base = common_ancestor(ours, theirs)?;
    let base_package = match base {
        Some(revision) => Some(ours.package(revision)?),
        None => None,
    };
    let our_package = ours.package(our_head.id)?;
    let their_package = theirs.package(their_head.id)?;

    let mut notes = Vec::new();
    // 相手が行を増減している場合は、まず同じ増減を自分側にも入れて、位置を合わせる
    let structural = match &base_package {
        Some(base) => row_operations(base, &our_package, &their_package, &mut notes)?,
        None => Vec::new(),
    };

    // 位置を合わせた状態で、セルを見比べる
    let base_cells = match &base_package {
        Some(package) => {
            let mut aligned = package.clone();
            apply_structural(&mut aligned, &structural)?;
            cells_of(&aligned)?
        }
        None => Cells::new(),
    };
    let our_cells = {
        let mut aligned = our_package.clone();
        apply_structural(&mut aligned, &structural)?;
        cells_of(&aligned)?
    };
    let their_cells = cells_of(&their_package)?;

    let mut automatic = Vec::new();
    let mut conflicts = Vec::new();
    for key in changed_keys(&base_cells, &their_cells) {
        let base_value = base_cells.get(&key);
        let our_value = our_cells.get(&key);
        let their_value = their_cells.get(&key);

        if our_value == their_value {
            continue; // 同じ結論になっている
        }
        if our_value == base_value {
            // 自分は触っていないので、そのまま取り込める
            automatic.push(CellChange {
                sheet: key.0.clone(),
                row: key.1,
                col: key.2,
                value: their_value.map(display),
                edit: edit_for(&key, their_value),
            });
        } else {
            conflicts.push(CellConflict {
                sheet: key.0.clone(),
                row: key.1,
                col: key.2,
                base: base_value.map(display),
                ours: our_value.map(display),
                theirs: their_value.map(display),
                theirs_edit: edit_for(&key, their_value),
            });
        }
    }

    if base.is_none() {
        notes.push(
            "共通の祖先が見つかりません。相手の変更だけを見て取り込むため、確認してください".into(),
        );
    }
    for sheet in sheet_names(&their_cells).difference(&sheet_names(&our_cells)) {
        notes.push(format!(
            "相手にだけあるシート「{sheet}」は自動では追加しません"
        ));
    }
    for sheet in sheet_names(&our_cells).difference(&sheet_names(&their_cells)) {
        notes.push(format!("自分にだけあるシート「{sheet}」はそのまま残します"));
    }

    Ok(MergePlan {
        base,
        ours: our_head.id,
        theirs: their_head.id,
        theirs_fingerprint: theirs.fingerprint(their_head.id)?,
        structural,
        automatic,
        conflicts,
        notes,
    })
}

/// 計画にしたがってマージし、自分側に新しい版として保存する。
///
/// `choices` は衝突と同じ並びで、どちらを採るかを渡す。足りない分は自分側のままにする。
pub fn apply(
    ours: &mut Store,
    plan: &MergePlan,
    choices: &[Resolution],
    message: &str,
    author: &str,
) -> Result<Revision> {
    let mut edits: Vec<CellEdit> = plan.automatic.iter().map(|c| c.edit.clone()).collect();
    for (conflict, choice) in plan.conflicts.iter().zip(choices) {
        if *choice == Resolution::Theirs {
            edits.push(conflict.theirs_edit.clone());
        }
    }

    let mut package = ours.package(plan.ours)?;
    // 行の増減を先に反映してから、セルの値を入れる
    apply_structural(&mut package, &plan.structural)?;
    apply_edits(&mut package, &edits)?;
    let commit = ours.commit(&package, author, message)?;
    let revision = commit.revision().clone();

    // 相手の版を持っていることを覚えておく（次に比べたときに二重に取り込まないため）
    ours.record_merged(&plan.theirs_fingerprint, revision.id)?;

    // 何をどう取り込んだかを監査用に残す（計画書 §7.3）
    ours.record_event(
        Some(revision.id),
        "merge",
        &format!(
            "相手の版 {} を取り込み（行の増減 {} 件、自動 {} セル、衝突 {} セル、祖先 {}）",
            plan.theirs,
            plan.structural.len(),
            plan.automatic.len(),
            plan.conflicts.len(),
            plan.base.map_or("なし".to_owned(), |b| b.to_string())
        ),
    )?;
    Ok(revision)
}

/// 両方の履歴に同じ内容の版があれば、そのうち自分側で最も新しいものを共通の祖先とする。
fn common_ancestor(ours: &Store, theirs: &Store) -> Result<Option<i64>> {
    let mut their_fingerprints = BTreeSet::new();
    for revision in theirs.log()? {
        their_fingerprints.insert(theirs.fingerprint(revision.id)?);
    }
    for revision in ours.log()? {
        if their_fingerprints.contains(&ours.fingerprint(revision.id)?) {
            return Ok(Some(revision.id));
        }
    }
    Ok(None)
}

/// 相手が入れた・消した行を見つける。
///
/// 行の中身（値の並び）を目印にして、祖先と相手を突き合わせる。自分側も行を増減している場合は、
/// どちらに合わせるべきか決められないので、注意書きだけ出して何もしない。
fn row_operations(
    base: &Package,
    ours: &Package,
    theirs: &Package,
    notes: &mut Vec<String>,
) -> Result<Vec<StructuralEdit>> {
    let mut operations = Vec::new();
    let base_cells = cells_of(base)?;
    let our_cells = cells_of(ours)?;
    let their_cells = cells_of(theirs)?;

    for sheet in sheet_names(&base_cells) {
        let base_rows = row_signatures(&base_cells, sheet);
        let our_rows = row_signatures(&our_cells, sheet);
        let their_rows = row_signatures(&their_cells, sheet);

        let theirs_changed = row_diff(&base_rows, &their_rows);
        if theirs_changed.is_empty() {
            continue;
        }
        if !row_diff(&base_rows, &our_rows).is_empty() {
            notes.push(format!(
                "シート「{sheet}」は両方で行が増減しているため、行の増減は取り込みません"
            ));
            continue;
        }
        for operation in theirs_changed {
            operations.push(match operation {
                RowOperation::Inserted { at, count } => {
                    StructuralEdit::insert_rows(sheet, at, count)
                }
                RowOperation::Deleted { at, count } => {
                    StructuralEdit::delete_rows(sheet, at, count)
                }
            });
        }
    }
    Ok(operations)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowOperation {
    Inserted { at: u32, count: u32 },
    Deleted { at: u32, count: u32 },
}

/// 中身のある行を「行番号と、その行の中身」の並びにする。
fn row_signatures(cells: &Cells, sheet: &str) -> Vec<(u32, String)> {
    let mut rows: BTreeMap<u32, String> = BTreeMap::new();
    for ((name, row, col), value) in cells {
        if name != sheet {
            continue;
        }
        let entry = rows.entry(*row).or_default();
        entry.push_str(&format!("{col}={}\u{1}", display(value)));
    }
    rows.into_iter().collect()
}

/// 祖先と相手の行を突き合わせて、増えた行・消えた行を見つける。
fn row_diff(base: &[(u32, String)], other: &[(u32, String)]) -> Vec<RowOperation> {
    let base_text: Vec<&str> = base.iter().map(|(_, text)| text.as_str()).collect();
    let other_text: Vec<&str> = other.iter().map(|(_, text)| text.as_str()).collect();
    let diff = TextDiff::from_slices(&base_text, &other_text);

    let mut operations = Vec::new();
    for op in diff.ops() {
        let (old_range, new_range) = (op.old_range(), op.new_range());
        match op.tag() {
            similar::DiffTag::Insert => {
                // 相手にだけある行 → その位置に行が入った
                let at = other[new_range.start].0;
                operations.push(RowOperation::Inserted {
                    at,
                    count: new_range.len() as u32,
                });
            }
            similar::DiffTag::Delete => {
                let at = base[old_range.start].0;
                operations.push(RowOperation::Deleted {
                    at,
                    count: old_range.len() as u32,
                });
            }
            // 中身が変わっただけの行は、セル単位で見る
            similar::DiffTag::Equal | similar::DiffTag::Replace => {}
        }
    }
    operations
}

fn cells_of(package: &Package) -> Result<Cells> {
    let workbook = Workbook::read(package)?;
    let mut cells = Cells::new();
    for sheet_ref in &workbook.sheets {
        let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings)?;
        for cell in sheet.cells {
            if let Some(value) = cell.value {
                cells.insert((sheet_ref.name.clone(), cell.row, cell.col), value);
            }
        }
    }
    Ok(cells)
}

/// 祖先と比べて、値が変わった（増えた・消えた）セルの場所。
///
/// 両方に出てくるセルを 2 回数えないよう、いったん集合にしてから並べる。
fn changed_keys(base: &Cells, other: &Cells) -> Vec<CellKey> {
    let keys: BTreeSet<&CellKey> = base.keys().chain(other.keys()).collect();
    keys.into_iter()
        .filter(|key| base.get(*key) != other.get(*key))
        .cloned()
        .collect()
}

fn sheet_names(cells: &Cells) -> BTreeSet<&str> {
    cells.keys().map(|(sheet, _, _)| sheet.as_str()).collect()
}

fn edit_for(key: &CellKey, value: Option<&Value>) -> CellEdit {
    CellEdit {
        sheet: key.0.clone(),
        row: key.1,
        col: key.2,
        value: match value {
            Some(Value::Text(text)) => EditValue::Text(text.clone()),
            Some(Value::Number(number)) => EditValue::Number(*number),
            Some(Value::Bool(flag)) => EditValue::Bool(*flag),
            // エラー値はそのまま書けないので、文字として残す
            Some(Value::Error(text)) => EditValue::Text(text.clone()),
            None => EditValue::Empty,
        },
    }
}

fn display(value: &Value) -> String {
    match value {
        Value::Text(text) | Value::Error(text) => text.clone(),
        Value::Number(number) => format!("{number}"),
        Value::Bool(flag) => if *flag { "TRUE" } else { "FALSE" }.to_owned(),
    }
}
