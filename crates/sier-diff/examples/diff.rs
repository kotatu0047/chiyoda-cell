//! 2 つの xlsx の差分を、HTML と JSON で書き出す。
//!
//! ```text
//! cargo run -p sier-diff --example diff -- samples/diff-before.xlsx samples/diff-after.xlsx test-output/diff
//! # → test-output/diff.html と test-output/diff.json
//! ```

use std::fmt::Write as _;

use sier_diff::diff::{LineDiff, SheetDiff, WorkbookDiff};
use sier_diff::diff_files;
use sier_ooxml::Package;

/// 変更のない行を、この数より多く続けてはそのまま出さず、まとめて省略する。
const CONTEXT: usize = 2;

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
    std::fs::write(format!("{output}.html"), html(&diff, before, after))?;

    let s = &diff.summary;
    println!(
        "追加 {} 行、削除 {} 行、変更 {} 行（セル {} 個）",
        s.added_lines, s.removed_lines, s.changed_lines, s.changed_cells
    );
    Ok(())
}

fn html(diff: &WorkbookDiff, before: &str, after: &str) -> String {
    let s = &diff.summary;
    let mut out = format!(
        r#"<!doctype html><meta charset="utf-8"><title>差分</title><style>
body{{margin:0;font-family:'Yu Gothic UI','Meiryo',sans-serif;font-size:14px;color:#111}}
header{{padding:10px 16px;background:#f6f8fa;border-bottom:1px solid #d0d7de}}
h1{{font-size:16px;margin:0 0 4px}}
h2{{font-size:14px;margin:20px 16px 6px}}
table{{border-collapse:collapse;width:calc(100% - 32px);margin:0 16px}}
td{{padding:2px 6px;vertical-align:top;font-family:'Consolas','Yu Gothic UI',monospace;white-space:pre-wrap}}
td.num{{width:40px;text-align:right;color:#8c959f;user-select:none;font-size:12px}}
tr.insert{{background:#e6ffec}} tr.delete{{background:#ffebe9}} tr.replace{{background:#fff8c5}}
tr.skip td{{color:#8c959f;font-size:12px;background:#fafafa}}
ins{{background:#abf2bc;text-decoration:none}} del{{background:#ffc9c4}}
.tab{{color:#bbb}} .badge{{font-size:12px;color:#57606a}}
</style><header><h1>差分: {} → {}</h1><div class="badge">追加 {} 行 ／ 削除 {} 行 ／ 変更 {} 行（セル {} 個）</div></header>"#,
        escape(before),
        escape(after),
        s.added_lines,
        s.removed_lines,
        s.changed_lines,
        s.changed_cells
    );

    for sheet in &diff.sheets {
        let label = match sheet.status {
            "added" => "（この版で追加）",
            "removed" => "（この版で削除）",
            _ => "",
        };
        let _ = write!(out, "<h2>{}{label}</h2><table>", escape(&sheet.name));
        write_lines(&mut out, sheet);
        out.push_str("</table>");
    }
    out
}

fn write_lines(out: &mut String, sheet: &SheetDiff) {
    let changed: Vec<usize> = sheet
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != "equal")
        .map(|(i, _)| i)
        .collect();
    if changed.is_empty() {
        out.push_str(r#"<tr class="skip"><td colspan="3">変更はありません</td></tr>"#);
        return;
    }

    // 変更のある行の前後だけを表示する
    let shown: Vec<bool> = (0..sheet.lines.len())
        .map(|i| changed.iter().any(|c| i.abs_diff(*c) <= CONTEXT))
        .collect();

    let mut skipped = 0;
    for (i, line) in sheet.lines.iter().enumerate() {
        if !shown[i] {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            let _ = write!(
                out,
                r#"<tr class="skip"><td colspan="3">… 変更のない {skipped} 行を省略 …</td></tr>"#
            );
            skipped = 0;
        }
        write_line(out, line);
    }
    if skipped > 0 {
        let _ = write!(
            out,
            r#"<tr class="skip"><td colspan="3">… 変更のない {skipped} 行を省略 …</td></tr>"#
        );
    }
}

fn write_line(out: &mut String, line: &LineDiff) {
    let row = |r: Option<u32>| r.map_or_else(String::new, |r| (r + 1).to_string());
    let mut body = String::new();
    for segment in &line.segments {
        let text = show_tabs(&escape(&segment.text));
        match segment.change {
            "insert" => {
                let _ = write!(body, "<ins>{text}</ins>");
            }
            "delete" => {
                let _ = write!(body, "<del>{text}</del>");
            }
            _ => body.push_str(&text),
        }
    }
    let _ = write!(
        out,
        r#"<tr class="{}"><td class="num">{}</td><td class="num">{}</td><td>{body}</td></tr>"#,
        line.kind,
        row(line.old_row),
        row(line.new_row),
    );
}

/// タブは薄い記号で見せる（列の区切りが分かるように）。
fn show_tabs(text: &str) -> String {
    text.replace('\t', r#"<span class="tab"> ⇥ </span>"#)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
