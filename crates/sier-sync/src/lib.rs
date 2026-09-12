//! 同期フォルダでの共同作業（計画書 §7・§8）。
//!
//! - 競合コピー（`基本設計書 (PC1 の競合コピー).sier`）を見つけるのが [`conflict`]
//! - 共通の祖先を挟んで 3 つの版を比べ、取り込めるものを取り込むのが [`merge`]
//! - フォルダを見張って、競合コピーや外からの書き換えに気づくのが [`watch`]

pub mod conflict;
pub mod merge;
pub mod watch;

pub use conflict::{ConflictCopy, detect, find_for};
pub use merge::{CellConflict, MergePlan, Resolution};
pub use watch::{Change, Watch, watch_file};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O エラー: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Ooxml(#[from] sier_ooxml::Error),

    #[error("{0}")]
    Store(#[from] sier_store::Error),

    #[error("フォルダを見張れません: {0}")]
    Watch(String),

    #[error("履歴がありません")]
    NoRevisions,
}
