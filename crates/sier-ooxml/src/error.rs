pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("zip として読めません: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("I/O エラー: {0}")]
    Io(#[from] std::io::Error),

    #[error("パーツ名が重複しています（大文字小文字の違いを含む）: {0}")]
    DuplicatePart(String),

    #[error("パーツが見つかりません: {0}")]
    PartNotFound(String),

    #[error("パーツが大きすぎます: {name}（上限 {limit} バイト）")]
    PartTooLarge { name: String, limit: u64 },

    #[error("{part} を XML として読めません: {message}")]
    Xml { part: String, message: String },

    #[error("{part} の構造が想定と違います: {message}")]
    Malformed { part: String, message: String },
}
