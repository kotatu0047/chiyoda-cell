//! OPC パッケージ層（xlsx の zip コンテナ）。
//!
//! 読み込んだパーツは、変更されない限り圧縮済みのバイト列を再圧縮せずにそのまま書き戻す。
//! これにより、本アプリが理解しない要素（グラフ・図形・VBA・extLst など）も壊さない。

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Error, Result};

/// 1 パーツを展開するときの上限。壊れたファイルや zip bomb への対策。
pub const MAX_PART_SIZE: u64 = 512 * 1024 * 1024;

/// `Arc<[u8]>` にしておくと、読み出しのたびに `ZipArchive` を安価に clone できる。
type Source = ZipArchive<Cursor<Arc<[u8]>>>;

/// xlsx のパッケージ。パーツの順序は元ファイルの順序を保ち、追加分は末尾に並ぶ。
///
/// パーツ名は zip 内のエントリ名（例: `xl/worksheets/sheet1.xml`、先頭の `/` なし）で指定する。
/// OPC の規定に合わせ、ASCII の大文字小文字は区別しない。
#[derive(Clone)]
pub struct Package {
    source: Source,
    entries: Vec<Entry>,
}

#[derive(Clone)]
struct Entry {
    name: String,
    content: Content,
}

#[derive(Clone)]
enum Content {
    /// 元ファイルの n 番目のエントリ。書き出し時は圧縮済みのままコピーする
    Original(usize),
    /// 変更または追加された内容（展開済み）
    Modified(Vec<u8>),
}

impl Package {
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let source = ZipArchive::new(Cursor::new(bytes.into()))?;

        let mut seen = HashSet::with_capacity(source.len());
        let mut entries = Vec::with_capacity(source.len());
        for index in 0..source.len() {
            let name = source
                .name_for_index(index)
                .ok_or(zip::result::ZipError::FileNotFound)?
                .to_owned();
            // 大文字小文字違いの同名パーツは、どちらが正か決められないので受け付けない
            if !seen.insert(name.to_ascii_lowercase()) {
                return Err(Error::DuplicatePart(name));
            }
            entries.push(Entry {
                name,
                content: Content::Original(index),
            });
        }

        Ok(Self { source, entries })
    }

    /// パーツの一覧から新しいパッケージを組み立てる（`.sier` からの復元用）。
    pub fn from_parts(parts: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<Self> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in parts {
            writer.start_file(name, options)?;
            writer.write_all(&data)?;
        }
        Self::from_bytes(writer.finish()?.into_inner())
    }

    pub fn part_names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.position(name).is_some()
    }

    /// パーツを展開して返す。
    pub fn read_part(&self, name: &str) -> Result<Vec<u8>> {
        let entry = &self.entries[self.require(name)?];
        match &entry.content {
            Content::Modified(data) => Ok(data.clone()),
            Content::Original(index) => {
                let mut source = self.source.clone();
                let file = source.by_index(*index)?;
                let mut data = Vec::new();
                // ヘッダの申告サイズは信用せず、実際に展開した量で上限を判定する
                file.take(MAX_PART_SIZE + 1).read_to_end(&mut data)?;
                if data.len() as u64 > MAX_PART_SIZE {
                    return Err(Error::PartTooLarge {
                        name: entry.name.clone(),
                        limit: MAX_PART_SIZE,
                    });
                }
                Ok(data)
            }
        }
    }

    /// パーツを置き換える。存在しなければ末尾に追加する。
    pub fn set_part(&mut self, name: &str, data: Vec<u8>) {
        match self.position(name) {
            Some(i) => self.entries[i].content = Content::Modified(data),
            None => self.entries.push(Entry {
                name: name.to_owned(),
                content: Content::Modified(data),
            }),
        }
    }

    /// パーツを削除する。存在しなかった場合は `false`。
    pub fn remove_part(&mut self, name: &str) -> bool {
        match self.position(name) {
            Some(i) => {
                self.entries.remove(i);
                true
            }
            None => false,
        }
    }

    /// xlsx として書き出す。変更していないパーツは元の圧縮済みバイト列をそのまま使う。
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut source = self.source.clone();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for entry in &self.entries {
            match &entry.content {
                Content::Original(index) => writer.raw_copy_file(source.by_index_raw(*index)?)?,
                Content::Modified(data) => {
                    writer.start_file(entry.name.as_str(), options)?;
                    writer.write_all(data)?;
                }
            }
        }

        Ok(writer.finish()?.into_inner())
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(name))
    }

    fn require(&self, name: &str) -> Result<usize> {
        self.position(name)
            .ok_or_else(|| Error::PartNotFound(name.to_owned()))
    }
}
