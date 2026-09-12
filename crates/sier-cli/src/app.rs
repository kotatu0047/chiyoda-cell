//! 画面（app）用のデータ一式を書き出す。
//!
//! Tauri に組み込む前の段階として、ブラウザから読めるファイルとして出しておく。
//! - `revisions.json`: 履歴の一覧
//! - `view-<版>.json`: その版の表示用データ
//! - `diff-<親>-<版>.json`: 親の版からの差分（変わったセルの位置を含む）

use std::path::Path;

use serde::Serialize;
use sier_diff::{canonical_workbook, diff_workbooks};
use sier_store::Store;

use crate::Failure;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct History {
    /// もとの `.sier` のファイル名
    file: String,
    revisions: Vec<RevisionInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RevisionInfo {
    id: i64,
    parent: Option<i64>,
    author: String,
    created_at: String,
    message: String,
    size: i64,
    part_count: i64,
    /// 親の版からの変更の要約（親が無い場合は無し）
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<Changes>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Changes {
    added_lines: usize,
    removed_lines: usize,
    changed_lines: usize,
    changed_cells: usize,
}

pub fn write_app_data(sier: &Path, out: &Path) -> Result<(), Failure> {
    let store = Store::open(sier)?;
    std::fs::create_dir_all(out)?;

    let revisions = store.log()?;
    if revisions.is_empty() {
        return Err("履歴がありません".into());
    }

    let mut infos = Vec::with_capacity(revisions.len());
    for revision in &revisions {
        let package = store.package(revision.id)?;
        let view = sier_render::build_view(&package)?;
        std::fs::write(
            out.join(format!("view-{}.json", revision.id)),
            serde_json::to_string(&view)?,
        )?;

        let changes = match revision.parent {
            Some(parent) => {
                let before = canonical_workbook(&store.package(parent)?)?;
                let after = canonical_workbook(&package)?;
                let diff = diff_workbooks(&before, &after);
                std::fs::write(
                    out.join(format!("diff-{parent}-{}.json", revision.id)),
                    serde_json::to_string(&diff)?,
                )?;
                let s = &diff.summary;
                Some(Changes {
                    added_lines: s.added_lines,
                    removed_lines: s.removed_lines,
                    changed_lines: s.changed_lines,
                    changed_cells: s.changed_cells,
                })
            }
            None => None,
        };

        infos.push(RevisionInfo {
            id: revision.id,
            parent: revision.parent,
            author: revision.author.clone(),
            created_at: revision.created_at.clone(),
            message: revision.message.clone(),
            size: revision.size,
            part_count: revision.part_count,
            changes,
        });
    }

    let history = History {
        file: sier
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        revisions: infos,
    };
    std::fs::write(
        out.join("revisions.json"),
        serde_json::to_string(&history)?,
    )?;

    println!(
        "{} 版ぶんの画面用データを {} に書き出しました",
        revisions.len(),
        out.display()
    );
    Ok(())
}
