//! `.sier`（履歴つきファイル）を扱う簡単なコマンド。
//!
//! ```text
//! cargo run -p sier-store --example sier -- save  作業.sier samples/diff-before.xlsx 初版
//! cargo run -p sier-store --example sier -- log   作業.sier
//! cargo run -p sier-store --example sier -- export 作業.sier 2 test-output/提出用.xlsx
//! cargo run -p sier-store --example sier -- diff  作業.sier 1 2 test-output/diff
//! ```

use std::path::Path;

use sier_diff::{canonical_workbook, diff_workbooks, render_html};
use sier_ooxml::Package;
use sier_store::{Store, default_author, write_atomic};

fn main() {
    if let Err(e) = run() {
        eprintln!("エラー: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = args.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["save", sier, xlsx, message @ ..] => save(sier, xlsx, &message.join(" ")),
        ["log", sier] => log(sier),
        ["export", sier, revision, output] => export(sier, revision.parse()?, output),
        ["diff", sier, old, new, output] => diff(sier, old.parse()?, new.parse()?, output),
        _ => {
            eprintln!(
                "使い方:
  save   <ファイル.sier> <取り込む.xlsx> [メッセージ]   保存（＝リビジョンの追加）
  log    <ファイル.sier>                                 履歴の一覧
  export <ファイル.sier> <リビジョン> <出力.xlsx>        その版を xlsx で書き出す（履歴なし）
  diff   <ファイル.sier> <古い版> <新しい版> <出力先>    版どうしの差分（HTML と JSON）"
            );
            std::process::exit(2);
        }
    }
}

fn save(sier: &str, xlsx: &str, message: &str) -> Result<(), Box<dyn std::error::Error>> {
    let package = Package::from_bytes(std::fs::read(xlsx)?)?;
    let mut store = Store::open_or_create(sier)?;
    let author = default_author();
    let commit = store.commit(&package, &author, message)?;
    let revision = commit.revision();

    if commit.is_new() {
        store.record_event(Some(revision.id), "import", &format!("{xlsx} を取り込み"))?;
        println!(
            "リビジョン {} を保存しました（{} 個のパーツ、{author}）",
            revision.id, revision.part_count
        );
    } else {
        println!(
            "内容が前回（リビジョン {}）と同じなので、保存しませんでした",
            revision.id
        );
    }
    Ok(())
}

fn log(sier: &str) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open(sier)?;
    let revisions = store.log()?;
    if revisions.is_empty() {
        println!("履歴はまだありません");
        return Ok(());
    }
    println!(
        "{:>4}  {:<20}  {:<10}  {:>9}  内容",
        "版", "日時", "作成者", "サイズ"
    );
    for r in &revisions {
        println!(
            "{:>4}  {:<20}  {:<10}  {:>9}  {}",
            r.id,
            r.created_at,
            r.author,
            format_size(r.size),
            r.message
        );
    }
    Ok(())
}

fn export(sier: &str, revision: i64, output: &str) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open(sier)?;
    let bytes = store.export_xlsx(revision)?;
    write_atomic(Path::new(output), &bytes)?;
    store.record_event(Some(revision), "export", output)?;
    println!("リビジョン {revision} を {output} に書き出しました（履歴なし）");
    Ok(())
}

fn diff(sier: &str, old: i64, new: i64, output: &str) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open(sier)?;
    let before = canonical_workbook(&store.package(old)?)?;
    let after = canonical_workbook(&store.package(new)?)?;
    let diff = diff_workbooks(&before, &after);

    if let Some(parent) = Path::new(output).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        format!("{output}.json"),
        serde_json::to_string(&diff).map_err(|e| e.to_string())?,
    )?;

    std::fs::write(
        format!("{output}.html"),
        render_html(
            &diff,
            &format!("リビジョン {old}"),
            &format!("リビジョン {new}"),
        ),
    )?;

    let s = &diff.summary;
    println!(
        "リビジョン {old} → {new}: 追加 {} 行、削除 {} 行、変更 {} 行（セル {} 個）",
        s.added_lines, s.removed_lines, s.changed_lines, s.changed_cells
    );
    println!("{output}.html に書き出しました");
    Ok(())
}

fn format_size(bytes: i64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
