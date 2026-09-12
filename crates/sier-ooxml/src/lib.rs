//! xlsx（Open XML）の読み書き。
//!
//! 計画書 §6.2 の保持型ラウンドトリップを担う。
//! - [`Package`]: zip コンテナ。変更していないパーツは圧縮済みのまま書き戻す
//! - [`Workbook`] / [`Worksheet`]: シート一覧・列幅・行高・セルの値など（読み取りのみ）
//! - セルの書式（フォント・塗り・罫線・配置・表示形式）は [`styles`]
//! - [`drawing`] / [`geometry`]: 図形・画像と、その形の計算（読み取りのみ）

pub mod color;
pub mod drawing;
pub mod drawing_edit;
pub mod edit;
mod error;
pub mod geometry;
mod package;
pub mod references;
pub mod rels;
pub mod sheet_edit;
pub mod structure;
pub mod style_write;
pub mod styles;
pub mod theme;
pub mod units;
pub mod workbook;
pub mod workbook_edit;
pub mod worksheet;
mod xml;

pub use drawing::Drawing;
pub use error::{Error, Result};
pub use package::{MAX_PART_SIZE, Package};
pub use theme::Theme;
pub use workbook::Workbook;
pub use worksheet::Worksheet;
