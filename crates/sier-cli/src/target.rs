//! コマンドの引数で指す「ブック」。xlsx か、`.sier` の中の版。

use std::path::{Path, PathBuf};

use sier_ooxml::Package;
use sier_store::Store;

use crate::Failure;

pub enum Target {
    Xlsx(PathBuf),
    /// `.sier` の中の版（番号を省略したときは最新版）
    Revision(PathBuf, Option<i64>),
}

impl Target {
    /// `book.xlsx` / `作業.sier` / `作業.sier@3` を読み分ける。
    pub fn parse(text: &str) -> Result<Self, Failure> {
        if let Some((path, revision)) = text.rsplit_once('@') {
            let id: i64 = revision
                .parse()
                .map_err(|_| format!("版の番号として読めません: {revision}"))?;
            return Ok(Target::Revision(PathBuf::from(path), Some(id)));
        }
        let path = Path::new(text);
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sier"))
        {
            Ok(Target::Revision(path.to_path_buf(), None))
        } else {
            Ok(Target::Xlsx(path.to_path_buf()))
        }
    }

    pub fn package(&self) -> Result<Package, Failure> {
        match self {
            Target::Xlsx(path) => Ok(Package::from_bytes(std::fs::read(path)?)?),
            Target::Revision(path, revision) => {
                let store = Store::open(path)?;
                let id = match revision {
                    Some(id) => *id,
                    None => store.head()?.ok_or("履歴がありません")?.id,
                };
                Ok(store.package(id)?)
            }
        }
    }
}
