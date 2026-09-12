//! 共有フォルダとのやり取り（計画書 §4.1・§7.4）。
//!
//! ユーザーには「送る」「受け取る」としか見せない。中でやっているのは、
//! 履歴を見比べて、追い越せるならファイルごと差し替え、分かれていればマージすること。

use std::path::{Path, PathBuf};

use serde::Serialize;
use sier_store::Store;

use crate::{Error, MergePlan, Result, merge_plan};

/// 送る・受け取るの結果。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ShareResult {
    /// そのまま置けた（相手は自分より古かった）
    Copied { path: String },
    /// 相手の内容の方が新しいので、こちらは何もしていない
    AlreadyUpToDate,
    /// 双方が変更していて、取り込みが要る
    NeedsMerge {
        theirs: String,
        plan: Box<MergePlan>,
    },
}

/// 共有フォルダへ送る（上書き保存 ＝ `push` 相当）。
pub fn push(sier: &Path, destination: &Path) -> Result<ShareResult> {
    let target = target_path(sier, destination);
    if !target.exists() {
        copy_file(sier, &target)?;
        return Ok(ShareResult::Copied {
            path: target.display().to_string(),
        });
    }

    let ours = Store::open(sier)?;
    let theirs = Store::open(&target)?;
    let their_head = theirs.head()?.ok_or(Error::NoRevisions)?;
    let our_head = ours.head()?.ok_or(Error::NoRevisions)?;

    if ours.has_fingerprint(&theirs.fingerprint(their_head.id)?)? {
        // 相手の内容は自分の履歴に含まれている（自分の方が進んでいる）ので置き換えてよい
        copy_file(sier, &target)?;
        return Ok(ShareResult::Copied {
            path: target.display().to_string(),
        });
    }
    if theirs.has_fingerprint(&ours.fingerprint(our_head.id)?)? {
        return Ok(ShareResult::AlreadyUpToDate);
    }

    Ok(ShareResult::NeedsMerge {
        theirs: target.display().to_string(),
        plan: Box::new(merge_plan(sier, &target)?),
    })
}

/// 共有フォルダから受け取る（取り込み ＝ `pull` 相当）。
pub fn pull(sier: &Path, source: &Path) -> Result<ShareResult> {
    let source = target_path(sier, source);
    if !source.exists() {
        return Err(Error::NotFound(source.display().to_string()));
    }
    if !sier.exists() {
        copy_file(&source, sier)?;
        return Ok(ShareResult::Copied {
            path: sier.display().to_string(),
        });
    }

    let ours = Store::open(sier)?;
    let theirs = Store::open(&source)?;
    let our_head = ours.head()?.ok_or(Error::NoRevisions)?;
    let their_head = theirs.head()?.ok_or(Error::NoRevisions)?;

    if ours.has_fingerprint(&theirs.fingerprint(their_head.id)?)? {
        return Ok(ShareResult::AlreadyUpToDate);
    }
    if theirs.has_fingerprint(&ours.fingerprint(our_head.id)?)? {
        // 自分の内容は相手の履歴に含まれている（相手の方が進んでいる）
        copy_file(&source, sier)?;
        return Ok(ShareResult::Copied {
            path: sier.display().to_string(),
        });
    }

    Ok(ShareResult::NeedsMerge {
        theirs: source.display().to_string(),
        plan: Box::new(merge_plan(sier, &source)?),
    })
}

/// 送り先・受け取り元がフォルダなら、同じファイル名を足す。
fn target_path(sier: &Path, other: &Path) -> PathBuf {
    if other.is_dir() {
        match sier.file_name() {
            Some(name) => other.join(name),
            None => other.to_path_buf(),
        }
    } else {
        other.to_path_buf()
    }
}

/// 途中で切れた中身を残さないよう、一時ファイル経由で置き換える。
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let bytes = std::fs::read(from)?;
    sier_store::write_atomic(to, &bytes)?;
    Ok(())
}
