//! 千代田セルのコマンド。
//!
//! ```text
//! sier view   samples/shapes-demo.xlsx --out test-output/shapes   # 表示用データと確認用 HTML
//! sier save   作業.sier samples/diff-before.xlsx -m 初版          # 保存（＝リビジョンの追加）
//! sier log    作業.sier                                            # 履歴
//! sier export 作業.sier test-output/提出用.xlsx                    # 履歴なしの xlsx
//! sier diff   作業.sier@1 作業.sier@2 --out test-output/diff       # 版どうしの差分
//! sier ls     .                                                    # フォルダの中身（版の数つき）
//! sier apply  book.xlsx 編集.json                                   # 画面と同じ形の編集をまとめて反映
//! sier app    作業.sier --out test-output/app                      # 画面用データ一式
//! ```

mod app;
mod target;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use sier_diff::render_html;
use sier_store::Store;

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
    /// セルの値を書き換える（.sier なら新しい版、xlsx ならそのファイルを書き換える）
    Edit {
        /// `作業.sier` か `book.xlsx`
        file: PathBuf,
        /// シート名
        sheet: String,
        /// セル（`B4` のような指定）
        cell: String,
        /// 入れる値。数値に見えるものは数値として入る。空文字ならセルを空にする
        value: String,
        #[arg(short, long, default_value = "")]
        message: String,
    },
    /// フォルダの中身を一覧する（Explorer メタファの確認用）
    Ls {
        /// フォルダ、またはその中のファイル。省略すると今いるフォルダ
        #[arg(default_value = ".")]
        target: PathBuf,
    },
    /// 画面と同じ形の編集（JSON）をまとめて反映する
    Apply {
        /// `作業.sier` か `book.xlsx`
        file: PathBuf,
        /// 編集を書いた JSON ファイル（`-` で標準入力）
        changes: String,
        #[arg(short, long, default_value = "")]
        message: String,
    },
    /// 競合コピーを取り込む（同時に編集されたものを突き合わせる）
    Merge {
        /// 自分の `.sier`
        sier: PathBuf,
        /// 相手のファイル。省略すると、同じフォルダの競合コピーを探す
        #[arg(long)]
        theirs: Option<PathBuf>,
        /// 衝突したセルをすべて相手の内容にする
        #[arg(long)]
        take_theirs: bool,
        /// 衝突したセルをすべて自分の内容のままにする
        #[arg(long)]
        take_ours: bool,
        #[arg(short, long, default_value = "")]
        message: String,
    },
    /// 共有フォルダへ送る（別フォルダへの上書き保存）
    Push {
        sier: PathBuf,
        /// 送り先のフォルダ（またはファイル）
        destination: PathBuf,
    },
    /// 共有フォルダから受け取る（別フォルダからの取り込み）
    Pull {
        sier: PathBuf,
        /// 受け取り元のフォルダ（またはファイル）
        source: PathBuf,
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
        Command::Diff { before, after, out } => diff(&before, &after, &out),
        Command::Edit {
            file,
            sheet,
            cell,
            value,
            message,
        } => edit(&file, &sheet, &cell, &value, &message),
        Command::Ls { target } => list(&target),
        Command::Apply {
            file,
            changes,
            message,
        } => apply(&file, &changes, &message),
        Command::Merge {
            sier,
            theirs,
            take_theirs,
            take_ours,
            message,
        } => merge(&sier, theirs.as_deref(), take_theirs, take_ours, &message),
        Command::Push { sier, destination } => share(sier_app::push(&sier, &destination)?),
        Command::Pull { sier, source } => share(sier_app::pull(&sier, &source)?),
        Command::App { sier, out } => app::write_app_data(&sier, &out),
    }
}

/// フォルダの中身を一覧する。
fn list(target: &Path) -> Result<(), Failure> {
    let folder = sier_app::browse(target)?;
    println!("{}", folder.path);
    for file in &folder.files {
        let detail = match (&file.problem, file.revisions) {
            (Some(problem), _) => format!("読めません（{problem}）"),
            (None, Some(revisions)) => format!(
                "{revisions} 版　{}　{}",
                file.author.as_deref().unwrap_or(""),
                file.message.as_deref().unwrap_or("")
            ),
            (None, None) => "履歴なし".to_owned(),
        };
        let mark = if file.conflict_of.is_some() {
            "  └ "
        } else {
            "  "
        };
        println!("{mark}{}　{detail}", file.name);
    }
    Ok(())
}

