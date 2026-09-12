pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("データベースエラー: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("I/O エラー: {0}")]
    Io(#[from] std::io::Error),

    #[error("xlsx エラー: {0}")]
    Ooxml(#[from] sier_ooxml::Error),

    #[error("{0} は .sier ファイルではありません")]
    NotSierFile(String),

    #[error(
        "この .sier はスキーマ版 {found} です（対応しているのは {supported} まで）。新しい版のアプリで開いてください"
    )]
    UnsupportedSchema { found: i32, supported: i32 },

    #[error("リビジョン {0} がありません")]
    RevisionNotFound(i64),

    #[error("内容が壊れています: {0}")]
    Corrupt(String),
}
