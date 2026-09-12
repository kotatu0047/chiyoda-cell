//! フォルダの中身を見る（計画書 §4.1 の Explorer メタファ）。
//!
//! ユーザーに見せたいのは「フォルダにあるファイル」であって、履歴やリポジトリではない。
//! ここでは、同じフォルダにある `.sier` と xlsx を、版の数や最後に保存した人といっしょに並べる。
//! 競合コピーは、もとのファイルの下にぶら下げて見せられるよう、目印を付けておく。

use std::path::{Path, PathBuf};

use serde::Serialize;
use sier_store::Store;

use crate::Result;

/// フォルダの中の 1 つのファイル。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    /// 画面に出す名前（拡張子つき）
    pub name: String,
    /// `sier`（履歴つき）か `xlsx`
    pub kind: &'static str,
    pub size: u64,
    /// 最後に書き換えられた時刻（ISO 8601）
    pub modified: String,
    /// 競合コピーなら、もとのファイルの名前
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict_of: Option<String>,
    /// 競合コピーの見出し（誰の・どの端末のものか）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict_label: Option<String>,
    /// `.sier` なら版の数
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revisions: Option<usize>,
    /// `.sier` なら最後に保存した人と、そのメモ
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// 読めなかった理由（壊れている `.sier` など）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// フォルダの中身。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub path: String,
    pub name: String,
    /// 1 つ上のフォルダ（あれば）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub files: Vec<FileEntry>,
}

/// フォルダ（またはその中のファイル）を指して、中身の一覧を作る。
///
/// 並びは「名前順。ただし競合コピーは、もとのファイルのすぐ後ろ」。
pub fn browse(target: &Path) -> Result<Folder> {
    let folder = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent().unwrap_or(Path::new(".")).to_path_buf()
    };

    let mut files = Vec::new();
    for entry in std::fs::read_dir(&folder)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        if let Some(file) = describe(&path) {
            files.push(file);
        }
    }
    files.sort_by(sort_key);

    Ok(Folder {
        path: folder.display().to_string(),
        name: folder.file_name().map_or_else(
            || folder.display().to_string(),
            |n| n.to_string_lossy().into(),
        ),
        parent: folder.parent().map(|p| p.display().to_string()),
        files,
    })
}

/// 1 つのファイルを調べる。開けるファイル（`.sier` と xlsx）だけを返す。
fn describe(path: &Path) -> Option<FileEntry> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match extension.as_str() {
        "sier" => "sier",
        "xlsx" => "xlsx",
        _ => return None,
    };
    // Excel が開いている間の一時ファイル（`~$...`）は見せない
    let name = path.file_name()?.to_string_lossy().into_owned();
    if name.starts_with("~$") {
        return None;
    }

    let metadata = std::fs::metadata(path).ok()?;
    // `もとの名前-端末名` の形は、ふつうのファイル名とも見分けが付かない。
    // もとのファイルが同じフォルダに無ければ、競合コピーとは見なさない。
    let conflict =
        sier_sync::conflict::detect(path).filter(|copy| copy.explicit || copy.original.exists());
    let mut entry = FileEntry {
        path: path.display().to_string(),
        name,
        kind,
        size: metadata.len(),
        modified: modified_at(&metadata),
        conflict_of: conflict
            .as_ref()
            .map(|c| file_name(&c.original).unwrap_or_default()),
        conflict_label: conflict.as_ref().map(|c| c.label.clone()),
        revisions: None,
        author: None,
        message: None,
        problem: None,
    };

    if kind == "sier" {
        match summarize(path) {
            Ok((revisions, author, message)) => {
                entry.revisions = Some(revisions);
                entry.author = author;
                entry.message = message;
            }
            Err(error) => entry.problem = Some(error.to_string()),
        }
    }
    Some(entry)
}

/// `.sier` の版の数と、最後の版の保存者・メモ。
fn summarize(path: &Path) -> Result<(usize, Option<String>, Option<String>)> {
    let store = Store::open(path)?;
    let revisions = store.log()?;
    let head = revisions.first();
    Ok((
        revisions.len(),
        head.map(|r| r.author.clone()),
        head.map(|r| r.message.clone()),
    ))
}

/// 名前順。競合コピーは、もとのファイルの直後に置く。
fn sort_key(a: &FileEntry, b: &FileEntry) -> std::cmp::Ordering {
    let key = |file: &FileEntry| {
        let base = file
            .conflict_of
            .clone()
            .unwrap_or_else(|| file.name.clone());
        // もとのファイルが先、その後ろに競合コピー
        (base, file.conflict_of.is_some(), file.name.clone())
    };
    key(a).cmp(&key(b))
}

fn file_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

/// 更新時刻を ISO 8601（UTC）にする。読めなければ空文字。
fn modified_at(metadata: &std::fs::Metadata) -> String {
    metadata
        .modified()
        .ok()
        .map(sier_store::format_time)
        .unwrap_or_default()
}

/// ファイルを複製する（Explorer の「コピー」＝ 履歴ごとの複製）。
///
/// 計画書 §4.1 の対応表では `clone` にあたる。`.sier` なら履歴も丸ごと付いてくる。
/// 同じ名前があれば `… のコピー (2)` のように番号を付ける。
pub fn duplicate(file: &Path) -> Result<PathBuf> {
    let stem = file
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let extension = file
        .extension()
        .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));

    for number in 1..1000 {
        let suffix = if number == 1 {
            " のコピー".to_owned()
        } else {
            format!(" のコピー ({number})")
        };
        let target = file.with_file_name(format!("{stem}{suffix}{extension}"));
        if !target.exists() {
            std::fs::copy(file, &target)?;
            return Ok(target);
        }
    }
    Err(crate::Error::NotFound(format!(
        "{} の複製を作れませんでした（同じ名前が多すぎます）",
        file.display()
    )))
}

/// 開いているファイルと同じフォルダ。
pub fn folder_of(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new(".")).to_path_buf()
}