/// 画面（app）が送るのと同じ形の編集を、そのまま反映する。
///
/// 画面を動かさずに確かめたいときや、決まった手順を自動で流したいときに使う。
fn apply(file: &Path, changes: &str, message: &str) -> Result<(), Failure> {
    let text = if changes == "-" {
        std::io::read_to_string(std::io::stdin())?
    } else {
        std::fs::read_to_string(changes)?
    };
    let changes: sier_app::Changes = serde_json::from_str(&text)?;
    let result = sier_app::save_edits(file, &changes, message)?;
    match result.revision {
        Some(revision) => println!(
            "{} 件の編集を反映し、リビジョン {} として保存しました",
            result.edited_cells, revision.id
        ),
        None => println!(
            "{} 件の編集を反映し、{} に保存しました",
            result.edited_cells, result.path
        ),
    }
    Ok(())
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
    let saved = sier_app::save(sier, xlsx, message)?;
    let revision = &saved.revision;
    if saved.created {
        println!(
            "リビジョン {} を保存しました（パーツ {} 個、{}）",
            revision.id, revision.part_count, revision.author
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
    let revision = sier_app::export(sier, revision, xlsx)?;
    println!(
        "リビジョン {revision} を {} に書き出しました（履歴なし）",
        xlsx.display()
    );
    Ok(())
}

fn diff(before: &str, after: &str, out: &Path) -> Result<(), Failure> {
    let diff = sier_app::diff_packages(
        &Target::parse(before)?.package()?,
        &Target::parse(after)?.package()?,
    )?;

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

fn share(result: sier_app::ShareResult) -> Result<(), Failure> {
    match result {
        sier_app::ShareResult::Copied { path } => println!("{path} に反映しました"),
        sier_app::ShareResult::AlreadyUpToDate => {
            println!("相手の方が新しい（または同じ）ので、何もしていません");
        }
        sier_app::ShareResult::NeedsMerge { theirs, plan } => {
            println!(
                "両方が変更しています。取り込みが必要です（そのまま取り込めるセル {} 個、衝突 {} 個）",
                plan.automatic.len(),
                plan.conflicts.len()
            );
            println!("  sier merge <自分の.sier> --theirs \"{theirs}\" を実行してください");
        }
    }
    Ok(())
}

fn edit(file: &Path, sheet: &str, cell: &str, value: &str, message: &str) -> Result<(), Failure> {
    let (row, col) = sier_ooxml::worksheet::parse_cell_ref(cell)
        .ok_or_else(|| format!("セルの指定として読めません: {cell}"))?;
    let value = if value.is_empty() {
        sier_app::EditValue::Empty
    } else if let Ok(number) = value.parse::<f64>() {
        sier_app::EditValue::Number(number)
    } else {
        sier_app::EditValue::Text(value.to_owned())
    };
    let edit = sier_app::CellEdit {
        sheet: sheet.to_owned(),
        row,
        col,
        value,
    };

    let changes = sier_app::Changes {
        cells: vec![edit],
        ..Default::default()
    };
    let result = sier_app::save_edits(file, &changes, message)?;
    match result.revision {
        Some(revision) => println!(
            "{sheet}!{cell} を書き換え、リビジョン {} として保存しました",
            revision.id
        ),
        None => println!("{sheet}!{cell} を書き換え、{} に保存しました", result.path),
    }
    Ok(())
}

fn merge(
    sier: &Path,
    theirs: Option<&Path>,
    take_theirs: bool,
    take_ours: bool,
    message: &str,
) -> Result<(), Failure> {
    let theirs = match theirs {
        Some(path) => path.to_path_buf(),
        None => {
            let copies = sier_app::conflicts(sier)?;
            let copy = copies.first().ok_or("競合コピーが見つかりません")?;
            println!(
                "競合コピーを見つけました: {}（{}）",
                copy.path.display(),
                copy.label
            );
            copy.path.clone()
        }
    };

    let plan = sier_app::merge_plan(sier, &theirs)?;
    for note in &plan.notes {
        println!("注意: {note}");
    }
    println!(
        "そのまま取り込めるセル {} 個、衝突 {} 個",
        plan.automatic.len(),
        plan.conflicts.len()
    );

    if !plan.conflicts.is_empty() {
        for conflict in &plan.conflicts {
            println!(
                "  衝突 {}!{}{}: 自分「{}」／相手「{}」",
                conflict.sheet,
                sier_ooxml::worksheet::cell_ref(conflict.row, conflict.col),
                if conflict.base.is_some() {
                    ""
                } else {
                    "（新規）"
                },
                conflict.ours.as_deref().unwrap_or("（空）"),
                conflict.theirs.as_deref().unwrap_or("（空）"),
            );
        }
        if !take_theirs && !take_ours {
            return Err(
                "衝突があります。--take-theirs か --take-ours を付けるか、画面で選んでください"
                    .into(),
            );
        }
    }

    let choice = if take_theirs {
        sier_app::Resolution::Theirs
    } else {
        sier_app::Resolution::Ours
    };
    let choices = vec![choice; plan.conflicts.len()];
    let message = if message.is_empty() {
        format!("{} を取り込み", theirs.display())
    } else {
        message.to_owned()
    };
    let revision = sier_app::merge_apply(sier, &plan, &choices, &message)?;
    println!("リビジョン {} として保存しました", revision.id);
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
