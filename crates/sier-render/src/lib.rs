//! xlsx の図形・画像を SVG に変換し、Univer に渡す表示用データ（[`View`]）を作る。
//!
//! 図形は Univer の OSS 版では編集できないため、当面は SVG 画像としてシートの上に置いて
//! 読み取り専用で表示する（計画書 §10.3）。

mod grid;
mod preview;
mod svg;
mod text;
mod view;

pub use grid::SheetGrid;
pub use preview::render_preview_html;
pub use view::{BorderSide, Borders, CellStyle, CellView, ImageView, SheetView, View, build_view};
