//! 版どうしの差分。正規化テキストの行を比べ、変わった行の中は文字単位で比べる。

use serde::Serialize;
use similar::{ChangeTag, TextDiff};

use crate::canonical::{CanonicalLine, CanonicalSheet};

#[derive(Debug, Clone, Serialize)]
pub struct WorkbookDiff {
    pub sheets: Vec<SheetDiff>,
    pub summary: Summary,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub added_lines: usize,
    pub removed_lines: usize,
    pub changed_lines: usize,
    pub changed_cells: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetDiff {
    pub name: String,
    /// `common`（両方にある） / `added`（新しい版だけ） / `removed`（古い版だけ）
    pub status: &'static str,
    pub lines: Vec<LineDiff>,
    /// 新しい版のどのセルが変わったか（グリッド上での色付け用）
    pub changed_cells: Vec<ChangedCell>,
    /// 新しい版では消えている、古い版の行番号
    pub removed_rows: Vec<u32>,
    pub summary: Summary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedCell {
    /// 新しい版での行（0 始まり）
    pub row: u32,
    pub col: u32,
    /// `changed`（書き換え） / `added`（行ごと追加）
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDiff {
    /// `equal` / `insert` / `delete` / `replace`
    pub kind: &'static str,
    /// もとの行番号（0 始まり）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_row: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_row: Option<u32>,
    /// 行の中身を、変わった部分で区切ったもの
    pub segments: Vec<Segment>,
    /// どのセルが変わったか
    pub cells: Vec<CellChange>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Segment {
    pub text: String,
    /// `equal` / `insert` / `delete`
    pub change: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellChange {
    pub col: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// 2 つの版を比べる。シートは名前で対応づける。
pub fn diff_workbooks(before: &[CanonicalSheet], after: &[CanonicalSheet]) -> WorkbookDiff {
    let mut sheets = Vec::new();

    for old in before {
        match after.iter().find(|s| s.name == old.name) {
            Some(new) => sheets.push(diff_sheet(&old.name, "common", &old.lines, &new.lines)),
            None => sheets.push(diff_sheet(&old.name, "removed", &old.lines, &[])),
        }
    }
    for new in after {
        if !before.iter().any(|s| s.name == new.name) {
            sheets.push(diff_sheet(&new.name, "added", &[], &new.lines));
        }
    }

    let summary = sheets.iter().fold(Summary::default(), |mut acc, s| {
        acc.added_lines += s.summary.added_lines;
        acc.removed_lines += s.summary.removed_lines;
        acc.changed_lines += s.summary.changed_lines;
        acc.changed_cells += s.summary.changed_cells;
        acc
    });
    WorkbookDiff { sheets, summary }
}

fn diff_sheet(
    name: &str,
    status: &'static str,
    old: &[CanonicalLine],
    new: &[CanonicalLine],
) -> SheetDiff {
    let old_texts: Vec<&str> = old.iter().map(|l| l.text.as_str()).collect();
    let new_texts: Vec<&str> = new.iter().map(|l| l.text.as_str()).collect();
    let diff = TextDiff::from_slices(&old_texts, &new_texts);

    let mut lines = Vec::new();
    let mut changed_cells = Vec::new();
    let mut removed_rows = Vec::new();
    let mut summary = Summary::default();
    for op in diff.ops() {
        let (old_range, new_range) = (op.old_range(), op.new_range());
        match op.tag() {
            similar::DiffTag::Equal => {
                for (o, n) in old_range.zip(new_range) {
                    lines.push(equal_line(&old[o], &new[n]));
                }
            }
            similar::DiffTag::Delete => {
                for line in &old[old_range] {
                    summary.removed_lines += 1;
                    removed_rows.push(line.row);
                    lines.push(whole_line(line, "delete"));
                }
            }
            similar::DiffTag::Insert => {
                for line in &new[new_range] {
                    summary.added_lines += 1;
                    changed_cells.extend(cells_of(line, "added"));
                    lines.push(whole_line(line, "insert"));
                }
            }
            similar::DiffTag::Replace => {
                // 置き換えは、古い行と新しい行を順番に組にして中身を比べる
                let pairs = old_range.len().min(new_range.len());
                for i in 0..pairs {
                    let (o, n) = (&old[old_range.start + i], &new[new_range.start + i]);
                    let line = replaced_line(o, n);
                    summary.changed_lines += 1;
                    summary.changed_cells += line.cells.len();
                    changed_cells.extend(line.cells.iter().filter(|c| c.after.is_some()).map(
                        |c| ChangedCell {
                            row: n.row,
                            col: c.col,
                            kind: "changed",
                        },
                    ));
                    lines.push(line);
                }
                for line in &old[old_range.start + pairs..old_range.end] {
                    summary.removed_lines += 1;
                    removed_rows.push(line.row);
                    lines.push(whole_line(line, "delete"));
                }
                for line in &new[new_range.start + pairs..new_range.end] {
                    summary.added_lines += 1;
                    changed_cells.extend(cells_of(line, "added"));
                    lines.push(whole_line(line, "insert"));
                }
            }
        }
    }

    SheetDiff {
        name: name.to_owned(),
        status,
        lines,
        changed_cells,
        removed_rows,
        summary,
    }
}

fn cells_of(line: &CanonicalLine, kind: &'static str) -> Vec<ChangedCell> {
    line.cells
        .iter()
        .map(|c| ChangedCell {
            row: line.row,
            col: c.col,
            kind,
        })
        .collect()
}

fn equal_line(old: &CanonicalLine, new: &CanonicalLine) -> LineDiff {
    LineDiff {
        kind: "equal",
        old_row: Some(old.row),
        new_row: Some(new.row),
        segments: vec![Segment {
            text: new.text.clone(),
            change: "equal",
        }],
        cells: Vec::new(),
    }
}

fn whole_line(line: &CanonicalLine, kind: &'static str) -> LineDiff {
    let change = if kind == "insert" { "insert" } else { "delete" };
    let (old_row, new_row) = if kind == "insert" {
        (None, Some(line.row))
    } else {
        (Some(line.row), None)
    };
    LineDiff {
        kind,
        old_row,
        new_row,
        segments: vec![Segment {
            text: line.text.clone(),
            change,
        }],
        cells: line
            .cells
            .iter()
            .map(|c| CellChange {
                col: c.col,
                before: (kind == "delete").then(|| c.text.clone()),
                after: (kind == "insert").then(|| c.text.clone()),
            })
            .collect(),
    }
}

fn replaced_line(old: &CanonicalLine, new: &CanonicalLine) -> LineDiff {
    LineDiff {
        kind: "replace",
        old_row: Some(old.row),
        new_row: Some(new.row),
        segments: inline_segments(&old.text, &new.text),
        cells: cell_changes(old, new),
    }
}

/// 行の中を単語単位で比べ、続きの同じ扱いの部分をまとめる。
///
/// 文字単位だと「22:00 → 23:30」のような変更で数字が入り混じって読みにくいので、単語単位にする。
/// 日本語は単語の区切りが無いため、漢字はほぼ 1 文字ずつ、カタカナの連なりは 1 語として扱われる。
fn inline_segments(old: &str, new: &str) -> Vec<Segment> {
    let diff = TextDiff::from_unicode_words(old, new);
    let mut segments: Vec<Segment> = Vec::new();
    for change in diff.iter_all_changes() {
        let kind = match change.tag() {
            ChangeTag::Equal => "equal",
            ChangeTag::Insert => "insert",
            ChangeTag::Delete => "delete",
        };
        match segments.last_mut() {
            Some(last) if last.change == kind => last.text.push_str(change.value()),
            _ => segments.push(Segment {
                text: change.value().to_owned(),
                change: kind,
            }),
        }
    }
    merge_close_changes(segments)
}

/// 変更と変更の間にある短い共通部分（`:` や `/` など）を、変更側に取り込んでまとめる。
///
/// 「22:00 → 23:30」が「22→23」「:」「00→30」と細切れに見えるのを防ぐ。
/// ただしセルの区切り（タブ）をまたぐ場合はまとめない。
fn merge_close_changes(segments: Vec<Segment>) -> Vec<Segment> {
    /// 取り込む共通部分の長さの上限（文字数）
    const BRIDGE: usize = 2;

    let bridgeable = |s: &Segment| {
        s.change == "equal" && !s.text.contains('\t') && s.text.chars().count() <= BRIDGE
    };

    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());
    let mut i = 0;
    while i < segments.len() {
        // 変更で始まり、短い共通部分を挟んで変更が続く範囲を探す
        let mut end = i;
        while end + 2 < segments.len()
            && segments[end].change != "equal"
            && bridgeable(&segments[end + 1])
            && segments[end + 2].change != "equal"
        {
            end += 2;
        }
        if end == i {
            out.push(segments[i].clone());
            i += 1;
            continue;
        }

        // 範囲の中身を、削除側と挿入側にそれぞれ組み立て直す
        let (mut deleted, mut inserted) = (String::new(), String::new());
        for segment in &segments[i..=end] {
            match segment.change {
                "delete" => deleted.push_str(&segment.text),
                "insert" => inserted.push_str(&segment.text),
                _ => {
                    deleted.push_str(&segment.text);
                    inserted.push_str(&segment.text);
                }
            }
        }
        if !deleted.is_empty() {
            out.push(Segment {
                text: deleted,
                change: "delete",
            });
        }
        if !inserted.is_empty() {
            out.push(Segment {
                text: inserted,
                change: "insert",
            });
        }
        i = end + 1;
    }
    out
}

/// 同じ列どうしを比べて、変わったセルを挙げる。
fn cell_changes(old: &CanonicalLine, new: &CanonicalLine) -> Vec<CellChange> {
    let mut columns: Vec<u32> = old.cells.iter().chain(&new.cells).map(|c| c.col).collect();
    columns.sort_unstable();
    columns.dedup();

    let text_at = |line: &CanonicalLine, col: u32| {
        line.cells
            .iter()
            .find(|c| c.col == col)
            .map(|c| c.text.clone())
    };
    columns
        .into_iter()
        .filter_map(|col| {
            let (before, after) = (text_at(old, col), text_at(new, col));
            (before != after).then_some(CellChange { col, before, after })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::{CanonicalCell, CanonicalLine};

    fn line(row: u32, cells: &[(u32, &str)]) -> CanonicalLine {
        CanonicalLine {
            row,
            text: cells.iter().map(|(_, t)| *t).collect::<Vec<_>>().join("\t"),
            cells: cells
                .iter()
                .map(|(col, text)| CanonicalCell {
                    col: *col,
                    text: (*text).to_owned(),
                })
                .collect(),
        }
    }

    fn sheet(name: &str, lines: Vec<CanonicalLine>) -> CanonicalSheet {
        CanonicalSheet {
            name: name.to_owned(),
            lines,
        }
    }

    #[test]
    fn merging_two_cells_shows_only_the_added_separator() {
        // 「お菓子」「100円」を 1 セルに結合して「お菓子：100円」にした場合
        let before = sheet("S", vec![line(0, &[(0, "お菓子"), (1, "100円")])]);
        let after = sheet("S", vec![line(0, &[(0, "お菓子：100円")])]);
        let diff = diff_workbooks(&[before], &[after]);
        let changed = &diff.sheets[0].lines[0];
        assert_eq!(changed.kind, "replace");
        let inserted: String = changed
            .segments
            .iter()
            .filter(|s| s.change == "insert")
            .map(|s| s.text.as_str())
            .collect();
        let deleted: String = changed
            .segments
            .iter()
            .filter(|s| s.change == "delete")
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(inserted, "：");
        assert_eq!(deleted, "\t");
    }

    #[test]
    fn inserted_and_deleted_rows() {
        let before = sheet("S", vec![line(0, &[(0, "A")]), line(1, &[(0, "B")])]);
        let after = sheet(
            "S",
            vec![
                line(0, &[(0, "A")]),
                line(1, &[(0, "X")]),
                line(2, &[(0, "B")]),
            ],
        );
        let diff = diff_workbooks(&[before], &[after]);
        assert_eq!(diff.summary.added_lines, 1);
        assert_eq!(diff.summary.removed_lines, 0);
        assert!(diff.sheets[0].lines.iter().any(|l| l.kind == "insert"));
    }

    #[test]
    fn changed_cells_are_listed() {
        let before = sheet("S", vec![line(3, &[(0, "検索画面"), (2, "100")])]);
        let after = sheet("S", vec![line(3, &[(0, "検索画面（一覧）"), (2, "120")])]);
        let diff = diff_workbooks(&[before], &[after]);
        let cells = &diff.sheets[0].lines[0].cells;
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].before.as_deref(), Some("検索画面"));
        assert_eq!(cells[1].after.as_deref(), Some("120"));
        assert_eq!(diff.summary.changed_cells, 2);
    }

    #[test]
    fn sheets_are_matched_by_name() {
        let before = sheet("旧仕様", vec![line(0, &[(0, "A")])]);
        let after = sheet("備考", vec![line(0, &[(0, "B")])]);
        let diff = diff_workbooks(&[before], &[after]);
        assert_eq!(diff.sheets[0].status, "removed");
        assert_eq!(diff.sheets[1].status, "added");
    }
}
