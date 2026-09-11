//! テーマ（`xl/theme/theme1.xml`）。図形の既定の色・線幅はテーマを参照している。

use std::collections::HashMap;

use crate::color::{Rgba, parse_color_child};
use crate::xml::{self, attr_i64, children, elements, path};
use crate::{Package, Result};

#[derive(Debug, Clone)]
pub struct Theme {
    colors: HashMap<String, Rgba>,
    /// 線スタイル一覧（`lnRef idx` の 1, 2, 3 番目）の線幅。EMU 単位
    line_widths: Vec<i64>,
}

impl Theme {
    /// Office 2013〜2021 の既定テーマ。テーマパーツが無いファイル用。
    pub fn office() -> Self {
        let colors = [
            ("dk1", 0x000000),
            ("lt1", 0xFFFFFF),
            ("dk2", 0x44546A),
            ("lt2", 0xE7E6E6),
            ("accent1", 0x4472C4),
            ("accent2", 0xED7D31),
            ("accent3", 0xA5A5A5),
            ("accent4", 0xFFC000),
            ("accent5", 0x5B9BD5),
            ("accent6", 0x70AD47),
            ("hlink", 0x0563C1),
            ("folHlink", 0x954F72),
        ]
        .into_iter()
        .map(|(name, rgb)| {
            let c = Rgba::opaque((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
            (name.to_owned(), c)
        })
        .collect();
        Self {
            colors,
            line_widths: vec![6350, 12700, 19050],
        }
    }

    pub fn read(package: &Package, part: &str) -> Result<Self> {
        let text = xml::read_text(package, part)?;
        let doc = xml::parse(part, &text)?;
        let root = doc.root_element();
        let mut theme = Self::office();

        if let Some(scheme) = path(root, &["themeElements", "clrScheme"]) {
            let office = Self::office();
            for slot in elements(scheme) {
                if let Some(color) = parse_color_child(slot) {
                    let rgba = color.resolve(&office, None);
                    theme.colors.insert(slot.tag_name().name().to_owned(), rgba);
                }
            }
        }

        if let Some(list) = path(root, &["themeElements", "fmtScheme", "lnStyleLst"]) {
            let widths: Vec<i64> = children(list, "ln")
                .map(|ln| attr_i64(ln, "w").unwrap_or(9525))
                .collect();
            if !widths.is_empty() {
                theme.line_widths = widths;
            }
        }

        Ok(theme)
    }

    /// テーマの色名（`tx1` `bg1` などの別名にも対応）を実際の色にする。
    pub fn color(&self, name: &str) -> Rgba {
        // スプレッドシートの既定の配色マッピング
        let slot = match name {
            "tx1" => "dk1",
            "bg1" => "lt1",
            "tx2" => "dk2",
            "bg2" => "lt2",
            other => other,
        };
        self.colors.get(slot).copied().unwrap_or(Rgba::BLACK)
    }

    /// `lnRef idx`（1 始まり）に対応する線幅（EMU）。0 は線なし。
    pub fn line_width(&self, idx: u32) -> Option<i64> {
        let i = usize::try_from(idx).ok()?.checked_sub(1)?;
        self.line_widths.get(i).copied()
    }
}
