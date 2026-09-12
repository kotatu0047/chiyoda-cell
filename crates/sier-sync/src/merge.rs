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
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Workbook, Worksheet};
use sier_store::{Revision, Store};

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
    let base_cells = match base {
        Some(revision) => cells_of(&ours.package(revision)?)?,
        None => Cells::new(),
    };
    let our_cells = cells_of(&ours.package(our_head.id)?)?;
    let their_cells = cells_of(&theirs.package(their_head.id)?)?;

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

    let mut notes = Vec::new();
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
            "相手の版 {} を取り込み（自動 {} セル、衝突 {} セル、祖先 {}）",
            plan.theirs,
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
