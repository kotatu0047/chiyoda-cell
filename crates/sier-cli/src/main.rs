//! 千代田セルのコマンド。
//!
//! ```text
//! sier view   samples/shapes-demo.xlsx --out test-output/shapes   # 表示用データと確認用 HTML
//! sier save   作業.sier samples/diff-before.xlsx -m 初版          # 保存（＝リビジョンの追加）
//! sier log    作業.sier                                            # 履歴
//! sier export 作業.sier test-output/提出用.xlsx                    # 履歴なしの xlsx
//! sier diff   作業.sier@1 作業.sier@2 --out test-output/diff       # 版どうしの差分
//! sier app    作業.sier --out test-output/app                      # 画面用データ一式
//! ```

mod app;
mod target;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use sier_diff::{canonical_workbook, diff_workbooks, render_html};
use sier_ooxml::Package;
use sier_store::{Store, default_author, write_atomic};

use crate::target::Target;

#[derive(Parser)]
#[command(name = "sier", about = "千代田セル（Chiyoda Cell）のコマンド")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 表示用データ（JSON）と、確認用の HTML を書き出す
    View {
        /// xlsx、または `ファイル.sier`（最新版）／`ファイル.sier@3`（版を指定）
        input: String,
        /// 出力先（拡張子なし）
        #[arg(long)]
        out: PathBuf,
    },
    /// xlsx を .sier に保存する（＝リビジョンの追加）
    Save {
        sier: PathBuf,
        xlsx: PathBuf,
        /// 変更内容のメモ
        #[arg(short, long, default_value = "")]
        message: String,
    },
    /// 履歴の一覧
    Log { sier: PathBuf },
    /// その版を xlsx として書き出す（履歴は含めない）
    Export {
        sier: PathBuf,
        xlsx: PathBuf,
        /// 版の番号（省略すると最新版）
        #[arg(long)]
        revision: Option<i64>,
    },
    /// 2 つの版を比べる
    Diff {
        /// 古い側（xlsx か `ファイル.sier@1`）
        before: String,
        /// 新しい側
        after: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// 画面（app）用のデータ一式を書き出す
    App {
        sier: PathBuf,
        /// 出力先フォルダ
        #[arg(long)]
        out: PathBuf,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("エラー: {e}");
        std::process::exit(1);
    }
}

type Failure = Box<dyn std::error::Error>;

fn run(cli: Cli) -> Result<(), Failure> {
    match cli.command {
        Command::View { input, out } => view(&input, &out),
        Command::Save {
            sier,
            xlsx,
            message,
        } => save(&sier, &xlsx, &message),
        Command::Log { sier } => log(&sier),
        Command::Export {
            sier,
            xlsx,
            revision,
        } => export(&sier, &xlsx, revision),
        Command::Diff {
            before,
            after,
            out,
        } => diff(&before, &after, &out),
        Command::App { sier, out } => app::write_app_data(&sier, &out),
    }
}

fn view(input: &str, out: &Path) -> Result<(), Failure> {
    let package = Target::parse(input)?.package()?;
    let view = sier_render::build_view(&package)?;
    create_parent(out)?;
    std::fs::write(with_extension(out, "json"), serde_json::to_string(&view)?)?;
    std::fs::write(
        with_extension(out, "html"),
        sier_render::render_preview_html(&view),
    )?;

    let sheet = &view.sheets[0];
    println!(
        "{}: セル {} 個、図形・画像 {} 個、警告 {} 件",
        sheet.name,
        sheet.cells.len(),
        sheet.images.len(),
        sheet.warnings.len()
    );
    for warning in &sheet.warnings {
        println!("  警告: {warning}");
    }
    Ok(())
}

fn save(sier: &Path, xlsx: &Path, message: &str) -> Result<(), Failure> {
    let package = Package::from_bytes(std::fs::read(xlsx)?)?;
    let mut store = Store::open_or_create(sier)?;
    let author = default_author();
    let commit = store.commit(&package, &author, message)?;
    let revision = commit.revision();

    if commit.is_new() {
        store.record_event(
            Some(revision.id),
            "import",
            &format!("{} を取り込み", xlsx.display()),
        )?;
        println!(
            "リビジョン {} を保存しました（パーツ {} 個、{author}）",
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

fn log(sier: &Path) -> Result<(), Failure> {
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

fn export(sier: &Path, xlsx: &Path, revision: Option<i64>) -> Result<(), Failure> {
    let store = Store::open(sier)?;
    let revision = match revision {
        Some(id) => id,
        None => store.head()?.ok_or("履歴がありません")?.id,
    };
    write_atomic(xlsx, &store.export_xlsx(revision)?)?;
    store.record_event(Some(revision), "export", &xlsx.display().to_string())?;
    println!(
        "リビジョン {revision} を {} に書き出しました（履歴なし）",
        xlsx.display()
    );
    Ok(())
}

fn diff(before: &str, after: &str, out: &Path) -> Result<(), Failure> {
    let old = canonical_workbook(&Target::parse(before)?.package()?)?;
    let new = canonical_workbook(&Target::parse(after)?.package()?)?;
    let diff = diff_workbooks(&old, &new);

    create_parent(out)?;
    std::fs::write(with_extension(out, "json"), serde_json::to_string(&diff)?)?;
    std::fs::write(
        with_extension(out, "html"),
        render_html(&diff, before, after),
    )?;

    let s = &diff.summary;
    println!(
        "追加 {} 行、削除 {} 行、変更 {} 行（セル {} 個） → {}",
        s.added_lines,
        s.removed_lines,
        s.changed_lines,
        s.changed_cells,
        with_extension(out, "html").display()
    );
    Ok(())
}

pub(crate) fn create_parent(path: &Path) -> Result<(), Failure> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn with_extension(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(extension);
    path.with_file_name(name)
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
