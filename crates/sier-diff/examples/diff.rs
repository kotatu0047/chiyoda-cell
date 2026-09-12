//! 2 つの xlsx の差分を、HTML と JSON で書き出す。
//!
//! ```text
//! cargo run -p sier-diff --example diff -- samples/diff-before.xlsx samples/diff-after.xlsx test-output/diff
//! # → test-output/diff.html と test-output/diff.json
//! ```

use sier_diff::{diff_files, render_html};
use sier_ooxml::Package;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [before, after, output] = args.as_slice() else {
        eprintln!("使い方: diff <古い版.xlsx> <新しい版.xlsx> <出力先（拡張子なし）>");
        std::process::exit(1);
    };

    let old = Package::from_bytes(std::fs::read(before)?)?;
    let new = Package::from_bytes(std::fs::read(after)?)?;
    let diff = diff_files(&old, &new)?;

    if let Some(parent) = std::path::Path::new(output).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(format!("{output}.json"), serde_json::to_string(&diff)?)?;
    std::fs::write(format!("{output}.html"), render_html(&diff, before, after))?;

    let s = &diff.summary;
    println!(
        "追加 {} 行、削除 {} 行、変更 {} 行（セル {} 個）",
        s.added_lines, s.removed_lines, s.changed_lines, s.changed_cells
    );
    Ok(())
}
