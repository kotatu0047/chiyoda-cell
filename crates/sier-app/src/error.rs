pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O エラー: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Ooxml(#[from] sier_ooxml::Error),

    #[error("{0}")]
    Store(#[from] sier_store::Error),

    #[error("{0}")]
    Sync(#[from] sier_sync::Error),

    #[error("JSON エラー: {0}")]
    Json(#[from] serde_json::Error),

    #[error("ファイルが見つかりません: {0}")]
    NotFound(String),

    #[error("履歴がありません")]
    NoRevisions,
}
