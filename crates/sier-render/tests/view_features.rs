//! よくある機能を詰めたファイル（`samples/features-demo.xlsx`）が、画面用データとして読めるか。

use sier_ooxml::Package;

fn sample() -> Package {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/features-demo.xlsx"
    );
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

/// 画面に出すデータを作れる（警告なしで読める）。
#[test]
fn the_sample_can_be_shown() {
    let view = sier_render::build_view(&sample()).unwrap();
    let sheet = &view.sheets[0];
    assert_eq!(sheet.name, "機能見本");
    assert_eq!(sheet.freeze, Some([3, 1]));
    assert_eq!(sheet.tab_color.as_deref(), Some("#00b050"));
    // 隠した行と列は、大きさ 0 として届く
    assert_eq!(sheet.row_heights.get(&8), Some(&0.0));
    assert_eq!(sheet.column_widths.get(&5), Some(&0.0));
    assert!(
        sheet.warnings.is_empty(),
        "警告が出ている: {:?}",
        sheet.warnings
    );
}
