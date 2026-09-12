//! 画面（app）用のデータ一式を書き出す。
//!
//! Tauri から使うときは [`sier_app`] を直接呼ぶ。ブラウザで開発するときのために、
//! 同じ内容をファイルとしても出せるようにしてある。
//! - `revisions.json`: 履歴の一覧
//! - `view-<版>.json`: その版の表示用データ
//! - `diff-<親>-<版>.json`: 親の版からの差分
//! - `folder.json`: 同じフォルダにあるファイルの一覧

use std::path::Path;

use crate::Failure;

pub fn write_app_data(sier: &Path, out: &Path) -> Result<(), Failure> {
    std::fs::create_dir_all(out)?;
    let history = sier_app::history(sier)?;
    if history.revisions.is_empty() {
        return Err("履歴がありません".into());
    }

    for revision in &history.revisions {
        let data = sier_app::revision_view(sier, revision.id)?;
        std::fs::write(
            out.join(format!("view-{}.json", revision.id)),
            serde_json::to_string(&data.view)?,
        )?;
        if let (Some(parent), Some(diff)) = (revision.parent, &data.diff) {
            std::fs::write(
                out.join(format!("diff-{parent}-{}.json", revision.id)),
                serde_json::to_string(diff)?,
            )?;
        }
    }

    // 競合コピーがあれば、その一覧と取り込みの計画も出す（ブラウザでの確認用）
    let copies = sier_app::conflicts(sier)?;
    std::fs::write(out.join("conflicts.json"), serde_json::to_string(&copies)?)?;
    for (index, copy) in copies.iter().enumerate() {
        let plan = sier_app::merge_plan(sier, &copy.path)?;
        std::fs::write(
            out.join(format!("merge-{index}.json")),
            serde_json::to_string(&plan)?,
        )?;
    }

    // 同じフォルダの中身（Explorer メタファの確認用）
    let folder = sier_app::browse(sier)?;
    std::fs::write(out.join("folder.json"), serde_json::to_string(&folder)?)?;

    std::fs::write(out.join("revisions.json"), serde_json::to_string(&history)?)?;
    println!(
        "{} 版ぶんの画面用データを {} に書き出しました",
        history.revisions.len(),
        out.display()
    );
    Ok(())
}
