//! 装配 Engine：装的东西与 Linux Server 的 `assembly` 一致；云端由会话另接（`Session::set_cloud`），不带神经重排。
//!
//! `data_dir` 是壳从 APK assets 解出来的随包数据目录（`.qj` 要 mmap，必须是真文件），
//! `user_dir` 是应用私有目录下的学习数据目录。

use std::path::{Path, PathBuf};
use std::time::Instant;

use fengling_core::{EmojiTable, Engine};
use fengling_dictionary::{Dictionary, WordList};
use fengling_learning::{FrequencyLearner, PhraseBook};
use fengling_lm::LanguageModelFiles;

use crate::error::AndroidError;

pub fn assemble(data_dir: &Path, user_dir: &Path) -> Result<Engine, AndroidError> {
    let started = Instant::now();
    let dictionary = Dictionary::from_path(packed_or_tsv(data_dir, "dict"))?;
    let learner = load_learner(user_dir);
    tracing::info!(
        entries = dictionary.len(),
        learned = learner.len(),
        dictionary_ms = started.elapsed().as_millis(),
        "dictionary and learning data loaded"
    );
    let mut engine = Engine::new(dictionary).with_learner(Box::new(learner));
    let english = packed_or_tsv(data_dir, "english");
    if english.is_file() {
        match WordList::from_path(&english) {
            Ok(words) => engine = engine.with_english(words),
            Err(error) => tracing::warn!(%error, "english word list failed to load"),
        }
    }
    if let Some(table) = load_emoji(data_dir) {
        engine = engine.with_emoji(table);
    }
    let reigns = data_dir.join("reigns.tsv");
    if reigns.is_file() {
        engine.load_reigns(&reigns);
    }
    let misreadings = data_dir.join("misreadings.tsv");
    if misreadings.is_file() {
        engine.load_misreadings(&misreadings);
    }
    engine.set_char_tables(data_dir.join("chars"));
    if let Some(files) = LanguageModelFiles::find_lite(data_dir) {
        let started = Instant::now();
        match files.load() {
            Ok(model) => {
                let meta = model.metadata();
                tracing::info!(
                    name = meta.map_or("raw", |m| m.name.as_str()),
                    version = meta.map_or("raw", |m| m.version.as_str()),
                    load_ms = started.elapsed().as_millis(),
                    "trigram language model loaded"
                );
                engine = engine.with_language_model(Box::new(model));
            }
            Err(error) => {
                tracing::warn!(%error, "language model failed to load, using word frequencies for sentences")
            }
        }
    }
    load_phrases(&mut engine, user_dir);
    Ok(engine)
}

/// 带输入码的常用语挂成自定义短语（打这串码出这条）；常用语改了之后会话也走这里（[`crate::Session::reload_phrases`]）。
pub(crate) fn load_phrases(engine: &mut Engine, user_dir: &Path) {
    if let Err(error) = engine.set_custom_phrases(PhraseBook::open(user_dir).custom_phrases()) {
        tracing::warn!(%error, "常用语的输入码挂不上");
    }
}

fn packed_or_tsv(data_dir: &Path, stem: &str) -> PathBuf {
    let packed = data_dir.join(format!("{stem}.qj"));
    if packed.is_file() {
        packed
    } else {
        data_dir.join(format!("{stem}.tsv"))
    }
}

/// 读不了就退回只在内存里学，不拿空表覆盖用户文件。
fn load_learner(user_dir: &Path) -> FrequencyLearner {
    let path = user_dir.join("user.tsv");
    match FrequencyLearner::from_path(&path) {
        Ok(learner) => learner,
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "学习数据读取失败，本次只在内存里学习");
            FrequencyLearner::default()
        }
    }
}

/// 几张 emoji 表合成一张；坏的跳过。
fn load_emoji(data_dir: &Path) -> Option<EmojiTable> {
    let mut merged: Option<EmojiTable> = None;
    for name in ["emoji-zh.tsv", "emoji-en.tsv"] {
        let path = data_dir.join(name);
        if !path.is_file() {
            continue;
        }
        match EmojiTable::from_path(&path) {
            Ok(table) => match &mut merged {
                Some(all) => all.merge(table),
                None => merged = Some(table),
            },
            Err(error) => tracing::warn!(%error, path = %path.display(), "emoji 表加载失败，跳过"),
        }
    }
    merged
}
