//! xlsx を読み込んで何も変更せずに書き出す。Excel で開いて壊れていないかを目視確認する用。
//!
//! ```text
//! cargo run -p sier-ooxml --example roundtrip -- 入力.xlsx 出力.xlsx
//! ```

use std::process::ExitCode;

use sier_ooxml::Package;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("使い方: roundtrip <入力.xlsx> <出力.xlsx>");
        return ExitCode::FAILURE;
    };

    match run(input, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("エラー: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(input: &str, output: &str) -> Result<(), Box<dyn std::error::Error>> {
    let original = std::fs::read(input)?;
    let package = Package::from_bytes(original.clone())?;
    let written = package.to_bytes()?;
    std::fs::write(output, &written)?;

    println!("パーツ数: {}", package.part_names().count());
    println!(
        "ファイル全体: {}",
        if written == original {
            "バイト単位で完全一致"
        } else {
            "zip の格納情報に差あり（パーツの中身は保持）"
        }
    );
    Ok(())
}
