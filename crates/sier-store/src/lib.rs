//! `.sier` ファイル — 文書と履歴を 1 つに収めた単一ファイル（計画書 §6.1）。
//!
//! 中身は SQLite で、xlsx のパーツを内容で名前付けして（ハッシュで）貯める。同じ内容のパーツは
//! 版をまたいで共有されるので、保存のたびにブック全体を複製することにはならない。
//!
//! - 保存＝リビジョンの追加（[`Store::commit`]）
//! - 版をさかのぼって取り出す（[`Store::package`]）
//! - 客提出用の xlsx は履歴なしの現時点スナップショット（[`Store::export_xlsx`]）

mod atomic;
mod error;
mod store;

pub use atomic::write_atomic;
pub use error::{Error, Result};
pub use store::{Commit, Event, Revision, Store, default_author, format_time};
