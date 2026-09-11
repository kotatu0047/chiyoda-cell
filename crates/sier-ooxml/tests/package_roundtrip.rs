//! パッケージ層の保持型ラウンドトリップのテスト。

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use rust_xlsxwriter::{Chart, ChartType, Format, FormatBorder, Image, Workbook};
use sier_ooxml::{Error, Package};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// 1x1 の透明 PNG
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// 仕様書でよく使う要素（結合・罫線・日本語・数式・画像）と、
/// 本アプリが当面は理解しない要素（グラフ）を含む xlsx を作る。
fn spec_like_xlsx() -> Vec<u8> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("基本設計").unwrap();

    let header = Format::new().set_bold().set_border(FormatBorder::Thin);
    sheet.merge_range(0, 0, 0, 3, "画面一覧", &header).unwrap();
    sheet.write_string(1, 0, "お菓子").unwrap();
    sheet.write_string(1, 1, "100円").unwrap();
    sheet.write_number(2, 1, 100).unwrap();
    sheet.write_formula(3, 1, "=B3*2").unwrap();
    sheet.set_column_width(0, 20).unwrap();

    let image = Image::new_from_buffer(PNG_1X1).unwrap();
    sheet.insert_image(5, 0, &image).unwrap();

    let mut chart = Chart::new(ChartType::Column);
    chart.add_series().set_values("'基本設計'!$B$3:$B$4");
    sheet.insert_chart(5, 4, &chart).unwrap();

    workbook.save_to_buffer().unwrap()
}

/// パッケージ内の全パーツを（名前, 展開後の内容）の順序付きリストにする。
fn parts(package: &Package) -> Vec<(String, Vec<u8>)> {
    package
        .part_names()
        .map(|name| (name.to_owned(), package.read_part(name).unwrap()))
        .collect()
}

fn roundtrip(bytes: Vec<u8>) -> (Package, Package) {
    let original = Package::from_bytes(bytes).unwrap();
    let written = original.to_bytes().unwrap();
    let reopened = Package::from_bytes(written).unwrap();
    (original, reopened)
}

#[test]
fn unchanged_roundtrip_preserves_every_part_in_order() {
    let (original, reopened) = roundtrip(spec_like_xlsx());

    let names: Vec<_> = original.part_names().collect();
    assert!(names.contains(&"xl/worksheets/sheet1.xml"));
    assert!(names.iter().any(|n| n.starts_with("xl/charts/")));
    assert!(names.iter().any(|n| n.starts_with("xl/media/")));

    assert_eq!(parts(&original), parts(&reopened));
}

#[test]
fn modified_part_is_replaced_and_others_are_untouched() {
    let mut package = Package::from_bytes(spec_like_xlsx()).unwrap();
    let before = parts(&package);

    let sheet = "xl/worksheets/sheet1.xml";
    let xml = String::from_utf8(package.read_part(sheet).unwrap()).unwrap();
    let edited = xml.replace("<v>100</v>", "<v>200</v>");
    assert_ne!(
        xml, edited,
        "置換対象が見つからない（フィクスチャが変わった？）"
    );
    package.set_part(sheet, edited.clone().into_bytes());

    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    let after = parts(&reopened);

    assert_eq!(before.len(), after.len());
    for ((name_before, data_before), (name_after, data_after)) in before.iter().zip(&after) {
        assert_eq!(name_before, name_after, "パーツの順序が変わった");
        if name_before == sheet {
            assert_eq!(data_after, edited.as_bytes());
        } else {
            assert_eq!(data_before, data_after, "{name_before} が変わった");
        }
    }
}

#[test]
fn parts_can_be_added_and_removed() {
    let mut package = Package::from_bytes(spec_like_xlsx()).unwrap();
    let chart = package
        .part_names()
        .find(|n| n.starts_with("xl/charts/"))
        .unwrap()
        .to_owned();

    assert!(package.remove_part(&chart));
    assert!(!package.remove_part(&chart));
    package.set_part("customXml/sier.xml", b"<sier/>".to_vec());

    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    assert!(!reopened.contains(&chart));
    assert_eq!(reopened.part_names().last(), Some("customXml/sier.xml"));
    assert_eq!(
        reopened.read_part("customXml/sier.xml").unwrap(),
        b"<sier/>"
    );
}

#[test]
fn part_names_are_case_insensitive() {
    let package = Package::from_bytes(spec_like_xlsx()).unwrap();
    assert_eq!(
        package.read_part("XL/WORKBOOK.XML").unwrap(),
        package.read_part("xl/workbook.xml").unwrap()
    );
}

#[test]
fn missing_part_is_an_error() {
    let package = Package::from_bytes(spec_like_xlsx()).unwrap();
    assert!(matches!(
        package.read_part("xl/nope.xml"),
        Err(Error::PartNotFound(_))
    ));
}

#[test]
fn case_insensitive_duplicate_parts_are_rejected() {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["xl/workbook.xml", "XL/Workbook.xml"] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"<workbook/>").unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();

    assert!(matches!(
        Package::from_bytes(bytes),
        Err(Error::DuplicatePart(_))
    ));
}

#[test]
fn non_zip_input_is_an_error() {
    assert!(matches!(
        Package::from_bytes(b"not a zip".to_vec()),
        Err(Error::Zip(_))
    ));
}

/// `samples/` 以下の実ファイル（互換回帰セット v0）をすべて往復させる。
/// 機密ファイルは `samples/private/` に置けばコミットされずにテストだけ回る。
#[test]
fn samples_roundtrip() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let mut files = Vec::new();
    collect_xlsx(&root, &mut files);

    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        let (original, reopened) = roundtrip(bytes);
        assert_eq!(parts(&original), parts(&reopened), "{}", path.display());
    }
    eprintln!("samples_roundtrip: {} ファイルを検証", files.len());
}

fn collect_xlsx(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            collect_xlsx(&path, out);
        } else if !name.starts_with("~$") && (name.ends_with(".xlsx") || name.ends_with(".xlsm")) {
            out.push(path);
        }
    }
}
