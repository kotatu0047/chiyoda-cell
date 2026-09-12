//! 同期フォルダの見張り（計画書 §7.2）。
//!
//! OneDrive などがファイルを置き換えると、こちらが開いている内容は古くなる。
//! また、同時に編集されていた場合は競合コピーが現れる。どちらもフォルダを見ていれば気づける。

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use serde::Serialize;

use crate::conflict::{ConflictCopy, detect};
use crate::{Error, Result};

/// 見張っていて気づいたこと。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    /// 開いているファイル自体が、外から書き換えられた（同期で新しい内容が来た）
    FileChanged { path: PathBuf },
    /// 開いているファイルが消えた・移動した
    FileRemoved { path: PathBuf },
    /// 競合コピーが現れた
    ConflictAppeared { copy: ConflictCopy },
}

/// 見張りを止めるための持ち手。これを捨てると見張りも終わる。
pub struct Watch {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// `file` のあるフォルダを見張る。
///
/// 同期サービスは短い間に何度もファイルを触るので、少し待ってからまとめて知らせる。
pub fn watch_file(file: &Path, on_change: impl Fn(Change) + Send + 'static) -> Result<Watch> {
    let file = file.to_path_buf();
    let folder = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();

    let mut debouncer = new_debouncer(
        Duration::from_millis(700),
        None,
        move |result: DebounceEventResult| {
            let Ok(events) = result else { return };
            for change in changes_in(&file, events.into_iter().map(|e| e.event)) {
                on_change(change);
            }
        },
    )
    .map_err(to_error)?;
    debouncer
        .watch(&folder, RecursiveMode::NonRecursive)
        .map_err(to_error)?;

    Ok(Watch {
        _debouncer: debouncer,
    })
}

/// 起きた出来事を、意味のある変化だけに絞る。
fn changes_in(file: &Path, events: impl Iterator<Item = Event>) -> Vec<Change> {
    let mut changes = Vec::new();
    for event in events {
        for path in &event.paths {
            if path == file {
                let change = match event.kind {
                    EventKind::Remove(_) => Change::FileRemoved { path: path.clone() },
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        Change::FileChanged { path: path.clone() }
                    }
                    _ => continue,
                };
                push_once(&mut changes, change);
                continue;
            }

            if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                continue;
            }
            if let Some(copy) = detect(path)
                && copy.original == file
                && path.exists()
            {
                push_once(&mut changes, Change::ConflictAppeared { copy });
            }
        }
    }
    changes
}

fn push_once(changes: &mut Vec<Change>, change: Change) {
    if !changes.contains(&change) {
        changes.push(change);
    }
}

fn to_error(error: notify::Error) -> Error {
    Error::Watch(error.to_string())
}

/// 見張りを別のスレッドで使わない場合に、変化を受け取るための入れ物。
pub fn channel() -> (mpsc::Sender<Change>, mpsc::Receiver<Change>) {
    mpsc::channel()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::RecvTimeoutError;

    use super::*;

    /// 実際にファイルを作って、気づけるかを見る。
    #[test]
    fn notices_a_conflict_copy_and_changes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("設計書.sier");
        std::fs::write(&file, b"first").unwrap();

        let (sender, receiver) = channel();
        let _watch = watch_file(&file, move |change| {
            let _ = sender.send(change);
        })
        .unwrap();

        std::fs::write(dir.path().join("設計書 (PC2 の競合コピー).sier"), b"x").unwrap();
        std::fs::write(&file, b"second").unwrap();

        let mut seen = Vec::new();
        loop {
            match receiver.recv_timeout(Duration::from_secs(10)) {
                Ok(change) => {
                    seen.push(change);
                    if seen.len() >= 2 {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        assert!(
            seen.iter()
                .any(|c| matches!(c, Change::ConflictAppeared { .. })),
            "競合コピーに気づいていない: {seen:?}"
        );
        assert!(
            seen.iter().any(|c| matches!(c, Change::FileChanged { .. })),
            "ファイルの変更に気づいていない: {seen:?}"
        );
    }
}
