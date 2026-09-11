//! xlsx（Open XML）の読み書き。
//!
//! 計画書 §6.2 の保持型ラウンドトリップを担う。現段階はパッケージ層（[`Package`]）のみで、
//! セル・書式・結合などの読み取りは今後この上に追加する。

mod error;
mod package;

pub use error::{Error, Result};
pub use package::{MAX_PART_SIZE, Package};
