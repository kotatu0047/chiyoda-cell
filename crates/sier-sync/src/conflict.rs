//! 競合コピーの見分け方（計画書 §7.1）。
//!
//! OneDrive・Dropbox・Box などは、同じファイルが同時に更新されると別名でコピーを作る。
//! その名前の付け方はサービスごとに違うので、代表的な形をここにまとめる。

use std::path::{Path, PathBuf};

use serde::Serialize;

/// 競合コピーだと分かったファイル。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictCopy {
    /// 競合コピー自身
    pub path: PathBuf,
    /// もとのファイル（同じフォルダにある想定）
    pub original: PathBuf,
    /// 誰の・どの端末のコピーか（名前から分かる範囲）
    pub label: String,
    /// 名前に「競合コピー」と書いてあるか。`false` は `もとの名前-端末名` の形で、
    /// ただのファイル名との区別が付きにくいので、自動マージの前に確認する
    pub explicit: bool,
}

/// ファイル名が競合コピーの形をしているか調べる。
///
/// 対応している形:
/// - `基本設計書 (山田のPC の競合コピー).sier`（OneDrive 日本語）
/// - `基本設計書 (山田 の競合コピー 2026-09-12).sier`（Dropbox 日本語）
/// - `基本設計書 (Yamada's conflicted copy 2026-09-12).sier`（Dropbox 英語）
/// - `基本設計書-PC1.sier`（OneDrive の新しい形。末尾が `-端末名`）
pub fn detect(path: &Path) -> Option<ConflictCopy> {
    let stem = path.file_stem()?.to_str()?;
    let extension = path.extension()?.to_str()?;
    let (base, label, explicit) = split_conflict_name(stem)?;
    let original = path.with_file_name(format!("{base}.{extension}"));
    Some(ConflictCopy {
        path: path.to_path_buf(),
        original,
        label,
        explicit,
    })
}

/// ファイル名（拡張子なし）を、もとの名前と「誰のコピーか」に分ける。
fn split_conflict_name(stem: &str) -> Option<(String, String, bool)> {
    // 括弧の中に目印がある形
    if let Some(open) = stem.rfind(['(', '（'])
        && stem.ends_with([')', '）'])
    {
        let inside = &stem[open + stem[open..].chars().next()?.len_utf8()..stem.len() - 1];
        let is_conflict = inside.contains("競合コピー") || inside.contains("conflicted copy");
        if is_conflict {
            let base = stem[..open].trim_end().to_owned();
            if !base.is_empty() {
                return Some((base, inside.trim().to_owned(), true));
            }
        }
        return None;
    }

    // `もとの名前-端末名` の形（OneDrive）。端末名に区切りが無いものだけを見る
    if let Some((base, host)) = stem.rsplit_once('-')
        && !base.is_empty()
        && !host.is_empty()
        && !host.contains(' ')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Some((base.to_owned(), host.to_owned(), false));
    }
    None
}

/// フォルダの中から、`original` に対する競合コピーを探す。
pub fn find_for(original: &Path) -> std::io::Result<Vec<ConflictCopy>> {
    let directory = original.parent().unwrap_or(Path::new("."));
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path == original {
            continue;
        }
        if let Some(copy) = detect(&path)
            && copy.original == original
        {
            found.push(copy);
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect_name(name: &str) -> Option<(String, String)> {
        let copy = detect(Path::new("/共有/").join(name).as_path())?;
        Some((
            copy.original.file_name()?.to_string_lossy().into_owned(),
            copy.label,
        ))
    }

    #[test]
    fn onedrive_and_dropbox_names() {
        assert_eq!(
            detect_name("基本設計書 (山田のPC の競合コピー).sier"),
            Some(("基本設計書.sier".into(), "山田のPC の競合コピー".into()))
        );
        assert_eq!(
            detect_name("基本設計書 (山田 の競合コピー 2026-09-12).sier"),
            Some((
                "基本設計書.sier".into(),
                "山田 の競合コピー 2026-09-12".into()
            ))
        );
        assert_eq!(
            detect_name("Design (Yamada's conflicted copy 2026-09-12).sier"),
            Some((
                "Design.sier".into(),
                "Yamada's conflicted copy 2026-09-12".into()
            ))
        );
        assert_eq!(
            detect_name("基本設計書-PC1.sier"),
            Some(("基本設計書.sier".into(), "PC1".into()))
        );
    }

    #[test]
    fn ordinary_names_are_not_conflict_copies() {
        assert_eq!(detect_name("基本設計書.sier"), None);
        assert_eq!(detect_name("基本設計書 (最終版).sier"), None);
        // 日付や版番号を付けただけの名前は、端末名と紛らわしいので対象外にする
        assert_eq!(detect_name("設計書 - コピー.sier"), None);
    }

    #[test]
    fn finds_copies_next_to_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("設計書.sier");
        std::fs::write(&original, b"x").unwrap();
        std::fs::write(dir.path().join("設計書 (PC1 の競合コピー).sier"), b"x").unwrap();
        std::fs::write(dir.path().join("別の資料.sier"), b"x").unwrap();

        let found = find_for(&original).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "PC1 の競合コピー");
    }
}
