//! 版どうしの差分を、人が読める形で出す（計画書 §8）。
//!
//! セルの構造ではなく、正規化したテキストを比べるのが要点（§8.1）。
//! - xlsx から正規化テキストを作るのが [`canonical`]
//! - 正規化テキストどうしを比べるのが [`diff`]
//! - 差分を人が読む HTML にするのが [`html`]

pub mod canonical;
pub mod diff;
pub mod html;

pub use canonical::{CanonicalSheet, canonical_workbook};
pub use diff::{ChangedCell, SheetDiff, WorkbookDiff, diff_workbooks};
pub use html::render_html;

use sier_ooxml::{Package, Result};

/// 2 つの xlsx を比べる。
pub fn diff_files(before: &Package, after: &Package) -> Result<WorkbookDiff> {
    let old = canonical_workbook(before)?;
    let new = canonical_workbook(after)?;
    Ok(diff_workbooks(&old, &new))
}
