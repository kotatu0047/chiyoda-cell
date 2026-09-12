//! デスクトップアプリ本体。画面からの呼び出しを [`sier_app`] につなぐだけにしてある。

use std::path::{Path, PathBuf};

use sier_app::{CellEdit, History, Opened, RevisionView, SaveResult, Saved};

/// 画面には文字列でエラーを返す（そのまま表示できるように）。
type Answer<T> = Result<T, String>;

fn fail<T>(result: sier_app::Result<T>) -> Answer<T> {
    result.map_err(|e| e.to_string())
}

/// xlsx か `.sier` を開く。
#[tauri::command]
fn open_book(path: PathBuf) -> Answer<Opened> {
    fail(sier_app::open(&path))
}

/// `.sier` の中の版を表示する。
#[tauri::command]
fn open_revision(path: PathBuf, revision: i64) -> Answer<RevisionView> {
    fail(sier_app::revision_view(&path, revision))
}

#[tauri::command]
fn history(path: PathBuf) -> Answer<History> {
    fail(sier_app::history(&path))
}

/// xlsx を `.sier` に保存する（＝リビジョンの追加）。
#[tauri::command]
fn save_xlsx(sier: PathBuf, xlsx: PathBuf, message: String) -> Answer<Saved> {
    fail(sier_app::save(&sier, &xlsx, &message))
}

/// 版を履歴なしの xlsx として書き出す。
#[tauri::command]
fn export_xlsx(sier: PathBuf, revision: Option<i64>, output: PathBuf) -> Answer<i64> {
    fail(sier_app::export(&sier, revision, &output))
}

/// 画面での編集を保存する（`.sier` なら新しい版、xlsx ならそのファイルを書き換える）。
#[tauri::command]
fn save_edits(path: PathBuf, edits: Vec<CellEdit>, message: String) -> Answer<SaveResult> {
    fail(sier_app::save_edits(&path, &edits, &message))
}

/// xlsx の履歴を取り始める（同じ場所に `.sier` を作る）。
#[tauri::command]
fn start_history(xlsx: PathBuf) -> Answer<Opened> {
    let (sier, _saved) = fail(sier_app::start_history(&xlsx))?;
    fail(sier_app::open(&sier))
}

/// `.sier` を新しく作るときの既定のファイル名（同じ名前の xlsx から作る想定）。
#[tauri::command]
fn sier_path_for(xlsx: PathBuf) -> String {
    sier_file_name(&xlsx).display().to_string()
}

fn sier_file_name(xlsx: &Path) -> PathBuf {
    xlsx.with_extension("sier")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            open_book,
            open_revision,
            history,
            save_xlsx,
            save_edits,
            start_history,
            export_xlsx,
            sier_path_for
        ])
        .run(tauri::generate_context!())
        .expect("アプリの起動に失敗しました");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sier_name_replaces_the_extension() {
        assert_eq!(
            sier_file_name(Path::new("/tmp/基本設計書.xlsx")),
            PathBuf::from("/tmp/基本設計書.sier")
        );
    }
}
