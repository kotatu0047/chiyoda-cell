//! 画面に渡すデータの形。

use serde::{Deserialize, Serialize};
use sier_diff::WorkbookDiff;
use sier_diff::diff::Summary;
use sier_ooxml::drawing_edit::DrawingEdit;
use sier_ooxml::edit::CellEdit;
use sier_ooxml::structure::StructuralEdit;
use sier_ooxml::style_write::StyleEdit;
use sier_render::View;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// `xlsx` か `sier`
    pub kind: &'static str,
    pub path: String,
    pub view: View,
    /// `.sier` のときだけ
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<History>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
    /// 親の版からの差分
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<WorkbookDiff>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionView {
    pub view: View,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<WorkbookDiff>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    /// `.sier` のファイル名
    pub file: String,
    /// 新しい順
    pub revisions: Vec<RevisionInfo>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionInfo {
    pub id: i64,
    pub parent: Option<i64>,
    pub author: String,
    pub created_at: String,
    pub message: String,
    pub size: i64,
    pub part_count: i64,
    /// 親の版からの変更の要約
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<Summary>,
}

impl RevisionInfo {
    pub(crate) fn from_store(revision: &sier_store::Revision, changes: Option<Summary>) -> Self {
        Self {
            id: revision.id,
            parent: revision.parent,
            author: revision.author.clone(),
            created_at: revision.created_at.clone(),
            message: revision.message.clone(),
            size: revision.size,
            part_count: revision.part_count,
            changes,
        }
    }
}

/// 画面でのひとまとまりの編集。行や列の増減を先に、セルの値を後に反映する。
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    #[serde(default)]
    pub structural: Vec<StructuralEdit>,
    #[serde(default)]
    pub cells: Vec<CellEdit>,
    #[serde(default)]
    pub styles: Vec<StyleEdit>,
    #[serde(default)]
    pub drawings: Vec<DrawingEdit>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.structural.is_empty()
            && self.cells.is_empty()
            && self.styles.is_empty()
            && self.drawings.is_empty()
    }
}

/// 編集を保存した結果。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    /// `sier`（履歴に積んだ） / `xlsx`（ファイルを書き換えた）
    pub kind: &'static str,
    pub path: String,
    pub edited_cells: usize,
    /// 新しい版を作ったか
    pub created: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<RevisionInfo>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    /// 新しい版を作ったか（内容が同じなら作らない）
    pub created: bool,
    pub revision: RevisionInfo,
}
