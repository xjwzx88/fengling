use qingjian_dictionary::DictionaryError;
use qingjian_learning::LearningError;
use qingjian_lm::LmError;
use qingjian_neural::NeuralError;
use qingjian_platform::ConfigError;
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error(transparent)]
    Cold(#[from] crate::cold::error::ColdError),

    #[error(transparent)]
    Dictionary(#[from] DictionaryError),

    #[error(transparent)]
    Neural(#[from] NeuralError),

    #[error(transparent)]
    Learning(#[from] LearningError),

    /// 学习语言不是 en / ja / es / de。
    #[error("learning language must be en, ja, es or de, got {0:?}")]
    Language(String),

    /// 删用户词后读回核实：要删的词仍在 `user-words.tsv` 里，说明没写进磁盘。
    #[error("用户词删除未落盘：{0} 仍在 user-words.tsv 里")]
    UserWordsRemain(String),

    #[error(transparent)]
    Config(#[from] ConfigError),

    /// `--shuangpin` 给的目录不是能用的双拼方案（没写 `type = "shuangpin"`、键位写错了，详情在日志里）。
    #[error("{0} is not a usable shuangpin scheme directory")]
    ShuangpinScheme(std::path::PathBuf),

    #[error(transparent)]
    LanguageModel(#[from] LmError),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// `--png` 出图失败：哪个文件或目录、原因。
    #[error("png output {0}: {1}")]
    Png(std::path::PathBuf, String),

    /// `--png-theme` 既不是内置主题的 id，也不是主题目录。
    #[error("{0:?} is neither a built-in theme id nor a theme directory")]
    Theme(String),

    #[error(transparent)]
    Replay(#[from] crate::replay::ReplayError),

    #[error(transparent)]
    Eval(#[from] crate::eval::EvalError),

    #[error(transparent)]
    Tune(#[from] crate::tuning::TuneError),

    /// `--check-char-coverage` 没通过。
    #[error("{missing} characters missing and {duplicated} duplicated in candidates")]
    Coverage { missing: usize, duplicated: usize },
}
