use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NeuralError {
    #[error("io error reading {path}: {source}")]
    Io {
        /// 出错的文件。
        path: PathBuf,

        /// 底层错误。
        source: std::io::Error,
    },

    #[error("bad json in {path}: {source}")]
    Json {
        /// 出错的文件。
        path: PathBuf,

        /// 底层错误。
        source: serde_json::Error,
    },

    #[error("no model in {0}: neither a .qjm file nor model.safetensors")]
    NotFound(PathBuf),

    #[error("bad .qjm container: {0}")]
    Format(#[from] qingjian_format::FormatError),

    #[error("bad safetensors file: {0}")]
    Safetensors(#[from] safetensors::SafeTensorError),

    #[error("missing tensor: {0}")]
    MissingTensor(String),

    #[error("corrupt model: {0}")]
    Corrupt(&'static str),
}
